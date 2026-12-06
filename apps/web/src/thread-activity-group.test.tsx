// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { groupThreadTimeline } from "./activity-groups";
import { ThreadActivityGroupView } from "./thread-activity-group";
import type { TimelineEntry } from "./timeline";

afterEach(() => cleanup());

const entries: TimelineEntry[] = [
  {
    id: "file",
    turnId: "turn",
    kind: "file",
    title: "变更 · completed",
    text: "src/example.ts",
    fileAction: "change",
    details: '{"path":"src/example.ts"}',
    status: "completed",
  },
  {
    id: "command",
    turnId: "turn",
    kind: "command",
    title: "命令 · completed",
    text: "Select-String -Path src/example.ts -Pattern example",
    output: "src/example.ts:1:example",
    status: "completed",
    exitCode: 0,
  },
];

describe("ThreadActivityGroupView", () => {
  it("starts collapsed and reveals command output only after two deliberate clicks", () => {
    const item = groupThreadTimeline(entries)[0];
    if (!item || item.kind !== "activity")
      throw new Error("activity group missing");
    const { container } = render(
      <ThreadActivityGroupView group={item.group} />
    );

    const group = container.querySelector(
      "details.activity-group"
    ) as HTMLDetailsElement;
    expect(group.open).toBe(false);
    expect(screen.getByText("已读取文件运行了命令")).toBeTruthy();

    fireEvent.click(screen.getByText("已读取文件运行了命令"));
    expect(group.open).toBe(true);

    const commandRow = container.querySelector(
      "details.activity-row-command"
    ) as HTMLDetailsElement;
    expect(commandRow.open).toBe(false);

    fireEvent.click(commandRow.querySelector("summary")!);
    expect(commandRow.open).toBe(true);
    expect(screen.getByText("Shell")).toBeTruthy();
    expect(screen.getByText("退出码 0")).toBeTruthy();
  });

  it("auto-expands while running and collapses once completed", () => {
    const runningEntries: TimelineEntry[] = [
      {
        id: "c1",
        turnId: "turn-run",
        kind: "assistant",
        phase: "commentary",
        text: "先检查文件",
        streaming: true,
      },
      {
        id: "r1",
        turnId: "turn-run",
        kind: "command",
        text: "pnpm test",
        status: "inProgress",
        streaming: true,
      },
    ];
    const runningItem = groupThreadTimeline(runningEntries, "turn-run")[0];
    if (!runningItem || runningItem.kind !== "activity")
      throw new Error("activity group missing");

    const { container, rerender } = render(
      <ThreadActivityGroupView group={runningItem.group} />
    );
    const group = container.querySelector(
      "details.activity-group"
    ) as HTMLDetailsElement;
    expect(group.open).toBe(true);
    expect(screen.getByText("先检查文件")).toBeTruthy();

    const completedEntries: TimelineEntry[] = [
      {
        id: "c1",
        turnId: "turn-run",
        kind: "assistant",
        phase: "commentary",
        text: "先检查文件",
        streaming: false,
      },
      {
        id: "r1",
        turnId: "turn-run",
        kind: "command",
        text: "pnpm test",
        status: "completed",
        streaming: false,
        exitCode: 0,
      },
    ];
    const completedItem = groupThreadTimeline(completedEntries, null)[0];
    if (!completedItem || completedItem.kind !== "activity")
      throw new Error("activity group missing");

    rerender(<ThreadActivityGroupView group={completedItem.group} />);
    expect(group.open).toBe(false);
  });
});
