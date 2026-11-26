import { z } from "zod";

export type JsonPrimitive = string | number | boolean | null;
export type JsonValue = JsonPrimitive | JsonValue[] | { [key: string]: JsonValue };

export type RpcId = string | number;

export interface RpcError {
  code: number;
  message: string;
  data?: unknown;
}

export const rpcErrorSchema = z.object({
  code: z.number(),
  message: z.string(),
  data: z.unknown().optional(),
});

export const hostStatusSchema = z.enum([
  "pending",
  "online",
  "offline",
  "incompatible",
]);

export type HostStatus = z.infer<typeof hostStatusSchema>;

export const hostSummarySchema = z.object({
  id: z.string(),
  name: z.string(),
  status: hostStatusSchema,
  platform: z.string().nullable(),
  agentVersion: z.string().nullable(),
  lastSeenAt: z.number().nullable(),
  capabilities: z.array(z.string()),
});

export type HostSummary = z.infer<typeof hostSummarySchema>;

export const leaseStateSchema = z.object({
  hostId: z.string(),
  threadId: z.string(),
  connectionId: z.string(),
  deviceLabel: z.string(),
  acquiredAt: z.number(),
  heartbeatAt: z.number(),
  staleAt: z.number(),
  turnId: z.string().nullable(),
  mine: z.boolean(),
});

export type LeaseState = z.infer<typeof leaseStateSchema>;

export const browserClientMessageSchema = z.discriminatedUnion("type", [
  z.object({
    type: z.literal("rpc"),
    id: z.string().min(1),
    hostId: z.string().min(1),
    method: z.string().min(1),
    params: z.unknown().optional(),
  }),
  z.object({
    type: z.literal("subscribe"),
    hostId: z.string().min(1),
    threadId: z.string().optional(),
  }),
  z.object({
    type: z.literal("lease.acquire"),
    id: z.string().min(1),
    hostId: z.string().min(1),
    threadId: z.string().min(1),
  }),
  z.object({
    type: z.literal("lease.release"),
    id: z.string().min(1),
    hostId: z.string().min(1),
    threadId: z.string().min(1),
  }),
  z.object({
    type: z.literal("server.response"),
    id: z.string().min(1),
    hostId: z.string().min(1),
    result: z.unknown().optional(),
    error: rpcErrorSchema.optional(),
  }),
  z.object({
    type: z.literal("ping"),
    nonce: z.string(),
  }),
]);

export type BrowserClientMessage = z.infer<typeof browserClientMessageSchema>;

export const browserServerMessageSchema = z.discriminatedUnion("type", [
  z.object({
    type: z.literal("ready"),
    connectionId: z.string(),
    hosts: z.array(hostSummarySchema),
  }),
  z.object({
    type: z.literal("hosts"),
    hosts: z.array(hostSummarySchema),
  }),
  z.object({
    type: z.literal("host.status"),
    host: hostSummarySchema,
  }),
  z.object({
    type: z.literal("rpc.response"),
    id: z.string(),
    result: z.unknown().optional(),
    error: rpcErrorSchema.optional(),
  }),
  z.object({
    type: z.literal("notification"),
    hostId: z.string(),
    method: z.string(),
    params: z.unknown(),
    seq: z.number(),
  }),
  z.object({
    type: z.literal("lease.state"),
    lease: leaseStateSchema,
  }),
  z.object({
    type: z.literal("lease.released"),
    hostId: z.string(),
    threadId: z.string(),
  }),
  z.object({
    type: z.literal("server.request"),
    id: z.string(),
    hostId: z.string(),
    method: z.string(),
    params: z.unknown(),
  }),
  z.object({
    type: z.literal("server.request.resolved"),
    id: z.string(),
    hostId: z.string(),
  }),
  z.object({
    type: z.literal("pong"),
    nonce: z.string(),
  }),
  z.object({
    type: z.literal("error"),
    code: z.string(),
    message: z.string(),
  }),
]);

export type BrowserServerMessage = z.infer<typeof browserServerMessageSchema>;

export const agentClientMessageSchema = z.discriminatedUnion("type", [
  z.object({
    type: z.literal("enroll.begin"),
    hostId: z.string().min(1),
    name: z.string().min(1).max(120),
    codeHash: z.string().regex(/^[a-f0-9]{64}$/),
    publicKey: z.string().min(1),
    agentVersion: z.string().min(1),
    platform: z.string().min(1),
    capabilities: z.array(z.string()),
  }),
  z.object({
    type: z.literal("host.hello"),
    hostId: z.string().min(1),
    publicKey: z.string().min(1),
    agentVersion: z.string().min(1),
    platform: z.string().min(1),
    capabilities: z.array(z.string()),
  }),
  z.object({
    type: z.literal("auth.signature"),
    signature: z.string().min(1),
  }),
  z.object({
    type: z.literal("rpc.response"),
    id: z.string(),
    result: z.unknown().optional(),
    error: rpcErrorSchema.optional(),
  }),
  z.object({
    type: z.literal("notification"),
    method: z.string().min(1),
    params: z.unknown(),
  }),
  z.object({
    type: z.literal("server.request"),
    id: z.string(),
    method: z.string(),
    params: z.unknown(),
  }),
  z.object({
    type: z.literal("server.response"),
    id: z.string(),
    result: z.unknown().optional(),
    error: rpcErrorSchema.optional(),
  }),
  z.object({
    type: z.literal("pong"),
    nonce: z.string(),
  }),
]);

export type AgentClientMessage = z.infer<typeof agentClientMessageSchema>;

export const agentServerMessageSchema = z.discriminatedUnion("type", [
  z.object({
    type: z.literal("enroll.pending"),
    expiresAt: z.number(),
  }),
  z.object({
    type: z.literal("enroll.approved"),
    hostId: z.string(),
  }),
  z.object({
    type: z.literal("challenge"),
    nonce: z.string(),
    purpose: z.enum(["enrollment", "session"]),
  }),
  z.object({
    type: z.literal("auth.ok"),
    hostId: z.string(),
  }),
  z.object({
    type: z.literal("rpc.request"),
    id: z.string(),
    method: z.string(),
    params: z.unknown().optional(),
  }),
  z.object({
    type: z.literal("rpc.cancel"),
    id: z.string(),
  }),
  z.object({
    type: z.literal("server.response"),
    id: z.string(),
    result: z.unknown().optional(),
    error: rpcErrorSchema.optional(),
  }),
  z.object({
    type: z.literal("server.request.resolved"),
    id: z.string(),
  }),
  z.object({
    type: z.literal("ping"),
    nonce: z.string(),
  }),
  z.object({
    type: z.literal("error"),
    code: z.string(),
    message: z.string(),
  }),
]);

export type AgentServerMessage = z.infer<typeof agentServerMessageSchema>;

export interface AppServerRpcRequest {
  id: RpcId;
  method: string;
  params?: unknown;
}

export interface AppServerRpcResponse {
  id: RpcId;
  result?: unknown;
  error?: RpcError;
}

export interface AppServerRpcNotification {
  method: string;
  params?: unknown;
}

export function parseBrowserClientMessage(value: unknown): BrowserClientMessage {
  return browserClientMessageSchema.parse(value);
}

export function parseAgentClientMessage(value: unknown): AgentClientMessage {
  return agentClientMessageSchema.parse(value);
}


