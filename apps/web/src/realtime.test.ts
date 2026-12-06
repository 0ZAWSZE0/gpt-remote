// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { GatewaySocket } from "./realtime";

class FakeWebSocket {
  static OPEN = 1;
  static CONNECTING = 0;
  static instances: FakeWebSocket[] = [];
  readyState = FakeWebSocket.OPEN;
  sent: string[] = [];
  onmessage: ((event: MessageEvent<string>) => void) | null = null;
  onopen: (() => void) | null = null;
  onerror: (() => void) | null = null;
  onclose: (() => void) | null = null;

  constructor(_url: string) {
    FakeWebSocket.instances.push(this);
  }

  send(data: string) {
    this.sent.push(data);
  }

  close() {}

  emit(payload: unknown) {
    this.onmessage?.({ data: JSON.stringify(payload) } as MessageEvent<string>);
  }
}

afterEach(() => {
  FakeWebSocket.instances = [];
  vi.unstubAllGlobals();
});

describe("GatewaySocket", () => {
  it("subscribes to a host when it appears via host.status after ready", () => {
    vi.stubGlobal("WebSocket", FakeWebSocket);
    const socket = new GatewaySocket({
      onState: () => {},
      onHosts: () => {},
      onLease: () => {},
      onLeaseReleased: () => {},
      onNotification: () => {},
      onServerRequest: () => {},
      onServerRequestResolved: () => {},
      onError: () => {},
    });
    socket.connect();
    const ws = FakeWebSocket.instances[0]!;
    ws.emit({ type: "ready", hosts: [] });
    ws.emit({
      type: "host.status",
      host: {
        id: "host-late",
        name: "Late Host",
        status: "online",
        platform: "win32",
      },
    });

    const messages = ws.sent.map(
      (raw) => JSON.parse(raw) as { type: string; hostId?: string }
    );
    expect(messages).toContainEqual({ type: "subscribe", hostId: "host-late" });
    socket.close();
  });

  it("works in non-secure HTTP LAN contexts where crypto.randomUUID is undefined", async () => {
    vi.stubGlobal("WebSocket", FakeWebSocket);
    vi.stubGlobal("crypto", {
      getRandomValues: globalThis.crypto.getRandomValues.bind(
        globalThis.crypto
      ),
    });
    vi.useFakeTimers();
    try {
      const socket = new GatewaySocket({
        onState: () => {},
        onHosts: () => {},
        onLease: () => {},
        onLeaseReleased: () => {},
        onNotification: () => {},
        onServerRequest: () => {},
        onServerRequestResolved: () => {},
        onError: () => {},
      });
      socket.connect();
      const ws = FakeWebSocket.instances[0]!;
      ws.onopen?.();
      ws.emit({ type: "ready", hosts: [] });

      const pendingRpc = socket.request("host-1", "thread/list", {});
      const pendingLease = socket.acquireLease("host-1", "thread-1");

      const sentBeforePing = ws.sent.map(
        (raw) =>
          JSON.parse(raw) as { type: string; id?: string; nonce?: string }
      );
      const rpc = sentBeforePing.find((m) => m.type === "rpc");
      const lease = sentBeforePing.find((m) => m.type === "lease.acquire");
      expect(rpc?.id).toMatch(/^[0-9a-f-]{36}$/i);
      expect(lease?.id).toMatch(/^[0-9a-f-]{36}$/i);

      ws.emit({ type: "rpc.response", id: rpc!.id, result: { ok: true } });
      ws.emit({
        type: "rpc.response",
        id: lease!.id,
        result: { granted: true },
      });
      await expect(pendingRpc).resolves.toEqual({ ok: true });
      await expect(pendingLease).resolves.toEqual({ granted: true });

      vi.advanceTimersByTime(15_000);
      const sentAfterPing = ws.sent.map(
        (raw) => JSON.parse(raw) as { type: string; nonce?: string }
      );
      const ping = sentAfterPing.find((m) => m.type === "ping");
      expect(ping?.nonce).toMatch(/^[0-9a-f-]{36}$/i);
      socket.close();
    } finally {
      vi.useRealTimers();
    }
  });
});
