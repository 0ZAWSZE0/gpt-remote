import { describe, expect, it } from "vitest";
import { groupThreadTimeline, summarizeActivityGroup } from "./activity-groups";
import type { TimelineEntry } from "./timeline";

function entry(
  kind: TimelineEntry["kind"],
  id: string,
  overrides: Partial<TimelineEntry> = {}
): TimelineEntry {
  return {
    id,
    turnId: "turn-1",
    kind,
    text: id,
    ...overrides,
  };
}

describe("thread activity groups", () => {
  it("folds intermediate assistant commentary into the turn activity group while keeping the final answer", () => {
    const items = groupThreadTimeline([
      entry("user", "user"),
      entry("reasoning", "reasoning"),
      entry("assistant", "commentary-1"),
      entry("command", "command-1"),
      entry("file", "file", { fileAction: "change" }),
      entry("tool", "tool"),
      entry("assistant", "final-answer"),
    ]);

    expect(
      items.map((item) =>
        item.kind === "activity"
          ? item.group.entries.map((e) => e.id)
          : item.entry.id
      )
    ).toEqual([
      "user",
      ["reasoning", "commentary-1", "command-1", "file", "tool"],
      "final-answer",
    ]);
  });

  it("keeps a turn's sole assistant message visible even when followed by trailing activity", () => {
    const items = groupThreadTimeline([
      entry("user", "user"),
      entry("assistant", "only-answer"),
      entry("command", "command-1"),
    ]);

    expect(
      items.map((item) =>
        item.kind === "activity"
          ? item.group.entries.map((e) => e.id)
          : item.entry.id
      )
    ).toEqual(["user", "only-answer", ["command-1"]]);
  });

  it("respects explicit phase=final_answer even when followed by other entries", () => {
    const items = groupThreadTimeline([
      entry("user", "user"),
      entry("assistant", "commentary-explicit", { phase: "commentary" }),
      entry("command", "command-1"),
      entry("assistant", "final-explicit", { phase: "final_answer" }),
      entry("command", "command-2"),
    ]);

    expect(
      items.map((item) =>
        item.kind === "activity"
          ? item.group.entries.map((e) => e.id)
          : item.entry.id
      )
    ).toEqual([
      "user",
      ["commentary-explicit", "command-1"],
      "final-explicit",
      ["command-2"],
    ]);
  });

  it("uses compact Codex-style summaries", () => {
    expect(
      summarizeActivityGroup([
        entry("file", "file", { fileAction: "change" }),
        entry("command", "command"),
      ])
    ).toBe("已读取文件运行了命令");
    expect(summarizeActivityGroup([entry("command", "command")])).toBe(
      "运行了命令"
    );
    expect(
      summarizeActivityGroup([
        entry("tool", "tool", { text: "browser_navigate" }),
        entry("command", "command"),
      ])
    ).toBe("已使用 浏览器运行了命令");
    expect(
      summarizeActivityGroup([entry("file", "image", { fileAction: "image" })])
    ).toBe("已查看 1 张图像");
    expect(summarizeActivityGroup([entry("reasoning", "reasoning")])).toBe(
      "思考过程"
    );
  });

  it("does not merge activity across turns", () => {
    const items = groupThreadTimeline([
      entry("command", "first", { turnId: "turn-1" }),
      entry("command", "second", { turnId: "turn-2" }),
    ]);

    expect(items).toHaveLength(2);
    expect(items.every((item) => item.kind === "activity")).toBe(true);
  });
});
