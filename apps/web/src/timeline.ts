import type { NotificationEvent } from "./realtime";
import type { ThreadItem, ThreadRecord, Turn } from "./types";

export type TimelineEntryKind =
  | "user"
  | "assistant"
  | "reasoning"
  | "plan"
  | "command"
  | "file"
  | "tool"
  | "notice";

export interface FileChangeItem {
  path: string;
  kind?: string | undefined;
  diff?: string | undefined;
  additions: number;
  deletions: number;
}

export interface TimelineEntry {
  id: string;
  turnId: string;
  kind: TimelineEntryKind;
  title?: string | undefined;
  text: string;
  output?: string | undefined;
  status?: string | undefined;
  details?: string | undefined;
  phase?: string | undefined;
  streaming?: boolean | undefined;
  fileAction?: "change" | "image" | undefined;
  fileChanges?: FileChangeItem[] | undefined;
  exitCode?: number | null | undefined;
}

export interface TimelineModel {
  entries: TimelineEntry[];
  runningTurnId: string | null;
  runningTurnStartedAt: number | null;
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object"
    ? (value as Record<string, unknown>)
    : null;
}

function userText(item: ThreadItem): string {
  const parts = Array.isArray(item.content) ? item.content : [];
  return parts
    .map((part) => {
      if (part.type === "text") return part.text ?? "";
      if (part.type === "localImage" && part.path)
        return `![image](<${part.path}>)`;
      if (part.type === "image" && part.url) return `![image](<${part.url}>)`;
      if (part.type === "image" || part.type === "localImage") return "[image]";
      if (part.type === "audio" || part.type === "localAudio") return "[audio]";
      if (part.type === "mention" || part.type === "skill")
        return `@${part.text ?? part.path ?? part.type}`;
      return `[${part.type}]`;
    })
    .filter(Boolean)
    .join("\n");
}

function countDiffLines(diff: string): {
  additions: number;
  deletions: number;
} {
  let additions = 0;
  let deletions = 0;
  for (const line of diff.split(/\r?\n/)) {
    if (line.startsWith("+") && !line.startsWith("+++")) additions += 1;
    else if (line.startsWith("-") && !line.startsWith("---")) deletions += 1;
  }
  return { additions, deletions };
}

function parseFileChanges(item: ThreadItem): FileChangeItem[] {
  const changes = Array.isArray(item.changes) ? item.changes : [];
  const parsed: FileChangeItem[] = [];
  for (const change of changes) {
    const record = asRecord(change);
    if (!record) continue;
    const path = String(
      record.path ?? record.filePath ?? record.file ?? "file"
    );
    const kind =
      typeof record.kind === "string"
        ? record.kind
        : typeof record.type === "string"
          ? record.type
          : undefined;
    const diff =
      typeof record.diff === "string"
        ? record.diff
        : typeof record.patch === "string"
          ? record.patch
          : typeof record.unifiedDiff === "string"
            ? record.unifiedDiff
            : undefined;
    const counts = diff ? countDiffLines(diff) : { additions: 0, deletions: 0 };
    parsed.push({
      path,
      kind,
      diff,
      additions: counts.additions,
      deletions: counts.deletions,
    });
  }
  return parsed;
}

function fileDetails(changes: FileChangeItem[]): string {
  return changes
    .map((c) => c.path)
    .filter(Boolean)
    .join("\n");
}

function formatJsonBlock(value: unknown): string {
  if (value === undefined || value === null) return "";
  if (typeof value === "string") return value;
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}

function toolDetails(item: ThreadItem): {
  details: string | undefined;
  output: string | undefined;
} {
  const args = item.arguments ?? item.input ?? item.args;
  const result = item.result ?? item.output ?? item.error;
  const argsText = formatJsonBlock(args);
  const resultText = formatJsonBlock(result);
  return {
    details: argsText || undefined,
    output: resultText || undefined,
  };
}

function entryFromItem(
  item: ThreadItem,
  turnId: string,
  streaming = false
): TimelineEntry | null {
  const status = typeof item.status === "string" ? item.status : undefined;
  const isInProgress =
    streaming || status === "inProgress" || status === "pending";
  switch (item.type) {
    case "userMessage":
      return { id: item.id, turnId, kind: "user", text: userText(item) };
    case "agentMessage":
      return {
        id: item.id,
        turnId,
        kind: "assistant",
        text: item.text ?? "",
        phase: typeof item.phase === "string" ? item.phase : undefined,
        status,
        streaming: isInProgress,
      };
    case "reasoning":
      return {
        id: item.id,
        turnId,
        kind: "reasoning",
        title: "思考过程",
        text: (item.summary ?? []).join("\n\n"),
        status,
        streaming: isInProgress,
      };
    case "plan":
      return {
        id: item.id,
        turnId,
        kind: "plan",
        title: "计划",
        text: item.text ?? "",
        status,
        streaming: isInProgress,
      };
    case "commandExecution":
      return {
        id: item.id,
        turnId,
        kind: "command",
        title: status ? `命令 · ${status}` : "命令",
        text: item.command ?? "命令",
        output: item.aggregatedOutput ?? "",
        exitCode: typeof item.exitCode === "number" ? item.exitCode : null,
        status,
        streaming: isInProgress,
      };
    case "fileChange": {
      const fileChanges = parseFileChanges(item);
      const diffBody = fileChanges
        .map((c) => (c.diff ? `# ${c.path}\n${c.diff}` : c.path))
        .join("\n\n");
      return {
        id: item.id,
        turnId,
        kind: "file",
        title: status ? `变更 · ${status}` : "变更",
        text: fileDetails(fileChanges) || "文件变更",
        fileAction: "change",
        fileChanges,
        details: diffBody || JSON.stringify(item.changes ?? [], null, 2),
        status,
        streaming: isInProgress,
      };
    }
    case "mcpToolCall":
    case "dynamicToolCall":
    case "collabAgentToolCall": {
      const { details, output } = toolDetails(item);
      return {
        id: item.id,
        turnId,
        kind: "tool",
        title: String(item.type),
        text: String(
          (item.tool as string | undefined) ??
            (item.name as string | undefined) ??
            "工具调用"
        ),
        details,
        output,
        status,
        streaming: isInProgress,
      };
    }
    case "imageView":
      return {
        id: item.id,
        turnId,
        kind: "file",
        title: "附件",
        text: String(item.path ?? "图片"),
        fileAction: "image",
      };
    default:
      return null;
  }
}

/** Normalizes a Unix timestamp (seconds or milliseconds) into epoch milliseconds. */
function normalizeTimestampMs(value: unknown): number | null {
  if (typeof value !== "number" || !Number.isFinite(value) || value <= 0)
    return null;
  return value < 1_000_000_000_000 ? value * 1000 : value;
}

export function buildTimeline(
  thread: ThreadRecord | undefined,
  events: NotificationEvent[]
): TimelineModel {
  const entries = new Map<string, TimelineEntry>();
  const order: string[] = [];
  let runningTurnId: string | null = null;
  let runningTurnStartedAt: number | null = null;

  const upsert = (entry: TimelineEntry) => {
    if (!entries.has(entry.id)) order.push(entry.id);
    const previous = entries.get(entry.id);
    entries.set(entry.id, { ...previous, ...entry });
  };

  const addTurn = (turn: Turn) => {
    const turnDone = ["completed", "failed", "interrupted"].includes(
      turn.status
    );
    for (const item of turn.items ?? []) {
      const entry = entryFromItem(item, turn.id, false);
      if (entry) {
        if (turnDone) entry.streaming = false;
        upsert(entry);
      }
    }
    if (turn.status === "inProgress") {
      runningTurnId = turn.id;
      const startedAt = normalizeTimestampMs(turn.startedAt);
      if (startedAt !== null) runningTurnStartedAt = startedAt;
    }
  };

  for (const turn of thread?.turns ?? []) addTurn(turn);

  for (const event of events) {
    const params = event.params;
    const threadId =
      typeof params.threadId === "string" ? params.threadId : null;
    if (threadId && thread?.id && threadId !== thread.id) continue;
    const turnRecord = asRecord(params.turn);
    const turnId =
      typeof params.turnId === "string"
        ? params.turnId
        : typeof turnRecord?.id === "string"
          ? turnRecord.id
          : null;

    if (event.method === "turn/started" && turnRecord) {
      runningTurnId = String(turnRecord.id ?? turnId ?? "");
      runningTurnStartedAt =
        normalizeTimestampMs(turnRecord.startedAt) ?? event.receivedAt;
      continue;
    }
    if (event.method === "turn/completed" && turnRecord) {
      const turn = turnRecord as unknown as Turn;
      addTurn(turn);
      if (runningTurnId === turn.id) {
        runningTurnId = null;
        runningTurnStartedAt = null;
      }
      continue;
    }
    if (event.method === "item/started" || event.method === "item/completed") {
      const item = asRecord(params.item) as ThreadItem | null;
      if (item && turnId) {
        const entry = entryFromItem(
          item,
          turnId,
          event.method === "item/started"
        );
        if (entry) {
          if (event.method === "item/completed") entry.streaming = false;
          upsert(entry);
        }
      }
      continue;
    }
    if (event.method === "item/agentMessage/delta" && turnId) {
      const itemId =
        typeof params.itemId === "string"
          ? params.itemId
          : `${turnId}:assistant`;
      const delta = typeof params.delta === "string" ? params.delta : "";
      const previous = entries.get(itemId);
      upsert({
        id: itemId,
        turnId,
        kind: "assistant",
        text: (previous?.text ?? "") + delta,
        phase:
          typeof params.phase === "string" ? params.phase : previous?.phase,
        status: "inProgress",
        streaming: true,
      });
      continue;
    }
    if (
      (event.method === "item/reasoning/summaryTextDelta" ||
        event.method === "item/reasoning/textDelta") &&
      turnId
    ) {
      const itemId =
        typeof params.itemId === "string"
          ? params.itemId
          : `${turnId}:reasoning`;
      const delta = typeof params.delta === "string" ? params.delta : "";
      const current = entries.get(itemId)?.text ?? "";
      upsert({
        id: itemId,
        turnId,
        kind: "reasoning",
        title: "思考过程",
        text: current + delta,
        status: "inProgress",
        streaming: true,
      });
      continue;
    }
    if (event.method === "item/plan/delta" && turnId) {
      const itemId =
        typeof params.itemId === "string" ? params.itemId : `${turnId}:plan`;
      const delta = typeof params.delta === "string" ? params.delta : "";
      const current = entries.get(itemId)?.text ?? "";
      upsert({
        id: itemId,
        turnId,
        kind: "plan",
        title: "计划",
        text: current + delta,
        status: "inProgress",
        streaming: true,
      });
      continue;
    }
    if (
      (event.method === "item/commandExecution/outputDelta" ||
        event.method === "item/fileChange/outputDelta") &&
      turnId
    ) {
      const itemId =
        typeof params.itemId === "string" ? params.itemId : `${turnId}:output`;
      const delta = typeof params.delta === "string" ? params.delta : "";
      const current = entries.get(itemId);
      upsert({
        id: itemId,
        turnId,
        kind: event.method.includes("fileChange") ? "file" : "command",
        title: current?.title ?? "输出",
        text: current?.text ?? "",
        output: (current?.output ?? "") + delta,
        status: current?.status ?? "inProgress",
        streaming: true,
      });
      continue;
    }
    if (event.method === "warning" || event.method === "error") {
      const message =
        typeof params.message === "string"
          ? params.message
          : JSON.stringify(params);
      upsert({
        id: `notice:${event.hostId}:${event.seq}`,
        turnId: turnId ?? "",
        kind: "notice",
        title: "提示",
        text: message,
      });
    }
  }

  return {
    entries: order
      .map((id) => entries.get(id))
      .filter((entry): entry is TimelineEntry => Boolean(entry)),
    runningTurnId,
    runningTurnStartedAt,
  };
}
