import type { HostSummary, LeaseState } from "@gpt-remote/protocol";
import type { ServerRequest } from "./types";

export type ConnectionState = "connecting" | "connected" | "reconnecting" | "offline";

export interface NotificationEvent {
  hostId: string;
  method: string;
  params: Record<string, unknown>;
  seq: number;
  receivedAt: number;
}

export interface GatewayCallbacks {
  onState(state: ConnectionState): void;
  onHosts(hosts: HostSummary[]): void;
  onLease(lease: LeaseState): void;
  onLeaseReleased(hostId: string, threadId: string): void;
  onNotification(event: NotificationEvent): void;
  onServerRequest(request: ServerRequest): void;
  onServerRequestResolved(id: string): void;
  onError(message: string): void;
}

interface PendingRequest {
  resolve(value: unknown): void;
  reject(error: Error): void;
  timer: number;
}

interface RpcErrorShape {
  code: number;
  message: string;
}

export class GatewaySocket {
  private socket: WebSocket | null = null;
  private readonly pending = new Map<string, PendingRequest>();
  private reconnectTimer: number | null = null;
  private pingTimer: number | null = null;
  private reconnectAttempts = 0;
  private manuallyClosed = false;

  constructor(private readonly callbacks: GatewayCallbacks) {}

  connect(): void {
    this.manuallyClosed = false;
    this.open();
  }

  close(): void {
    this.manuallyClosed = true;
    if (this.reconnectTimer !== null) window.clearTimeout(this.reconnectTimer);
    if (this.pingTimer !== null) window.clearInterval(this.pingTimer);
    this.reconnectTimer = null;
    this.pingTimer = null;
    this.socket?.close(1000, "client closing");
    this.socket = null;
  }

  private open(): void {
    if (this.socket && (this.socket.readyState === WebSocket.OPEN || this.socket.readyState === WebSocket.CONNECTING)) {
      return;
    }
    this.callbacks.onState(this.reconnectAttempts > 0 ? "reconnecting" : "connecting");
    const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
    const socket = new WebSocket(`${protocol}//${window.location.host}/ws/browser`);
    this.socket = socket;

    socket.onmessage = (event) => this.handleMessage(event);
    socket.onopen = () => {
      this.reconnectAttempts = 0;
    };
    socket.onerror = () => {
      this.callbacks.onState("offline");
    };
    socket.onclose = () => {
      if (this.socket === socket) this.socket = null;
      if (this.pingTimer !== null) window.clearInterval(this.pingTimer);
      this.pingTimer = null;
      this.rejectPending(new Error("Gateway connection closed"));
      if (!this.manuallyClosed) {
        this.callbacks.onState("reconnecting");
        this.scheduleReconnect();
      }
    };
  }

  private scheduleReconnect(): void {
    if (this.manuallyClosed || this.reconnectTimer !== null) return;
    this.reconnectAttempts += 1;
    const delay = Math.min(1000 * 2 ** Math.min(this.reconnectAttempts - 1, 5), 30_000);
    this.reconnectTimer = window.setTimeout(() => {
      this.reconnectTimer = null;
      this.open();
    }, delay);
  }

  private startPing(): void {
    if (this.pingTimer !== null) window.clearInterval(this.pingTimer);
    this.pingTimer = window.setInterval(() => {
      this.send({ type: "ping", nonce: crypto.randomUUID() });
    }, 15_000);
  }

  private handleMessage(event: MessageEvent<string>): void {
    let message: Record<string, unknown>;
    try {
      message = JSON.parse(event.data) as Record<string, unknown>;
    } catch {
      return;
    }
    const type = message.type;
    if (type === "ready") {
      this.callbacks.onState("connected");
      const hosts = Array.isArray(message.hosts) ? (message.hosts as HostSummary[]) : [];
      this.callbacks.onHosts(hosts);
      this.subscribeAll(hosts);
      this.startPing();
      return;
    }
    if (type === "hosts") {
      const hosts = Array.isArray(message.hosts) ? (message.hosts as HostSummary[]) : [];
      this.callbacks.onHosts(hosts);
      this.subscribeAll(hosts);
      return;
    }
    if (type === "host.status") {
      const host = message.host as HostSummary | undefined;
      if (host) {
        this.callbacks.onHosts([host]);
      }
      return;
    }
    if (type === "rpc.response") {
      const id = String(message.id ?? "");
      const pending = this.pending.get(id);
      if (!pending) return;
      this.pending.delete(id);
      window.clearTimeout(pending.timer);
      const error = message.error as RpcErrorShape | undefined;
      if (error) pending.reject(new Error(`${error.code}: ${error.message}`));
      else pending.resolve(message.result);
      return;
    }
    if (type === "notification") {
      this.callbacks.onNotification({
        hostId: String(message.hostId ?? ""),
        method: String(message.method ?? ""),
        params: (message.params as Record<string, unknown>) ?? {},
        seq: Number(message.seq ?? 0),
        receivedAt: Date.now(),
      });
      return;
    }
    if (type === "lease.state") {
      this.callbacks.onLease(message.lease as LeaseState);
      return;
    }
    if (type === "lease.released") {
      this.callbacks.onLeaseReleased(String(message.hostId ?? ""), String(message.threadId ?? ""));
      return;
    }
    if (type === "server.request") {
      this.callbacks.onServerRequest({
        id: String(message.id ?? ""),
        hostId: String(message.hostId ?? ""),
        method: String(message.method ?? ""),
        params: (message.params as Record<string, unknown>) ?? {},
        receivedAt: Date.now(),
      });
      return;
    }
    if (type === "server.request.resolved") {
      this.callbacks.onServerRequestResolved(String(message.id ?? ""));
      return;
    }
    if (type === "error") {
      this.callbacks.onError(String(message.message ?? "Gateway error"));
    }
  }

  subscribe(hostId: string): void {
    this.send({ type: "subscribe", hostId });
  }

  private subscribeAll(hosts: HostSummary[]): void {
    for (const host of hosts) this.subscribe(host.id);
  }

  request(hostId: string, method: string, params: unknown): Promise<unknown> {
    const id = crypto.randomUUID();
    return new Promise((resolve, reject) => {
      if (!this.socket || this.socket.readyState !== WebSocket.OPEN) {
        reject(new Error("Gateway is not connected"));
        return;
      }
      const timer = window.setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`Request timed out: ${method}`));
      }, 120_000);
      this.pending.set(id, { resolve, reject, timer });
      this.send({ type: "rpc", id, hostId, method, params });
    });
  }

  acquireLease(hostId: string, threadId: string): Promise<unknown> {
    const id = crypto.randomUUID();
    return new Promise((resolve, reject) => {
      if (!this.socket || this.socket.readyState !== WebSocket.OPEN) {
        reject(new Error("Gateway is not connected"));
        return;
      }
      const timer = window.setTimeout(() => {
        this.pending.delete(id);
        reject(new Error("Lease request timed out"));
      }, 15_000);
      this.pending.set(id, { resolve, reject, timer });
      this.send({ type: "lease.acquire", id, hostId, threadId });
    });
  }

  sendServerResponse(
    hostId: string,
    id: string,
    result?: unknown,
    error?: { code: number; message: string },
  ): void {
    this.send({ type: "server.response", hostId, id, result, error });
  }

  private send(message: unknown): void {
    if (this.socket?.readyState === WebSocket.OPEN) {
      this.socket.send(JSON.stringify(message));
    }
  }

  private rejectPending(error: Error): void {
    for (const pending of this.pending.values()) {
      window.clearTimeout(pending.timer);
      pending.reject(error);
    }
    this.pending.clear();
  }
}
