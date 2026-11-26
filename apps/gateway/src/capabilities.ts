const clientMethods = [
  "account/read",
  "account/rateLimits/read",
  "account/usage/read",
  "collaborationMode/list",
  "model/list",
  "project/list",
  "project/read",
  "thread/archive",
  "thread/attachment/add",
  "thread/attachment/list",
  "thread/attachment/remove",
  "thread/items/list",
  "thread/list",
  "thread/name/set",
  "thread/read",
  "thread/readState/update",
  "thread/resume",
  "thread/search",
  "thread/settings/update",
  "thread/start",
  "thread/turns/list",
  "thread/unarchive",
  "turn/interrupt",
  "turn/settings/update",
  "turn/start",
  "turn/steer",
] as const;

export const ALLOWED_CLIENT_METHODS: ReadonlySet<string> = new Set(clientMethods);
export const LEASE_CLIENT_METHODS: ReadonlySet<string> = new Set([
  "turn/start",
  "turn/steer",
  "turn/interrupt",
]);

const serverMethods = [
  "applyPatchApproval",
  "execCommandApproval",
  "item/commandExecution/requestApproval",
  "item/fileChange/requestApproval",
  "item/permissions/requestApproval",
  "item/tool/requestUserInput",
  "mcpServer/elicitation/request",
] as const;

export const ALLOWED_SERVER_METHODS: ReadonlySet<string> = new Set(serverMethods);

export function readThreadId(params: unknown): string | null {
  if (!params || typeof params !== "object") return null;
  const record = params as Record<string, unknown>;
  return typeof record.threadId === "string" ? record.threadId : null;
}

export function readTurnId(result: unknown): string | null {
  if (!result || typeof result !== "object") return null;
  const record = result as Record<string, unknown>;
  const turn = record.turn;
  if (!turn || typeof turn !== "object") return null;
  const id = (turn as Record<string, unknown>).id;
  return typeof id === "string" ? id : null;
}

export function readNotificationThreadAndTurn(params: unknown): {
  threadId: string | null;
  turnId: string | null;
} {
  if (!params || typeof params !== "object") {
    return { threadId: null, turnId: null };
  }
  const record = params as Record<string, unknown>;
  const threadId = typeof record.threadId === "string" ? record.threadId : null;
  let turnId: string | null = null;
  if (typeof record.turnId === "string") {
    turnId = record.turnId;
  } else if (record.turn && typeof record.turn === "object") {
    const id = (record.turn as Record<string, unknown>).id;
    if (typeof id === "string") turnId = id;
  }
  return { threadId, turnId };
}
