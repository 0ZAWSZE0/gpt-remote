import { describe, expect, it, vi } from "vitest";
import { loadThread } from "./thread-loader";

describe("loadThread", () => {
  it("falls back to thread/read when thread/resume reports an active writer", async () => {
    const request = vi.fn(async (_hostId: string, method: string) => {
      if (method === "thread/resume") {
        throw new Error(
          "-32600: thread 01a22750-c780-7093-a253-325479235120 already has an active writer"
        );
      }
      if (method === "thread/read") {
        return {
          thread: { id: "01a22750-c780-7093-a253-325479235120", turns: [] },
        };
      }
      throw new Error(`Unexpected method: ${method}`);
    });

    const result = await loadThread(
      request,
      "host-1",
      "01a22750-c780-7093-a253-325479235120"
    );
    expect(result.thread.id).toBe("01a22750-c780-7093-a253-325479235120");
    expect(request).toHaveBeenNthCalledWith(1, "host-1", "thread/resume", {
      threadId: "01a22750-c780-7093-a253-325479235120",
    });
    expect(request).toHaveBeenNthCalledWith(2, "host-1", "thread/read", {
      threadId: "01a22750-c780-7093-a253-325479235120",
      includeTurns: true,
    });
  });

  it("rethrows unrelated thread/resume errors", async () => {
    const request = vi.fn(async () => {
      throw new Error("-32004: Unknown thread");
    });

    await expect(loadThread(request, "host-1", "missing")).rejects.toThrow(
      "Unknown thread"
    );
  });
});
