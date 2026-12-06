import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import type { HostSummary, LeaseState } from "@gpt-remote/protocol";
import type { ServerRequest } from "./types";
import type { ConnectionState, NotificationEvent } from "./realtime";

export interface GatewayContextValue {
  hosts: HostSummary[];
  connectionState: ConnectionState;
  notifications: NotificationEvent[];
  serverRequests: ServerRequest[];
  leases: Record<string, LeaseState>;
  lastError: string | null;
  request(hostId: string, method: string, params: unknown): Promise<unknown>;
  acquireLease(hostId: string, threadId: string): Promise<unknown>;
  respondToServerRequest(
    hostId: string,
    id: string,
    result?: unknown,
    error?: { code: number; message: string }
  ): void;
  clearError(): void;
}

const GatewayContext = createContext<GatewayContextValue | null>(null);

export function useGateway(): GatewayContextValue {
  const value = useContext(GatewayContext);
  if (!value) throw new Error("useGateway must be used inside GatewayProvider");
  return value;
}

function leaseKey(hostId: string, threadId: string): string {
  return `${hostId}:${threadId}`;
}

export function GatewayProvider({ children }: { children: ReactNode }) {
  const [hosts, setHosts] = useState<HostSummary[]>([]);
  const [connectionState, setConnectionState] =
    useState<ConnectionState>("connecting");
  const [notifications, setNotifications] = useState<NotificationEvent[]>([]);
  const [serverRequests, setServerRequests] = useState<ServerRequest[]>([]);
  const [leases, setLeases] = useState<Record<string, LeaseState>>({});
  const [lastError, setLastError] = useState<string | null>(null);
  const socketRef = useState<{
    current: import("./realtime").GatewaySocket | null;
  }>(() => ({ current: null }))[0];

  useEffect(() => {
    let active = true;
    let instance: import("./realtime").GatewaySocket | null = null;
    void import("./realtime").then(({ GatewaySocket }) => {
      if (!active) return;
      instance = new GatewaySocket({
        onState: (state) => setConnectionState(state),
        onHosts: (incoming) => {
          setHosts((current) => {
            const merged = new Map(current.map((host) => [host.id, host]));
            for (const host of incoming) merged.set(host.id, host);
            return [...merged.values()];
          });
        },
        onLease: (lease) => {
          setLeases((current) => ({
            ...current,
            [leaseKey(lease.hostId, lease.threadId)]: lease,
          }));
        },
        onLeaseReleased: (hostId, threadId) => {
          setLeases((current) => {
            const next = { ...current };
            delete next[leaseKey(hostId, threadId)];
            return next;
          });
        },
        onNotification: (event) => {
          setNotifications((current) => {
            if (
              current.some(
                (item) => item.hostId === event.hostId && item.seq === event.seq
              )
            )
              return current;
            return [...current.slice(-1499), event];
          });
        },
        onServerRequest: (request) => {
          setServerRequests((current) => {
            if (current.some((item) => item.id === request.id)) return current;
            return [...current, request];
          });
        },
        onServerRequestResolved: (id) => {
          setServerRequests((current) =>
            current.filter((item) => item.id !== id)
          );
        },
        onError: (message) => setLastError(message),
      });
      socketRef.current = instance;
      instance.connect();
    });
    return () => {
      active = false;
      instance?.close();
      socketRef.current = null;
    };
  }, [socketRef]);

  const request = useCallback(
    async (hostId: string, method: string, params: unknown) => {
      const socket = socketRef.current;
      if (!socket) throw new Error("网关未连接");
      return socket.request(hostId, method, params);
    },
    [socketRef]
  );

  const acquireLease = useCallback(
    async (hostId: string, threadId: string) => {
      const socket = socketRef.current;
      if (!socket) throw new Error("网关未连接");
      return socket.acquireLease(hostId, threadId);
    },
    [socketRef]
  );

  const respondToServerRequest = useCallback(
    (
      hostId: string,
      id: string,
      result?: unknown,
      error?: { code: number; message: string }
    ) => {
      socketRef.current?.sendServerResponse(hostId, id, result, error);
    },
    [socketRef]
  );

  const value = useMemo<GatewayContextValue>(
    () => ({
      hosts,
      connectionState,
      notifications,
      serverRequests,
      leases,
      lastError,
      request,
      acquireLease,
      respondToServerRequest,
      clearError: () => setLastError(null),
    }),
    [
      hosts,
      connectionState,
      notifications,
      serverRequests,
      leases,
      lastError,
      request,
      acquireLease,
      respondToServerRequest,
    ]
  );

  return (
    <GatewayContext.Provider value={value}>{children}</GatewayContext.Provider>
  );
}
