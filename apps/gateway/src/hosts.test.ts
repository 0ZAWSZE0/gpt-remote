import { EventEmitter } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import * as ed from "@noble/ed25519";
import type { WebSocket } from "ws";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { GatewayConfig } from "./config.js";
import { openDatabase, type DatabaseContext } from "./db/index.js";
import { HostRegistry, REQUIRED_HOST_CAPABILITIES, enrollmentCodeHash, missingHostCapabilities } from "./hosts.js";

class FakeSocket extends EventEmitter {
  readyState = 1;
  sent: Array<Record<string, unknown>> = [];
  closed: { code?: number; reason?: string } | null = null;

  send(value: string): void {
    this.sent.push(JSON.parse(value) as Record<string, unknown>);
  }

  close(code?: number, reason?: string): void {
    this.readyState = 3;
    this.closed = { ...(code !== undefined ? { code } : {}), ...(reason !== undefined ? { reason } : {}) };
    this.emit("close");
  }

  messages(type: string): Array<Record<string, unknown>> {
    return this.sent.filter((message) => message.type === type);
  }

  latest(type: string): Record<string, unknown> | undefined {
    return this.messages(type).at(-1);
  }
}

function asWebSocket(socket: FakeSocket): WebSocket {
  return socket as unknown as WebSocket;
}

function sendJson(socket: FakeSocket, message: unknown): void {
  socket.emit("message", Buffer.from(JSON.stringify(message)));
}

async function waitFor(
  socket: FakeSocket,
  predicate: (message: Record<string, unknown>) => boolean,
  timeoutMs = 2_000,
): Promise<Record<string, unknown>> {
  const startedAt = Date.now();
  while (Date.now() - startedAt < timeoutMs) {
    const message = socket.sent.find(predicate);
    if (message) return message;
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  throw new Error(`Timed out waiting for socket message. Received: ${JSON.stringify(socket.sent)}`);
}

interface HostIdentity {
  secretKey: Uint8Array;
  publicKey: string;
}

function createHostIdentity(seed: number): HostIdentity {
  const secretKey = new Uint8Array(Array.from({ length: 32 }, (_, index) => seed + index));
  return { secretKey, publicKey: Buffer.from(ed.getPublicKey(secretKey)).toString("base64url") };
}

async function enrollAndAuthenticateHost(
  socket: FakeSocket,
  options: { hostId: string; code: string; identity: HostIdentity; capabilities?: string[] },
): Promise<void> {
  sendJson(socket, {
    type: "enroll.begin",
    hostId: options.hostId,
    name: "Test Host",
    codeHash: enrollmentCodeHash(options.code),
    publicKey: options.identity.publicKey,
    agentVersion: "0.1.0-test",
    platform: "windows",
    capabilities: options.capabilities ?? [...REQUIRED_HOST_CAPABILITIES],
  });
  await waitFor(socket, (message) => message.type === "enroll.pending");
  registry.approveEnrollment(options.code);
  const challenge = await waitFor(
    socket,
    (message) => message.type === "challenge" && message.purpose === "enrollment",
  );
  const signature = await ed.signAsync(
    new TextEncoder().encode(String(challenge.nonce)),
    options.identity.secretKey,
  );
  sendJson(socket, { type: "auth.signature", signature: Buffer.from(signature).toString("base64url") });
  await waitFor(socket, (message) => message.type === "auth.ok");
}

async function authenticateEnrolledHost(
  socket: FakeSocket,
  options: { hostId: string; identity: HostIdentity; capabilities?: string[] },
): Promise<void> {
  sendJson(socket, {
    type: "host.hello",
    hostId: options.hostId,
    publicKey: options.identity.publicKey,
    agentVersion: "0.1.0-test",
    platform: "windows",
    capabilities: options.capabilities ?? [...REQUIRED_HOST_CAPABILITIES],
  });
  const challenge = await waitFor(
    socket,
    (message) => message.type === "challenge" && message.purpose === "session",
  );
  const signature = await ed.signAsync(
    new TextEncoder().encode(String(challenge.nonce)),
    options.identity.secretKey,
  );
  sendJson(socket, { type: "auth.signature", signature: Buffer.from(signature).toString("base64url") });
  await waitFor(socket, (message) => message.type === "auth.ok");
}

let directory: string;
let database: DatabaseContext;
let registry: HostRegistry;
let sessionActive: boolean;

beforeEach(() => {
  directory = mkdtempSync(path.join(tmpdir(), "gpt-remote-hosts-"));
  const config: GatewayConfig = {
    host: "127.0.0.1",
    port: 0,
    dataDir: directory,
    dbPath: path.join(directory, "gateway.db"),
    webDistDir: path.join(directory, "missing-web-dist"),
    sessionDays: 30,
    bootstrapTokenPath: path.join(directory, "bootstrap-token"),
  };
  database = openDatabase(config);
  sessionActive = true;
  registry = new HostRegistry(database, {
    isSessionActive: () => sessionActive,
  });
});

afterEach(() => {
  database.sqlite.close();
  rmSync(directory, { recursive: true, force: true });
});

describe("Host capability gate", () => {
  it("reports every missing required capability", () => {
    expect(missingHostCapabilities([])).toEqual([...REQUIRED_HOST_CAPABILITIES]);
    expect(missingHostCapabilities([...REQUIRED_HOST_CAPABILITIES])).toEqual([]);
  });
});

describe("Browser WebSocket session revalidation", () => {
  it("closes a browser socket and rejects later messages when its session expires", async () => {
    const browser = new FakeSocket();
    registry.registerBrowser(asWebSocket(browser), "expiring-session", "Phone browser");
    await waitFor(browser, (message) => message.type === "ready");

    sessionActive = false;
    sendJson(browser, { type: "ping", nonce: "after-expiry" });

    const rejection = await waitFor(
      browser,
      (message) => message.type === "error" && message.code === "session_inactive",
    );
    expect(rejection.message).toBe("Session is no longer active");
    expect(browser.closed).toEqual({
      code: 1008,
      reason: "Session is no longer active",
    });
    expect(browser.messages("pong")).toHaveLength(0);
  });
});

describe("HostRegistry relay", () => {
  it("rejects an incompatible Host enrollment and leaves it ineligible for execution", async () => {
    const hostId = "host-incompatible";
    const identity = createHostIdentity(1);
    const hostSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(hostSocket));
    sendJson(hostSocket, {
      type: "enroll.begin",
      hostId,
      name: "Incomplete Host",
      codeHash: enrollmentCodeHash("INCO-MPAT"),
      publicKey: identity.publicKey,
      agentVersion: "0.1.0-test",
      platform: "windows",
      capabilities: REQUIRED_HOST_CAPABILITIES.slice(0, -1),
    });

    const rejection = await waitFor(hostSocket, (message) => message.type === "error");
    expect(rejection.code).toBe("incompatible");
    expect(hostSocket.closed?.code).toBe(1008);
    expect(hostSocket.messages("enroll.pending")).toHaveLength(0);
    expect(registry.listHostSummaries()).toMatchObject([{ id: hostId, status: "incompatible" }]);

    const browser = new FakeSocket();
    registry.registerBrowser(asWebSocket(browser), "session-one", "Desktop browser");
    await waitFor(browser, (message) => message.type === "ready");
    sendJson(browser, { type: "subscribe", hostId });
    sendJson(browser, { type: "rpc", id: "rpc-incompatible", hostId, method: "model/list", params: {} });
    const denied = await waitFor(
      browser,
      (message) => message.type === "rpc.response" && message.id === "rpc-incompatible",
    );
    expect(denied.error).toMatchObject({ code: -32001 });
    expect(hostSocket.messages("rpc.request")).toHaveLength(0);
  });

  it("does not let an unsigned incompatible reconnect downgrade an authenticated Host", async () => {
    const hostId = "host-spoofed-downgrade";
    const identity = createHostIdentity(1);
    const hostSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(hostSocket));
    await enrollAndAuthenticateHost(hostSocket, { hostId, code: "SPOO-F001", identity });

    const spoofSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(spoofSocket));
    sendJson(spoofSocket, {
      type: "host.hello",
      hostId,
      publicKey: identity.publicKey,
      agentVersion: "spoofed",
      platform: "windows",
      capabilities: REQUIRED_HOST_CAPABILITIES.slice(0, -1),
    });

    const challenge = await waitFor(
      spoofSocket,
      (message) => message.type === "challenge" && message.purpose === "session",
      250,
    );
    expect(challenge.purpose).toBe("session");
    expect(spoofSocket.messages("error")).toHaveLength(0);
    expect(spoofSocket.closed).toBeNull();
    expect(hostSocket.closed).toBeNull();
    expect(registry.listHostSummaries()).toMatchObject([
      {
        id: hostId,
        status: "online",
        agentVersion: "0.1.0-test",
        capabilities: [...REQUIRED_HOST_CAPABILITIES],
      },
    ]);

    const browser = new FakeSocket();
    registry.registerBrowser(asWebSocket(browser), "session-one", "Desktop browser");
    await waitFor(browser, (message) => message.type === "ready");
    sendJson(browser, { type: "subscribe", hostId });
    sendJson(browser, { type: "rpc", id: "rpc-spoofed-downgrade", hostId, method: "model/list", params: {} });
    const relayed = await waitFor(hostSocket, (message) => message.type === "rpc.request");
    sendJson(hostSocket, { type: "rpc.response", id: relayed.id, result: { data: [], nextCursor: null } });
    const response = await waitFor(
      browser,
      (message) => message.type === "rpc.response" && message.id === "rpc-spoofed-downgrade",
    );
    expect(response.error).toBeUndefined();
  });

  it("marks an enrolled Host incompatible only after a signed reconnect lacks required capabilities", async () => {
    const hostId = "host-downgrade";
    const identity = createHostIdentity(1);
    const hostSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(hostSocket));
    await enrollAndAuthenticateHost(hostSocket, { hostId, code: "DOWN-GRAD", identity });

    const browser = new FakeSocket();
    registry.registerBrowser(asWebSocket(browser), "session-one", "Desktop browser");
    await waitFor(browser, (message) => message.type === "ready");
    sendJson(browser, { type: "subscribe", hostId });

    const downgradedSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(downgradedSocket));
    sendJson(downgradedSocket, {
      type: "host.hello",
      hostId,
      publicKey: identity.publicKey,
      agentVersion: "0.2.0-incompatible",
      platform: "windows",
      capabilities: REQUIRED_HOST_CAPABILITIES.slice(0, -1),
    });

    const challenge = await waitFor(
      downgradedSocket,
      (message) => message.type === "challenge" && message.purpose === "session",
    );
    expect(downgradedSocket.messages("error")).toHaveLength(0);
    expect(hostSocket.closed).toBeNull();
    expect(registry.listHostSummaries()).toMatchObject([
      {
        id: hostId,
        status: "online",
        agentVersion: "0.1.0-test",
        capabilities: [...REQUIRED_HOST_CAPABILITIES],
      },
    ]);

    const signature = await ed.signAsync(
      new TextEncoder().encode(String(challenge.nonce)),
      identity.secretKey,
    );
    sendJson(downgradedSocket, {
      type: "auth.signature",
      signature: Buffer.from(signature).toString("base64url"),
    });
    const rejection = await waitFor(downgradedSocket, (message) => message.type === "error");
    expect(rejection.code).toBe("incompatible");
    expect(downgradedSocket.closed?.code).toBe(1008);
    expect(hostSocket.closed?.code).toBe(1008);
    expect(registry.listHostSummaries()).toMatchObject([
      { id: hostId, status: "incompatible", agentVersion: "0.2.0-incompatible" },
    ]);

    sendJson(browser, { type: "rpc", id: "rpc-after-downgrade", hostId, method: "model/list", params: {} });
    const denied = await waitFor(
      browser,
      (message) => message.type === "rpc.response" && message.id === "rpc-after-downgrade",
    );
    expect(denied.error).toMatchObject({ code: -32001 });
    expect(hostSocket.messages("rpc.request")).toHaveLength(0);

    const recoveredSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(recoveredSocket));
    await authenticateEnrolledHost(recoveredSocket, { hostId, identity });
    expect(registry.listHostSummaries()).toMatchObject([{ id: hostId, status: "online" }]);
  });

  it("replaces a compatible Host connection only after its signature verifies", async () => {
    const hostId = "host-compatible-reconnect";
    const identity = createHostIdentity(1);
    const activeSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(activeSocket));
    await enrollAndAuthenticateHost(activeSocket, { hostId, code: "COMP-AT01", identity });

    const browser = new FakeSocket();
    registry.registerBrowser(asWebSocket(browser), "session-one", "Desktop browser");
    await waitFor(browser, (message) => message.type === "ready");
    sendJson(browser, { type: "subscribe", hostId });

    const reconnectSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(reconnectSocket));
    sendJson(reconnectSocket, {
      type: "host.hello",
      hostId,
      publicKey: identity.publicKey,
      agentVersion: "0.2.0-next",
      platform: "linux",
      capabilities: [...REQUIRED_HOST_CAPABILITIES],
    });

    const challenge = await waitFor(
      reconnectSocket,
      (message) => message.type === "challenge" && message.purpose === "session",
    );
    expect(reconnectSocket.messages("auth.ok")).toHaveLength(0);
    expect(activeSocket.closed).toBeNull();
    expect(registry.listHostSummaries()).toMatchObject([
      {
        id: hostId,
        status: "online",
        platform: "windows",
        agentVersion: "0.1.0-test",
        capabilities: [...REQUIRED_HOST_CAPABILITIES],
      },
    ]);

    sendJson(browser, { type: "rpc", id: "rpc-before-compatible-signature", hostId, method: "model/list", params: {} });
    const beforeSignature = await waitFor(activeSocket, (message) => message.type === "rpc.request");
    sendJson(activeSocket, { type: "rpc.response", id: beforeSignature.id, result: { data: [], nextCursor: null } });
    await waitFor(
      browser,
      (message) => message.type === "rpc.response" && message.id === "rpc-before-compatible-signature",
    );

    const signature = await ed.signAsync(
      new TextEncoder().encode(String(challenge.nonce)),
      identity.secretKey,
    );
    sendJson(reconnectSocket, {
      type: "auth.signature",
      signature: Buffer.from(signature).toString("base64url"),
    });
    await waitFor(reconnectSocket, (message) => message.type === "auth.ok");
    expect(activeSocket.closed?.code).toBe(1008);
    expect(registry.listHostSummaries()).toMatchObject([
      {
        id: hostId,
        status: "online",
        platform: "linux",
        agentVersion: "0.2.0-next",
        capabilities: [...REQUIRED_HOST_CAPABILITIES],
      },
    ]);

    sendJson(browser, { type: "rpc", id: "rpc-after-compatible-signature", hostId, method: "model/list", params: {} });
    const afterSignature = await waitFor(reconnectSocket, (message) => message.type === "rpc.request");
    sendJson(reconnectSocket, { type: "rpc.response", id: afterSignature.id, result: { data: [], nextCursor: null } });
    const response = await waitFor(
      browser,
      (message) => message.type === "rpc.response" && message.id === "rpc-after-compatible-signature",
    );
    expect(response.error).toBeUndefined();
  });

  it("rejects a replayed enrollment without replacing the enrolled Host public key", async () => {
    const hostId = "host-replay";
    const originalIdentity = createHostIdentity(1);
    const rogueIdentity = createHostIdentity(101);
    const hostSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(hostSocket));
    await enrollAndAuthenticateHost(hostSocket, { hostId, code: "REPL-AY01", identity: originalIdentity });
    hostSocket.close();

    const replaySocket = new FakeSocket();
    registry.acceptHost(asWebSocket(replaySocket));
    sendJson(replaySocket, {
      type: "enroll.begin",
      hostId,
      name: "Replacement Host",
      codeHash: enrollmentCodeHash("ROGUE-001"),
      publicKey: rogueIdentity.publicKey,
      agentVersion: "0.1.0-test",
      platform: "windows",
      capabilities: REQUIRED_HOST_CAPABILITIES.slice(0, -1),
    });
    const replay = await waitFor(replaySocket, (message) => message.type === "error");
    expect(replay.code).toBe("already_enrolled");
    expect(replaySocket.messages("enroll.pending")).toHaveLength(0);

    const reconnectSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(reconnectSocket));
    await authenticateEnrolledHost(reconnectSocket, { hostId, identity: originalIdentity });
    expect(registry.listHostSummaries()).toMatchObject([{ id: hostId, status: "online" }]);

    const rogueSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(rogueSocket));
    sendJson(rogueSocket, {
      type: "host.hello",
      hostId,
      publicKey: rogueIdentity.publicKey,
      agentVersion: "0.1.0-test",
      platform: "windows",
      capabilities: [...REQUIRED_HOST_CAPABILITIES],
    });
    const unknown = await waitFor(rogueSocket, (message) => message.type === "error");
    expect(unknown.code).toBe("host_unknown");
    expect(rogueSocket.messages("challenge")).toHaveLength(0);
  });

  it("enrolls an Ed25519 Host, enforces a single Driver lease, and relays approvals", async () => {
    const hostId = "host-test-1";
    const code = "ABCD-EFGH";
    const secretKey = new Uint8Array(Array.from({ length: 32 }, (_, index) => index + 1));
    const publicKey = Buffer.from(ed.getPublicKey(secretKey)).toString("base64url");
    const hostSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(hostSocket));

    sendJson(hostSocket, {
      type: "enroll.begin",
      hostId,
      name: "Test Host",
      codeHash: enrollmentCodeHash(code),
      publicKey,
      agentVersion: "0.1.0-test",
      platform: "windows",
      capabilities: [...REQUIRED_HOST_CAPABILITIES],
    });
    await waitFor(hostSocket, (message) => message.type === "enroll.pending");

    registry.approveEnrollment(code);
    const enrollmentChallenge = await waitFor(
      hostSocket,
      (message) => message.type === "challenge" && message.purpose === "enrollment",
    );
    const enrollmentSignature = await ed.signAsync(
      new TextEncoder().encode(String(enrollmentChallenge.nonce)),
      secretKey,
    );
    sendJson(hostSocket, {
      type: "auth.signature",
      signature: Buffer.from(enrollmentSignature).toString("base64url"),
    });
    await waitFor(hostSocket, (message) => message.type === "auth.ok");
    expect(registry.listHostSummaries()).toMatchObject([{ id: hostId, status: "online" }]);

    const rogueSocket = new FakeSocket();
    registry.acceptHost(asWebSocket(rogueSocket));
    sendJson(rogueSocket, {
      type: "enroll.begin",
      hostId,
      name: "Rogue Host",
      codeHash: enrollmentCodeHash("ZZZZ-ZZZZ"),
      publicKey: Buffer.from(ed.getPublicKey(new Uint8Array(32).fill(9))).toString("base64url"),
      agentVersion: "0.1.0-test",
      platform: "windows",
      capabilities: [],
    });
    const replay = await waitFor(rogueSocket, (message) => message.type === "error");
    expect(replay.code).toBe("already_enrolled");
    expect(registry.listHostSummaries()).toMatchObject([{ id: hostId, status: "online" }]);

    const browserOne = new FakeSocket();
    registry.registerBrowser(asWebSocket(browserOne), "session-one", "Desktop browser");
    await waitFor(browserOne, (message) => message.type === "ready");
    sendJson(browserOne, { type: "subscribe", hostId });
    await new Promise((resolve) => setTimeout(resolve, 10));

    const browserTwo = new FakeSocket();
    registry.registerBrowser(asWebSocket(browserTwo), "session-two", "Phone browser");
    await waitFor(browserTwo, (message) => message.type === "ready");
    sendJson(browserTwo, { type: "subscribe", hostId });
    await new Promise((resolve) => setTimeout(resolve, 10));

    sendJson(browserOne, { type: "lease.acquire", id: "lease-one", hostId, threadId: "thread-1" });
    const firstLease = await waitFor(
      browserOne,
      (message) => message.type === "rpc.response" && message.id === "lease-one",
    );
    expect(firstLease.error).toBeUndefined();

    sendJson(browserTwo, { type: "lease.acquire", id: "lease-two", hostId, threadId: "thread-1" });
    const blockedLease = await waitFor(
      browserTwo,
      (message) => message.type === "rpc.response" && message.id === "lease-two",
    );
    expect(blockedLease.error).toMatchObject({ code: -32010 });

    sendJson(browserOne, { type: "rpc", id: "rpc-denied", hostId, method: "account/login", params: {} });
    const deniedRpc = await waitFor(
      browserOne,
      (message) => message.type === "rpc.response" && message.id === "rpc-denied",
    );
    expect(deniedRpc.error).toMatchObject({ code: -32003 });
    expect(hostSocket.messages("rpc.request")).toHaveLength(0);

    sendJson(browserOne, { type: "rpc", id: "rpc-allowed", hostId, method: "model/list", params: {} });
    const relayedRpc = await waitFor(hostSocket, (message) => message.type === "rpc.request");
    expect(relayedRpc.method).toBe("model/list");
    sendJson(hostSocket, {
      type: "rpc.response",
      id: relayedRpc.id,
      result: { data: [{ id: "test-model" }], nextCursor: null },
    });
    const rpcResult = await waitFor(
      browserOne,
      (message) => message.type === "rpc.response" && message.id === "rpc-allowed",
    );
    expect(rpcResult.result).toMatchObject({ data: [{ id: "test-model" }] });

    sendJson(hostSocket, {
      type: "server.request",
      id: "approval-1",
      method: "execCommandApproval",
      params: { threadId: "thread-1", reason: "Run a test command" },
    });
    const approval = await waitFor(browserOne, (message) => message.type === "server.request");
    expect(approval).toMatchObject({ method: "execCommandApproval" });
    expect(approval.id).not.toBe("approval-1");
    sendJson(browserOne, {
      type: "server.response",
      id: approval.id,
      hostId,
      result: { decision: "approved" },
    });
    const approvalResponse = await waitFor(
      hostSocket,
      (message) => message.type === "server.response" && message.id === "approval-1",
    );
    expect(approvalResponse.result).toEqual({ decision: "approved" });
    await waitFor(browserOne, (message) => message.type === "server.request.resolved" && message.id === approval.id);

    sendJson(browserOne, { type: "lease.release", id: "lease-release", hostId, threadId: "thread-1" });
    const released = await waitFor(
      browserOne,
      (message) => message.type === "rpc.response" && message.id === "lease-release",
    );
    expect(released.error).toBeUndefined();
  });
});
