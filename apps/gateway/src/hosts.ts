import crypto from "node:crypto";
import type { WebSocket } from "ws";
import * as ed from "@noble/ed25519";
import { and, eq, isNull, lt } from "drizzle-orm";
import type {
  AgentClientMessage,
  AgentServerMessage,
  BrowserClientMessage,
  BrowserServerMessage,
  HostStatus,
  HostSummary,
  LeaseState,
} from "@gpt-remote/protocol";
import {
  parseAgentClientMessage,
  parseBrowserClientMessage,
} from "@gpt-remote/protocol";
import type { Db } from "./db/index.js";
import type { DatabaseContext } from "./db/index.js";
import { hosts, leases, threadSummaries } from "./db/schema.js";
import {
  ALLOWED_CLIENT_METHODS,
  ALLOWED_SERVER_METHODS,
  LEASE_CLIENT_METHODS,
  readNotificationThreadAndTurn,
  readThreadId,
  readTurnId,
} from "./capabilities.js";
import { sha256Hex } from "./auth.js";

// @noble/ed25519 v3 requires an explicit SHA-512 implementation. Node
// crypto keeps verification dependency-free and works in the Gateway runtime.
ed.hashes.sha512 = (message) =>
  crypto.createHash("sha512").update(message).digest();

const LEASE_TTL_MS = 90_000;
const ENROLLMENT_TTL_MS = 10 * 60_000;
const SERVER_REQUEST_TTL_MS = 10 * 60_000;
export const REQUIRED_HOST_CAPABILITIES = [
  "app-server.initialize",
  "app-server.rpc",
  "approval",
  "event.stream",
  "lease",
] as const;

export function missingHostCapabilities(
  capabilities: readonly string[]
): string[] {
  return REQUIRED_HOST_CAPABILITIES.filter(
    (required) => !capabilities.includes(required)
  );
}

export interface HostMetadata {
  platform: string | null;
  agentVersion: string | null;
  capabilities: string[];
}

export interface HostDescriptor extends HostMetadata {
  hostId: string;
  publicKey: string;
}

interface BrowserConnection {
  id: string;
  socket: WebSocket;
  sessionId: string;
  label: string;
  subscriptions: Set<string>;
  pendingRpc: Map<string, { hostId: string; hostRequestId: string }>;
}

interface HostConnection extends HostDescriptor {
  socket: WebSocket;
  authenticated: boolean;
  challengeNonce: string | null;
  challengePurpose: "enrollment" | "session" | null;
  lastSeq: number;
  pendingRpc: Map<
    string,
    {
      browserConnectionId: string;
      browserRequestId: string;
      method: string;
      threadId: string | null;
    }
  >;
}

interface PendingServerRequest {
  id: string;
  hostId: string;
  agentRequestId: string;
  method: string;
  params: unknown;
  createdAt: number;
}

function now(): number {
  return Date.now();
}

function send(
  socket: WebSocket,
  message: BrowserServerMessage | AgentServerMessage
): void {
  if (socket.readyState === 1) socket.send(JSON.stringify(message));
}

function normalizeEnrollmentCode(code: string): string {
  return code.replace(/[^a-z0-9]/gi, "").toUpperCase();
}

export function enrollmentCodeHash(code: string): string {
  return sha256Hex(normalizeEnrollmentCode(code));
}

export function parseCapabilities(json: string): string[] {
  try {
    const value: unknown = JSON.parse(json);
    return Array.isArray(value)
      ? value.filter((item): item is string => typeof item === "string")
      : [];
  } catch {
    return [];
  }
}

export interface HostRegistryOptions {
  isSessionActive(sessionId: string): boolean;
}

type HostHelloMessage =
  | Extract<AgentClientMessage, { type: "enroll.begin" }>
  | Extract<AgentClientMessage, { type: "host.hello" }>;

function hostDescriptorFromMessage(message: HostHelloMessage): HostDescriptor {
  return {
    hostId: message.hostId,
    publicKey: message.publicKey,
    platform: message.platform,
    agentVersion: message.agentVersion,
    capabilities: [...message.capabilities],
  };
}

function hostMetadataFromRow(row: {
  platform: string | null;
  agentVersion: string | null;
  capabilitiesJson: string;
}): HostMetadata {
  return {
    platform: row.platform,
    agentVersion: row.agentVersion,
    capabilities: parseCapabilities(row.capabilitiesJson),
  };
}

function hostMetadataColumns(metadata: HostMetadata) {
  return {
    platform: metadata.platform,
    agentVersion: metadata.agentVersion,
    capabilitiesJson: JSON.stringify(metadata.capabilities),
  };
}

export class HostRegistry {
  private readonly db: Db;
  private readonly isSessionActive: (sessionId: string) => boolean;
  private readonly browserConnections = new Map<string, BrowserConnection>();
  private readonly hostConnections = new Map<string, HostConnection>();
  private readonly serverRequests = new Map<string, PendingServerRequest>();
  private readonly hostSeq = new Map<string, number>();

  constructor(database: DatabaseContext, options: HostRegistryOptions) {
    this.db = database.db;
    this.isSessionActive = options.isSessionActive;
    setInterval(() => {
      this.expirePendingRequests();
      this.revalidateBrowserSessions();
    }, 30_000).unref();
  }

  listHostSummaries(): HostSummary[] {
    return this.db
      .select()
      .from(hosts)
      .all()
      .map((row) => this.toSummary(row.id));
  }

  hasHost(hostId: string): boolean {
    return Boolean(
      this.db
        .select({ id: hosts.id })
        .from(hosts)
        .where(eq(hosts.id, hostId))
        .get()
    );
  }

  private toSummary(hostId: string): HostSummary {
    const row = this.db.select().from(hosts).where(eq(hosts.id, hostId)).get();
    if (!row) {
      throw new Error(`Unknown host ${hostId}`);
    }
    const live = this.hostConnections.get(hostId);
    let status: HostStatus;
    if (live?.authenticated) {
      status = "online";
    } else if (row.status === "pending") {
      status = "pending";
    } else if (row.status === "incompatible") {
      status = "incompatible";
    } else {
      status = "offline";
    }
    return {
      id: row.id,
      name: row.name,
      status,
      lastSeenAt: row.lastSeenAt,
      ...hostMetadataFromRow(row),
    };
  }

  private broadcastHosts(): void {
    const message: BrowserServerMessage = {
      type: "hosts",
      hosts: this.listHostSummaries(),
    };
    for (const browser of this.browserConnections.values())
      send(browser.socket, message);
  }

  private broadcastHostStatus(hostId: string): void {
    const message: BrowserServerMessage = {
      type: "host.status",
      host: this.toSummary(hostId),
    };
    for (const browser of this.browserConnections.values())
      send(browser.socket, message);
  }

  private getBrowser(connectionId: string): BrowserConnection | undefined {
    return this.browserConnections.get(connectionId);
  }

  private getHost(hostId: string): HostConnection | undefined {
    return this.hostConnections.get(hostId);
  }

  private sendToHost(hostId: string, message: AgentServerMessage): boolean {
    const host = this.getHost(hostId);
    if (!host?.authenticated) return false;
    send(host.socket, message);
    return true;
  }

  private broadcastToHostSubscribers(
    hostId: string,
    message: BrowserServerMessage
  ): void {
    for (const browser of this.browserConnections.values()) {
      if (browser.subscriptions.has(hostId)) send(browser.socket, message);
    }
  }

  private releaseBrowserLeases(connectionId: string): void {
    const rows = this.db
      .select()
      .from(leases)
      .where(eq(leases.connectionId, connectionId))
      .all();
    if (rows.length === 0) return;
    this.db.delete(leases).where(eq(leases.connectionId, connectionId)).run();
    for (const row of rows) {
      this.broadcastToHostSubscribers(row.hostId, {
        type: "lease.released",
        hostId: row.hostId,
        threadId: row.threadId,
      });
    }
  }

  private closeBrowser(browser: BrowserConnection): void {
    if (!this.browserConnections.has(browser.id)) return;
    this.browserConnections.delete(browser.id);
    this.releaseBrowserLeases(browser.id);
    send(browser.socket, {
      type: "error",
      code: "session_inactive",
      message: "Session is no longer active",
    });
    if (browser.socket.readyState === 1) {
      browser.socket.close(1008, "Session is no longer active");
    }
  }

  disconnectBrowserSession(sessionId: string): void {
    for (const browser of [...this.browserConnections.values()]) {
      if (browser.sessionId === sessionId) this.closeBrowser(browser);
    }
  }

  disconnectAllBrowserSessions(): void {
    for (const browser of [...this.browserConnections.values()]) {
      this.closeBrowser(browser);
    }
  }

  private revalidateBrowserSessions(): void {
    for (const browser of [...this.browserConnections.values()]) {
      let active = false;
      try {
        active = this.isSessionActive(browser.sessionId);
      } catch {
        active = false;
      }
      if (!active) this.closeBrowser(browser);
    }
  }

  registerBrowser(socket: WebSocket, sessionId: string, label: string): void {
    const id = crypto.randomUUID();
    const browser: BrowserConnection = {
      id,
      socket,
      sessionId,
      label: label || "Unknown device",
      subscriptions: new Set(),
      pendingRpc: new Map(),
    };
    this.browserConnections.set(id, browser);
    send(socket, {
      type: "ready",
      connectionId: id,
      hosts: this.listHostSummaries(),
    });

    socket.on("message", (raw) => {
      void this.handleBrowserRaw(browser, raw.toString());
    });
    socket.on("close", () => {
      if (this.browserConnections.has(id)) {
        this.browserConnections.delete(id);
        this.releaseBrowserLeases(id);
      }
    });
    socket.on("error", () => {
      if (this.browserConnections.has(id)) {
        this.browserConnections.delete(id);
        this.releaseBrowserLeases(id);
      }
    });
  }

  private async handleBrowserRaw(
    browser: BrowserConnection,
    raw: string
  ): Promise<void> {
    let sessionActive = false;
    try {
      sessionActive = this.isSessionActive(browser.sessionId);
    } catch {
      sessionActive = false;
    }
    if (!sessionActive) {
      this.closeBrowser(browser);
      return;
    }

    let message: BrowserClientMessage;
    try {
      message = parseBrowserClientMessage(JSON.parse(raw));
    } catch {
      send(browser.socket, {
        type: "error",
        code: "bad_frame",
        message: "Invalid browser message",
      });
      return;
    }

    this.touchLeases(browser.id);
    switch (message.type) {
      case "ping":
        send(browser.socket, { type: "pong", nonce: message.nonce });
        return;
      case "subscribe":
        browser.subscriptions.add(message.hostId);
        this.sendPendingServerRequests(browser, message.hostId);
        this.sendLeasesForHost(browser, message.hostId);
        return;
      case "lease.acquire":
        await this.handleLeaseAcquire(
          browser,
          message.id,
          message.hostId,
          message.threadId
        );
        return;
      case "lease.release":
        this.handleLeaseRelease(
          browser,
          message.id,
          message.hostId,
          message.threadId
        );
        return;
      case "server.response":
        this.handleServerResponse(browser, message);
        return;
      case "rpc":
        await this.handleBrowserRpc(browser, message);
        return;
    }
  }

  private async handleBrowserRpc(
    browser: BrowserConnection,
    message: Extract<BrowserClientMessage, { type: "rpc" }>
  ): Promise<void> {
    if (!ALLOWED_CLIENT_METHODS.has(message.method)) {
      send(browser.socket, {
        type: "rpc.response",
        id: message.id,
        error: {
          code: -32003,
          message: `Method not allowed: ${message.method}`,
        },
      });
      return;
    }

    const threadId = readThreadId(message.params);
    if (LEASE_CLIENT_METHODS.has(message.method) && threadId) {
      const lease = this.acquireLease(browser, message.hostId, threadId);
      if (!lease) {
        send(browser.socket, {
          type: "rpc.response",
          id: message.id,
          error: {
            code: -32010,
            message: "Thread is controlled by another device",
          },
        });
        return;
      }
    }

    const host = this.getHost(message.hostId);
    if (!host?.authenticated) {
      send(browser.socket, {
        type: "rpc.response",
        id: message.id,
        error: { code: -32001, message: "Host is offline" },
      });
      return;
    }

    const hostRequestId = crypto.randomUUID();
    host.pendingRpc.set(hostRequestId, {
      browserConnectionId: browser.id,
      browserRequestId: message.id,
      method: message.method,
      threadId,
    });
    send(host.socket, {
      type: "rpc.request",
      id: hostRequestId,
      method: message.method,
      params: message.params,
    });
  }

  private acquireLease(
    browser: BrowserConnection,
    hostId: string,
    threadId: string
  ): LeaseState | null {
    const current = this.db
      .select()
      .from(leases)
      .where(and(eq(leases.hostId, hostId), eq(leases.threadId, threadId)))
      .get();
    const currentTime = now();
    if (
      current &&
      current.connectionId !== browser.id &&
      current.staleAt > currentTime
    ) {
      return null;
    }
    if (current) {
      this.db
        .update(leases)
        .set({
          connectionId: browser.id,
          deviceLabel: browser.label,
          heartbeatAt: currentTime,
          staleAt: currentTime + LEASE_TTL_MS,
        })
        .where(and(eq(leases.hostId, hostId), eq(leases.threadId, threadId)))
        .run();
    } else {
      this.db
        .insert(leases)
        .values({
          hostId,
          threadId,
          connectionId: browser.id,
          deviceLabel: browser.label,
          acquiredAt: currentTime,
          heartbeatAt: currentTime,
          staleAt: currentTime + LEASE_TTL_MS,
          turnId: null,
        })
        .run();
    }
    const lease = this.db
      .select()
      .from(leases)
      .where(and(eq(leases.hostId, hostId), eq(leases.threadId, threadId)))
      .get();
    const state: LeaseState = {
      hostId,
      threadId,
      connectionId: browser.id,
      deviceLabel: browser.label,
      acquiredAt: lease?.acquiredAt ?? currentTime,
      heartbeatAt: lease?.heartbeatAt ?? currentTime,
      staleAt: lease?.staleAt ?? currentTime + LEASE_TTL_MS,
      turnId: lease?.turnId ?? null,
      mine: true,
    };
    this.broadcastLeaseState(state);
    return state;
  }

  private broadcastLeaseState(state: LeaseState): void {
    for (const browser of this.browserConnections.values()) {
      if (!browser.subscriptions.has(state.hostId)) continue;
      send(browser.socket, {
        type: "lease.state",
        lease: { ...state, mine: state.connectionId === browser.id },
      });
    }
  }
  private handleLeaseAcquire(
    browser: BrowserConnection,
    requestId: string,
    hostId: string,
    threadId: string
  ): void {
    if (!this.getHost(hostId)?.authenticated) {
      send(browser.socket, {
        type: "rpc.response",
        id: requestId,
        error: { code: -32001, message: "Host is offline" },
      });
      return;
    }
    const state = this.acquireLease(browser, hostId, threadId);
    if (!state) {
      send(browser.socket, {
        type: "rpc.response",
        id: requestId,
        error: {
          code: -32010,
          message: "Thread is controlled by another device",
        },
      });
      return;
    }
    send(browser.socket, {
      type: "rpc.response",
      id: requestId,
      result: { ok: true },
    });
  }

  private handleLeaseRelease(
    browser: BrowserConnection,
    requestId: string,
    hostId: string,
    threadId: string
  ): void {
    const current = this.db
      .select()
      .from(leases)
      .where(and(eq(leases.hostId, hostId), eq(leases.threadId, threadId)))
      .get();
    if (current?.connectionId !== browser.id) {
      send(browser.socket, {
        type: "rpc.response",
        id: requestId,
        error: {
          code: -32011,
          message: "Lease is not held by this connection",
        },
      });
      return;
    }
    this.releaseLease(hostId, threadId);
    send(browser.socket, {
      type: "rpc.response",
      id: requestId,
      result: { ok: true },
    });
  }

  private touchLeases(connectionId: string): void {
    const heartbeatAt = now();
    this.db
      .update(leases)
      .set({ heartbeatAt, staleAt: heartbeatAt + LEASE_TTL_MS })
      .where(eq(leases.connectionId, connectionId))
      .run();
  }

  private releaseLease(hostId: string, threadId: string): void {
    this.db
      .delete(leases)
      .where(and(eq(leases.hostId, hostId), eq(leases.threadId, threadId)))
      .run();
    this.broadcastToHostSubscribers(hostId, {
      type: "lease.released",
      hostId,
      threadId,
    });
  }

  acceptHost(socket: WebSocket): void {
    let connection: HostConnection | null = null;

    socket.on("message", (raw) => {
      void this.handleHostRaw(
        socket,
        raw.toString(),
        (next) => {
          connection = next;
        },
        () => connection
      );
    });
    socket.on("close", () => {
      if (
        connection?.authenticated &&
        this.hostConnections.get(connection.hostId) === connection
      ) {
        this.markHostOffline(connection.hostId);
      }
    });
    socket.on("error", () => {
      if (
        connection?.authenticated &&
        this.hostConnections.get(connection.hostId) === connection
      ) {
        this.markHostOffline(connection.hostId);
      }
    });
  }

  private async handleHostRaw(
    socket: WebSocket,
    raw: string,
    setConnection: (connection: HostConnection) => void,
    getConnection: () => HostConnection | null
  ): Promise<void> {
    let message: AgentClientMessage;
    try {
      message = parseAgentClientMessage(JSON.parse(raw));
    } catch {
      send(socket, {
        type: "error",
        code: "bad_frame",
        message: "Invalid Host Agent message",
      });
      return;
    }

    if (message.type === "enroll.begin") {
      const existing = this.db
        .select()
        .from(hosts)
        .where(eq(hosts.id, message.hostId))
        .get();
      if (existing?.enrolledAt) {
        send(socket, {
          type: "error",
          code: "already_enrolled",
          message: "Host is already enrolled",
        });
        return;
      }
      const descriptor = hostDescriptorFromMessage(message);
      const metadataColumns = hostMetadataColumns(descriptor);
      const missing = missingHostCapabilities(descriptor.capabilities);
      if (missing.length > 0) {
        this.db
          .insert(hosts)
          .values({
            id: descriptor.hostId,
            name: message.name,
            publicKey: descriptor.publicKey,
            status: "incompatible",
            ...metadataColumns,
            pendingCodeHash: null,
            enrollmentExpiresAt: null,
            enrolledAt: null,
            lastSeenAt: now(),
          })
          .onConflictDoUpdate({
            target: hosts.id,
            set: {
              name: message.name,
              publicKey: descriptor.publicKey,
              status: "incompatible",
              ...metadataColumns,
              lastSeenAt: now(),
            },
          })
          .run();
        send(socket, {
          type: "error",
          code: "incompatible",
          message: `Host is missing required capabilities: ${missing.join(", ")}`,
        });
        socket.close(1008, "incompatible host");
        this.broadcastHosts();
        return;
      }
      const expiresAt = now() + ENROLLMENT_TTL_MS;
      const rows = {
        id: descriptor.hostId,
        name: message.name,
        publicKey: descriptor.publicKey,
        status: "pending",
        ...metadataColumns,
        pendingCodeHash: message.codeHash,
        enrollmentExpiresAt: expiresAt,
        enrolledAt: null,
        lastSeenAt: now(),
      };
      this.db
        .insert(hosts)
        .values(rows)
        .onConflictDoUpdate({ target: hosts.id, set: rows })
        .run();
      const connection: HostConnection = {
        ...descriptor,
        socket,
        authenticated: false,
        challengeNonce: null,
        challengePurpose: null,
        lastSeq: 0,
        pendingRpc: new Map(),
      };
      setConnection(connection);
      this.hostConnections.set(descriptor.hostId, connection);
      send(socket, { type: "enroll.pending", expiresAt });
      this.broadcastHosts();
      return;
    }

    if (message.type === "host.hello") {
      const row = this.db
        .select()
        .from(hosts)
        .where(eq(hosts.id, message.hostId))
        .get();
      if (
        !row?.enrolledAt ||
        !row.publicKey ||
        row.publicKey !== message.publicKey
      ) {
        send(socket, {
          type: "error",
          code: "host_unknown",
          message: "Host enrollment was not found",
        });
        return;
      }
      const connection: HostConnection = {
        ...hostDescriptorFromMessage(message),
        socket,
        authenticated: false,
        challengeNonce: null,
        challengePurpose: null,
        lastSeq: 0,
        pendingRpc: new Map(),
      };
      setConnection(connection);
      this.issueChallenge(connection, "session");
      return;
    }

    const connection = getConnection();
    if (!connection) {
      send(socket, {
        type: "error",
        code: "not_authenticated",
        message: "Authenticate before sending Host messages",
      });
      return;
    }

    if (message.type === "auth.signature") {
      await this.handleHostSignature(connection, message.signature);
      return;
    }

    if (!connection.authenticated) {
      send(socket, {
        type: "error",
        code: "not_authenticated",
        message: "Authenticate before sending Host messages",
      });
      return;
    }

    if (message.type === "rpc.response") {
      this.handleHostRpcResponse(connection, message);
      return;
    }

    if (message.type === "server.request") {
      this.handleHostServerRequest(connection, message);
      return;
    }

    if (message.type === "notification") {
      this.handleHostNotification(connection, message.method, message.params);
      return;
    }

    if (message.type === "pong") {
      return;
    }
  }

  private issueChallenge(
    connection: HostConnection,
    purpose: "enrollment" | "session"
  ): void {
    const nonce = crypto.randomBytes(32).toString("base64url");
    connection.challengeNonce = nonce;
    connection.challengePurpose = purpose;
    send(connection.socket, { type: "challenge", nonce, purpose });
  }

  private async handleHostSignature(
    connection: HostConnection,
    signature: string
  ): Promise<void> {
    if (
      !connection.challengeNonce ||
      !connection.publicKey ||
      !connection.challengePurpose
    ) {
      send(connection.socket, {
        type: "error",
        code: "no_challenge",
        message: "No authentication challenge is active",
      });
      return;
    }
    const valid = await ed.verifyAsync(
      Buffer.from(signature, "base64url"),
      Buffer.from(connection.challengeNonce, "utf8"),
      Buffer.from(connection.publicKey, "base64url")
    );
    if (!valid) {
      send(connection.socket, {
        type: "error",
        code: "bad_signature",
        message: "Host signature verification failed",
      });
      connection.socket.close(1008, "bad signature");
      return;
    }
    const purpose = connection.challengePurpose;
    connection.challengeNonce = null;
    connection.challengePurpose = null;
    if (purpose === "session") {
      const missing = missingHostCapabilities(connection.capabilities);
      if (missing.length > 0) {
        this.db
          .update(hosts)
          .set({
            status: "incompatible",
            ...hostMetadataColumns(connection),
            lastSeenAt: now(),
          })
          .where(eq(hosts.id, connection.hostId))
          .run();
        this.invalidateActiveHostForIncompatibility(
          connection.hostId,
          connection.socket
        );
        send(connection.socket, {
          type: "error",
          code: "incompatible",
          message: `Host is missing required capabilities: ${missing.join(", ")}`,
        });
        connection.socket.close(1008, "incompatible host");
        this.broadcastHosts();
        return;
      }
      connection.authenticated = true;
      const previous = this.hostConnections.get(connection.hostId);
      this.hostConnections.set(connection.hostId, connection);
      this.db
        .update(hosts)
        .set({
          status: "online",
          ...hostMetadataColumns(connection),
          lastSeenAt: now(),
        })
        .where(eq(hosts.id, connection.hostId))
        .run();
      if (previous && previous !== connection) {
        previous.authenticated = false;
        previous.socket.close(1008, "superseded by authenticated reconnect");
      }
      send(connection.socket, { type: "auth.ok", hostId: connection.hostId });
      this.broadcastHosts();
      return;
    }
    connection.authenticated = true;
    this.db
      .update(hosts)
      .set({ status: "online", lastSeenAt: now(), enrolledAt: now() })
      .where(eq(hosts.id, connection.hostId))
      .run();
    send(connection.socket, { type: "auth.ok", hostId: connection.hostId });
    this.broadcastHosts();
  }

  approveEnrollment(code: string): HostSummary {
    const codeHash = enrollmentCodeHash(code);
    const row = this.db
      .select()
      .from(hosts)
      .where(
        and(
          eq(hosts.pendingCodeHash, codeHash),
          eq(hosts.status, "pending"),
          isNull(hosts.enrolledAt)
        )
      )
      .get();
    const currentTime = now();
    if (
      !row ||
      !row.enrollmentExpiresAt ||
      row.enrollmentExpiresAt <= currentTime
    ) {
      throw new Error("Enrollment code is invalid or expired");
    }
    this.db
      .update(hosts)
      .set({
        pendingCodeHash: null,
        enrollmentExpiresAt: null,
        enrolledAt: currentTime,
        status: "offline",
        lastSeenAt: currentTime,
      })
      .where(eq(hosts.id, row.id))
      .run();
    const connection = this.getHost(row.id);
    if (connection) {
      send(connection.socket, { type: "enroll.approved", hostId: row.id });
      this.issueChallenge(connection, "enrollment");
    }
    this.broadcastHosts();
    return this.toSummary(row.id);
  }

  private handleHostRpcResponse(
    connection: HostConnection,
    message: Extract<AgentClientMessage, { type: "rpc.response" }>
  ): void {
    const pending = connection.pendingRpc.get(message.id);
    if (!pending) return;
    connection.pendingRpc.delete(message.id);
    const browser = this.getBrowser(pending.browserConnectionId);
    if (browser) {
      send(browser.socket, {
        type: "rpc.response",
        id: pending.browserRequestId,
        ...(message.result !== undefined ? { result: message.result } : {}),
        ...(message.error ? { error: message.error } : {}),
      });
    }
    if (pending.method === "turn/start" && !message.error) {
      const turnId = readTurnId(message.result);
      if (turnId && pending.threadId) {
        this.db
          .update(leases)
          .set({ turnId, heartbeatAt: now(), staleAt: now() + LEASE_TTL_MS })
          .where(
            and(
              eq(leases.hostId, connection.hostId),
              eq(leases.threadId, pending.threadId)
            )
          )
          .run();
      }
    }
    this.cacheThreads(connection.hostId, message.result);
  }

  private handleHostServerRequest(
    connection: HostConnection,
    message: Extract<AgentClientMessage, { type: "server.request" }>
  ): void {
    if (!ALLOWED_SERVER_METHODS.has(message.method)) {
      send(connection.socket, {
        type: "server.response",
        id: message.id,
        error: {
          code: -32003,
          message: `Server request not allowed: ${message.method}`,
        },
      });
      return;
    }
    const pending: PendingServerRequest = {
      // App-server request ids are only unique within one Host. The Gateway
      // multiplexes several Hosts, so approvals need a Gateway-wide id.
      id: crypto.randomUUID(),
      hostId: connection.hostId,
      agentRequestId: message.id,
      method: message.method,
      params: message.params,
      createdAt: now(),
    };
    this.serverRequests.set(pending.id, pending);
    for (const browser of this.browserConnections.values()) {
      if (browser.subscriptions.has(connection.hostId)) {
        send(browser.socket, {
          type: "server.request",
          id: pending.id,
          hostId: pending.hostId,
          method: pending.method,
          params: pending.params,
        });
      }
    }
  }

  private sendLeasesForHost(browser: BrowserConnection, hostId: string): void {
    const rows = this.db
      .select()
      .from(leases)
      .where(eq(leases.hostId, hostId))
      .all();
    for (const row of rows) {
      send(browser.socket, {
        type: "lease.state",
        lease: {
          hostId: row.hostId,
          threadId: row.threadId,
          connectionId: row.connectionId,
          deviceLabel: row.deviceLabel,
          acquiredAt: row.acquiredAt,
          heartbeatAt: row.heartbeatAt,
          staleAt: row.staleAt,
          turnId: row.turnId,
          mine: row.connectionId === browser.id,
        },
      });
    }
  }
  private sendPendingServerRequests(
    browser: BrowserConnection,
    hostId: string
  ): void {
    for (const pending of this.serverRequests.values()) {
      if (pending.hostId !== hostId) continue;
      send(browser.socket, {
        type: "server.request",
        id: pending.id,
        hostId: pending.hostId,
        method: pending.method,
        params: pending.params,
      });
    }
  }

  private handleServerResponse(
    browser: BrowserConnection,
    message: Extract<BrowserClientMessage, { type: "server.response" }>
  ): void {
    const pending = this.serverRequests.get(message.id);
    if (!pending || pending.hostId !== message.hostId) {
      send(browser.socket, {
        type: "error",
        code: "unknown_request",
        message: "Approval request is no longer active",
      });
      return;
    }
    this.serverRequests.delete(message.id);
    const host = this.getHost(pending.hostId);
    if (host?.authenticated) {
      send(host.socket, {
        type: "server.response",
        id: pending.agentRequestId,
        ...(message.result !== undefined ? { result: message.result } : {}),
        ...(message.error ? { error: message.error } : {}),
      });
    }
    this.broadcastToHostSubscribers(pending.hostId, {
      type: "server.request.resolved",
      id: pending.id,
      hostId: pending.hostId,
    });
  }

  private handleHostNotification(
    connection: HostConnection,
    method: string,
    params: unknown
  ): void {
    connection.lastSeq += 1;
    const seq = connection.lastSeq;
    this.broadcastToHostSubscribers(connection.hostId, {
      type: "notification",
      hostId: connection.hostId,
      method,
      params,
      seq,
    });
    if (method === "turn/completed" || method === "turn/interrupted") {
      const ids = readNotificationThreadAndTurn(params);
      if (ids.threadId) this.releaseLease(connection.hostId, ids.threadId);
    }
    this.cacheThreads(connection.hostId, params);
  }

  private cacheThreads(hostId: string, value: unknown): void {
    if (!value || typeof value !== "object") return;
    const record = value as Record<string, unknown>;
    const candidates: unknown[] = [];
    if (Array.isArray(record.data)) candidates.push(...record.data);
    if (record.thread) candidates.push(record.thread);
    if (record.id && record.cwd) candidates.push(record);
    for (const candidate of candidates) {
      if (!candidate || typeof candidate !== "object") continue;
      const thread = candidate as Record<string, unknown>;
      if (typeof thread.id !== "string") continue;
      const status =
        typeof thread.status === "object" &&
        thread.status &&
        "type" in thread.status
          ? String((thread.status as Record<string, unknown>).type)
          : "unknown";
      const updatedAt =
        typeof thread.updatedAt === "number"
          ? thread.updatedAt
          : Math.floor(Date.now() / 1000);
      const title =
        typeof thread.name === "string" && thread.name.length > 0
          ? thread.name
          : typeof thread.preview === "string" && thread.preview.length > 0
            ? thread.preview.slice(0, 80)
            : "Untitled thread";
      const projectId =
        typeof thread.projectId === "string" ? thread.projectId : null;
      const preview = typeof thread.preview === "string" ? thread.preview : "";
      const values = {
        hostId,
        threadId: thread.id,
        projectId,
        title,
        preview,
        status,
        updatedAt,
        cachedAt: Date.now(),
      };
      this.db
        .insert(threadSummaries)
        .values(values)
        .onConflictDoUpdate({
          target: [threadSummaries.hostId, threadSummaries.threadId],
          set: values,
        })
        .run();
    }
  }

  private invalidateActiveHostForIncompatibility(
    hostId: string,
    rejectingSocket: WebSocket
  ): void {
    const active = this.hostConnections.get(hostId);
    if (!active) return;
    active.authenticated = false;
    this.markHostOffline(hostId, "incompatible");
    if (active.socket !== rejectingSocket)
      active.socket.close(1008, "incompatible host");
  }

  private markHostOffline(
    hostId: string,
    status: "offline" | "incompatible" = "offline"
  ): void {
    const connection = this.hostConnections.get(hostId);
    if (!connection) return;
    this.hostConnections.delete(hostId);
    this.db
      .update(hosts)
      .set({ status, lastSeenAt: now() })
      .where(eq(hosts.id, hostId))
      .run();
    for (const pending of connection.pendingRpc.values()) {
      const browser = this.getBrowser(pending.browserConnectionId);
      if (browser) {
        send(browser.socket, {
          type: "rpc.response",
          id: pending.browserRequestId,
          error: { code: -32001, message: "Host disconnected" },
        });
      }
    }
    for (const [id, pending] of this.serverRequests) {
      if (pending.hostId !== hostId) continue;
      this.serverRequests.delete(id);
      this.broadcastToHostSubscribers(hostId, {
        type: "server.request.resolved",
        id,
        hostId,
      });
    }
    this.broadcastHostStatus(hostId);
  }

  private expirePendingRequests(): void {
    const currentTime = now();
    for (const [id, pending] of this.serverRequests) {
      if (pending.createdAt + SERVER_REQUEST_TTL_MS < currentTime) {
        this.serverRequests.delete(id);
        const host = this.getHost(pending.hostId);
        if (host?.authenticated) {
          send(host.socket, {
            type: "server.response",
            id: pending.agentRequestId,
            error: { code: -32004, message: "Approval request expired" },
          });
        }
        this.broadcastToHostSubscribers(pending.hostId, {
          type: "server.request.resolved",
          id,
          hostId: pending.hostId,
        });
      }
    }
    const expired = this.db
      .select()
      .from(leases)
      .where(lt(leases.staleAt, currentTime))
      .all();
    for (const lease of expired) {
      this.releaseLease(lease.hostId, lease.threadId);
    }
  }

  cachedThreads(hostId: string): unknown[] {
    return this.db
      .select()
      .from(threadSummaries)
      .where(eq(threadSummaries.hostId, hostId))
      .all();
  }
}
