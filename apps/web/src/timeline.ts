import type { NotificationEvent } from "./realtime";
import type { ThreadItem, ThreadRecord, Turn } from "./types";

export type TimelineEntryKind = "user" | "assistant" | "reasoning" | "plan" | "command" | "file" | "tool" | "notice";

export interface TimelineEntry {
  id: string;
  turnId: string;
  kind: TimelineEntryKind;
  title?: string | undefined;
  text: string;
  output?: string | undefined;
  status?: string | undefined;
  details?: string | undefined;
}

export interface TimelineModel {
  entries: TimelineEntry[];
  runningTurnId: string | null;
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" ? (value as Record<string, unknown>) : null;
}

function userText(item: ThreadItem): string {
  const parts = Array.isArray(item.content) ? item.content : [];
  return parts
    .map((part) => {
      if (part.type === "text") return part.text ?? "";
      if (part.type === "image" || part.type === "localImage") return "[image]";
      if (part.type === "audio" || part.type === "localAudio") return "[audio]";
      if (part.type === "mention" || part.type === "skill") return `@${part.text ?? part.path ?? part.type}`;
      return `[${part.type}]`;
    })
    .filter(Boolean)
    .join("\n");
}

function fileDetails(item: ThreadItem): string {
  const changes = Array.isArray(item.changes) ? item.changes : [];
  return changes
    .map((change) => {
      const record = asRecord(change);
      if (!record) return "";
      const path = record.path ?? record.filePath ?? record.file ?? "file";
      return String(path);
    })
    .filter(Boolean)
    .join("\n");
}

function entryFromItem(item: ThreadItem, turnId: string): TimelineEntry | null {
  switch (item.type) {
    case "userMessage":
      return { id: item.id, turnId, kind: "user", text: userText(item) };
    case "agentMessage":
      return { id: item.id, turnId, kind: "assistant", text: item.text ?? "" };
    case "reasoning":
      return {
        id: item.id,
        turnId,
        kind: "reasoning",
        title: "Reasoning",
        text: (item.summary ?? []).join("\n\n"),
      };
    case "plan":
      return { id: item.id, turnId, kind: "plan", title: "Plan", text: item.text ?? "" };
    case "commandExecution":
      return {
        id: item.id,
        turnId,
        kind: "command",
        title: item.status ? `Command · ${item.status}` : "Command",
        text: item.command ?? "Command",
        output: item.aggregatedOutput ?? "",
        status: typeof item.status === "string" ? item.status : undefined,
      };
    case "fileChange":
      return {
        id: item.id,
        turnId,
        kind: "file",
        title: item.status ? `Changes · ${item.status}` : "Changes",
        text: fileDetails(item) || "File changes",
        details: JSON.stringify(item.changes ?? [], null, 2),
        status: typeof item.status === "string" ? item.status : undefined,
      };
    case "mcpToolCall":
    case "dynamicToolCall":
    case "collabAgentToolCall":
      return {
        id: item.id,
        turnId,
        kind: "tool",
        title: String(item.type),
        text: String((item.tool as string | undefined) ?? (item.name as string | undefined) ?? "Tool call"),
        status: typeof item.status === "string" ? item.status : undefined,
      };
    case "imageView":
      return { id: item.id, turnId, kind: "file", title: "Artifact", text: String(item.path ?? "Image") };
    default:
      return null;
  }
}

export function buildTimeline(thread: ThreadRecord | undefined, events: NotificationEvent[]): TimelineModel {
  const entries = new Map<string, TimelineEntry>();
  const order: string[] = [];
  let runningTurnId: string | null = null;

  const upsert = (entry: TimelineEntry) => {
    if (!entries.has(entry.id)) order.push(entry.id);
    const previous = entries.get(entry.id);
    entries.set(entry.id, { ...previous, ...entry });
  };

  const addTurn = (turn: Turn) => {
    for (const item of turn.items ?? []) {
      const entry = entryFromItem(item, turn.id);
      if (entry) upsert(entry);
    }
    if (turn.status === "inProgress") runningTurnId = turn.id;
  };

  for (const turn of thread?.turns ?? []) addTurn(turn);

  for (const event of events) {
    const params = event.params;
    const threadId = typeof params.threadId === "string" ? params.threadId : null;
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
      continue;
    }
    if (event.method === "turn/completed" && turnRecord) {
      const turn = turnRecord as unknown as Turn;
      addTurn(turn);
      if (runningTurnId === turn.id) runningTurnId = null;
      continue;
    }
    if (event.method === "item/started" || event.method === "item/completed") {
      const item = asRecord(params.item) as ThreadItem | null;
      if (item && turnId) {
        const entry = entryFromItem(item, turnId);
        if (entry) upsert(entry);
      }
      continue;
    }
    if (event.method === "item/agentMessage/delta" && turnId) {
      const itemId = typeof params.itemId === "string" ? params.itemId : `${turnId}:assistant`;
      const delta = typeof params.delta === "string" ? params.delta : "";
      const current = entries.get(itemId)?.text ?? "";
      upsert({ id: itemId, turnId, kind: "assistant", text: current + delta });
      continue;
    }
    if ((event.method === "item/reasoning/summaryTextDelta" || event.method === "item/reasoning/textDelta") && turnId) {
      const itemId = typeof params.itemId === "string" ? params.itemId : `${turnId}:reasoning`;
      const delta = typeof params.delta === "string" ? params.delta : "";
      const current = entries.get(itemId)?.text ?? "";
      upsert({ id: itemId, turnId, kind: "reasoning", title: "Reasoning", text: current + delta });
      continue;
    }
    if (event.method === "item/plan/delta" && turnId) {
      const itemId = typeof params.itemId === "string" ? params.itemId : `${turnId}:plan`;
      const delta = typeof params.delta === "string" ? params.delta : "";
      const current = entries.get(itemId)?.text ?? "";
      upsert({ id: itemId, turnId, kind: "plan", title: "Plan", text: current + delta });
      continue;
    }
    if ((event.method === "item/commandExecution/outputDelta" || event.method === "item/fileChange/outputDelta") && turnId) {
      const itemId = typeof params.itemId === "string" ? params.itemId : `${turnId}:output`;
      const delta = typeof params.delta === "string" ? params.delta : "";
      const current = entries.get(itemId);
      upsert({
        id: itemId,
        turnId,
        kind: event.method.includes("fileChange") ? "file" : "command",
        title: current?.title ?? "Output",
        text: current?.text ?? "",
        output: (current?.output ?? "") + delta,
      });
      continue;
    }
    if (event.method === "warning" || event.method === "error") {
      const message = typeof params.message === "string" ? params.message : JSON.stringify(params);
      upsert({ id: `notice:${event.hostId}:${event.seq}`, turnId: turnId ?? "", kind: "notice", title: "Notice", text: message });
    }
  }

  return {
    entries: order.map((id) => entries.get(id)).filter((entry): entry is TimelineEntry => Boolean(entry)),
    runningTurnId,
  };
}

