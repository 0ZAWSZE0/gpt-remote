import { describe, expect, it } from "vitest";
import { buildTimeline } from "./timeline";
import type { NotificationEvent } from "./realtime";
import type { ThreadRecord } from "./types";

function event(seq: number, method: string, params: Record<string, unknown>): NotificationEvent {
  return {
    hostId: "host-1",
    method,
    params: { threadId: "thread-1", ...params },
    seq,
    receivedAt: seq,
  };
}

const thread: ThreadRecord = {
  id: "thread-1",
  name: "Timeline test",
  preview: "Hello",
  projectId: "project-1",
  cwd: "D:\\code\\project",
  model: "test-model",
  reasoningEffort: "high",
  status: "idle",
  createdAt: 1,
  updatedAt: 2,
  recencyAt: 2,
  turns: [
    {
      id: "turn-1",
      status: "completed",
      error: null,
      items: [
        { id: "user-1", type: "userMessage", content: [{ type: "text", text: "Run the checks" }] },
        {
          id: "command-1",
          type: "commandExecution",
          command: "pnpm test",
          status: "inProgress",
          aggregatedOutput: "",
        },
      ],
    },
  ],
};

describe("buildTimeline", () => {
  it("merges snapshots with streamed assistant and command output", () => {
    const running = buildTimeline(thread, [
      event(1, "turn/started", { turn: { id: "turn-2" } }),
      event(2, "item/agentMessage/delta", { turnId: "turn-2", itemId: "agent-2", delta: "Hello" }),
      event(3, "item/agentMessage/delta", { turnId: "turn-2", itemId: "agent-2", delta: " world" }),
      event(4, "item/commandExecution/outputDelta", {
        turnId: "turn-2",
        itemId: "command-2",
        delta: "PASS 8 tests",
      }),
    ]);

    expect(running.runningTurnId).toBe("turn-2");
    expect(running.entries.find((entry) => entry.id === "agent-2")).toMatchObject({
      kind: "assistant",
      text: "Hello world",
    });
    expect(running.entries.find((entry) => entry.id === "command-2")).toMatchObject({
      kind: "command",
      output: "PASS 8 tests",
    });

    const completed = buildTimeline(thread, [
      event(1, "turn/started", { turn: { id: "turn-2" } }),
      event(2, "turn/completed", {
        turn: {
          id: "turn-2",
          status: "completed",
          error: null,
          items: [{ id: "agent-2", type: "agentMessage", text: "Final answer" }],
        },
      }),
    ]);
    expect(completed.runningTurnId).toBeNull();
    expect(completed.entries.find((entry) => entry.id === "agent-2")?.text).toBe("Final answer");
  });

  it("ignores events for another Thread and exposes warnings as notices", () => {
    const timeline = buildTimeline(thread, [
      {
        hostId: "host-1",
        method: "item/agentMessage/delta",
        params: { threadId: "thread-other", turnId: "turn-x", itemId: "ignored", delta: "wrong" },
        seq: 1,
        receivedAt: 1,
      },
      event(2, "warning", { turnId: "turn-1", message: "Context window is nearly full" }),
    ]);
    expect(timeline.entries.some((entry) => entry.id === "ignored")).toBe(false);
    expect(timeline.entries.at(-1)).toMatchObject({
      kind: "notice",
      text: "Context window is nearly full",
    });
  });
});