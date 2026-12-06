import type { ThreadReadResponse } from "./types";

function isActiveWriterError(error: unknown): boolean {
  return (
    error instanceof Error &&
    error.message.toLowerCase().includes("already has an active writer")
  );
}

export function isThreadNotFoundError(error: unknown): boolean {
  return (
    error instanceof Error &&
    error.message.toLowerCase().includes("thread not found")
  );
}

/**
 * Loads a Thread via `thread/resume` to hydrate settings (approvalPolicy, sandbox),
 * falling back to read-only `thread/read` when another client holds the active writer lock.
 */
export async function loadThread(
  request: (
    hostId: string,
    method: string,
    params?: unknown
  ) => Promise<unknown>,
  hostId: string,
  threadId: string
): Promise<ThreadReadResponse> {
  try {
    return (await request(hostId, "thread/resume", {
      threadId,
    })) as ThreadReadResponse;
  } catch (error) {
    if (!isActiveWriterError(error)) throw error;
    const response = (await request(hostId, "thread/read", {
      threadId,
      includeTurns: true,
    })) as ThreadReadResponse;
    return { ...response, externalWriter: true };
  }
}
