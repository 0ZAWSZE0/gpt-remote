import type { TimelineEntry, TimelineEntryKind } from "./timeline";

const ACTIVITY_KINDS: ReadonlySet<TimelineEntryKind> = new Set([
  "reasoning",
  "command",
  "file",
  "tool",
]);

export interface ThreadActivityGroup {
  id: string;
  turnId: string;
  entries: TimelineEntry[];
  summary: string;
  running: boolean;
}

export type ThreadTimelineItem =
  | { kind: "entry"; entry: TimelineEntry }
  | { kind: "activity"; group: ThreadActivityGroup };

function isBaseActivity(entry: TimelineEntry): boolean {
  return ACTIVITY_KINDS.has(entry.kind);
}

function isCommentaryEntry(
  entry: TimelineEntry,
  index: number,
  entries: TimelineEntry[],
  runningTurnId?: string | null
): boolean {
  if (entry.kind !== "assistant") return false;
  if (entry.phase === "commentary") return true;
  if (entry.phase === "final_answer") return false;

  let hasLaterActivity = false;
  let hasLaterAssistant = false;
  for (let i = index + 1; i < entries.length; i += 1) {
    const next = entries[i]!;
    if (next.turnId !== entry.turnId) break;
    if (isBaseActivity(next) || next.kind === "plan") hasLaterActivity = true;
    if (next.kind === "assistant") hasLaterAssistant = true;
  }
  if (hasLaterAssistant && hasLaterActivity) return true;
  if (runningTurnId && entry.turnId === runningTurnId && hasLaterActivity)
    return true;
  return false;
}

function toolSummary(entries: TimelineEntry[]): string | null {
  const toolEntries = entries.filter((entry) => entry.kind === "tool");
  if (toolEntries.length === 0) return null;
  const text = toolEntries
    .map((entry) => `${entry.title ?? ""} ${entry.text}`)
    .join(" ");
  if (/browser|cua|浏览器/i.test(text)) return "已使用 浏览器";
  return "加载了工具";
}

export function summarizeActivityGroup(entries: TimelineEntry[]): string {
  const imageCount = entries.filter(
    (entry) => entry.kind === "file" && entry.fileAction === "image"
  ).length;
  const hasFile = entries.some(
    (entry) => entry.kind === "file" && entry.fileAction !== "image"
  );
  const hasCommand = entries.some((entry) => entry.kind === "command");
  const hasReasoning = entries.some((entry) => entry.kind === "reasoning");
  const tool = toolSummary(entries);

  let summary = "";
  if (tool) {
    summary = tool;
    if (hasFile) summary += "读取文件";
  } else if (hasFile) {
    summary = "已读取文件";
  }
  if (hasCommand) summary += "运行了命令";
  if (!summary && hasReasoning) summary = "思考过程";
  if (!summary) summary = "完成了操作";

  if (imageCount > 0) {
    const imageSummary = `已查看 ${imageCount} 张图像`;
    summary =
      summary === "完成了操作" || summary === "思考过程"
        ? imageSummary
        : `${imageSummary}，${summary}`;
  }
  return summary;
}

function makeGroup(
  entries: TimelineEntry[],
  runningTurnId?: string | null,
  isTailOfTimeline = false
): ThreadActivityGroup {
  const first = entries[0]!;
  const hasActiveEntry = entries.some(
    (entry) =>
      entry.status === "inProgress" ||
      entry.status === "pending" ||
      entry.streaming === true ||
      (entry.kind === "reasoning" && entries.length === 1 && entry.text === "")
  );
  return {
    id: `activity:${first.id}`,
    turnId: first.turnId,
    entries,
    summary: summarizeActivityGroup(entries),
    running:
      hasActiveEntry ||
      (isTailOfTimeline &&
        Boolean(runningTurnId && first.turnId === runningTurnId)),
  };
}

export function groupThreadTimeline(
  entries: TimelineEntry[],
  runningTurnId?: string | null
): ThreadTimelineItem[] {
  const items: ThreadTimelineItem[] = [];
  let activityEntries: TimelineEntry[] = [];

  const flush = (isTailOfTimeline = false) => {
    if (activityEntries.length === 0) return;
    items.push({
      kind: "activity",
      group: makeGroup(activityEntries, runningTurnId, isTailOfTimeline),
    });
    activityEntries = [];
  };

  for (let index = 0; index < entries.length; index += 1) {
    const entry = entries[index]!;
    const treatAsActivity =
      isBaseActivity(entry) ||
      isCommentaryEntry(entry, index, entries, runningTurnId);
    if (!treatAsActivity) {
      flush(false);
      items.push({ kind: "entry", entry });
      continue;
    }
    if (
      activityEntries.length > 0 &&
      activityEntries[0]!.turnId !== entry.turnId
    ) {
      flush(false);
    }
    activityEntries.push(entry);
  }
  flush(true);
  return items;
}
