import { useEffect, useState } from "react";
import {
  ChevronDown,
  FileCode2,
  Image as ImageIcon,
  Sparkles,
  TerminalSquare,
  Wrench,
} from "lucide-react";
import type { ThreadActivityGroup } from "./activity-groups";
import { Spinner } from "@/components/ui/spinner";
import { cn } from "@/lib/utils";
import type { FileChangeItem, TimelineEntry } from "./timeline";

function normalizedStatus(status: string | undefined): string {
  return status?.toLowerCase().replace(/[^a-z0-9_-]/g, "-") ?? "";
}

function isEntryRunning(entry: TimelineEntry): boolean {
  const status = normalizedStatus(entry.status);
  return Boolean(
    entry.streaming ||
    status === "inprogress" ||
    status === "in-progress" ||
    status === "pending"
  );
}

function activityLabel(entry: TimelineEntry): string {
  const status = normalizedStatus(entry.status);
  if (entry.kind === "command") {
    if (status === "failed" || status === "error")
      return `命令执行失败（${entry.text}）`;
    if (
      status === "cancelled" ||
      status === "canceled" ||
      status === "declined"
    )
      return `命令已取消（${entry.text}）`;
    if (isEntryRunning(entry)) return `正在运行命令（${entry.text}）`;
    return entry.text;
  }
  if (entry.kind === "file") {
    if (entry.fileAction === "image") return `已查看图像（${entry.text}）`;
    if (entry.fileAction === "change") {
      if (isEntryRunning(entry)) return `正在修改文件（${entry.text}）`;
      return `已修改文件（${entry.text}）`;
    }
    return `已读取 ${entry.text}`;
  }
  if (entry.kind === "reasoning")
    return isEntryRunning(entry) ? "正在思考…" : "思考过程";
  if (entry.kind === "tool")
    return isEntryRunning(entry)
      ? `正在调用工具（${entry.text}）`
      : `已调用 ${entry.text}`;
  return entry.text;
}

function activeGroupLabel(group: ThreadActivityGroup): string {
  const active = [...group.entries]
    .reverse()
    .find((entry) => isEntryRunning(entry));
  if (active) {
    if (active.kind === "assistant") return "正在输出过程说明…";
    return activityLabel(active);
  }
  return group.summary;
}

function ActivityIcon({ entry }: { entry: TimelineEntry }) {
  if (isEntryRunning(entry)) return <Spinner className="size-3.5 shrink-0" />;
  if (entry.kind === "command")
    return <TerminalSquare className="size-3.5 shrink-0" />;
  if (entry.kind === "file" && entry.fileAction === "image")
    return <ImageIcon className="size-3.5 shrink-0" />;
  if (entry.kind === "reasoning")
    return <Sparkles className="size-3.5 shrink-0" />;
  if (entry.kind === "tool") return <Wrench className="size-3.5 shrink-0" />;
  return <FileCode2 className="size-3.5 shrink-0" />;
}

function GroupIcon({ group }: { group: ThreadActivityGroup }) {
  if (group.running) return <Spinner className="size-3.5 shrink-0" />;
  if (group.entries.some((entry) => entry.kind === "command"))
    return <TerminalSquare className="size-3.5 shrink-0" />;
  if (group.entries.some((entry) => entry.fileAction === "image"))
    return <ImageIcon className="size-3.5 shrink-0" />;
  if (group.entries.some((entry) => entry.kind === "reasoning"))
    return <Sparkles className="size-3.5 shrink-0" />;
  if (group.entries.some((entry) => entry.kind === "tool"))
    return <Wrench className="size-3.5 shrink-0" />;
  return <FileCode2 className="size-3.5 shrink-0" />;
}

function hasDetails(entry: TimelineEntry): boolean {
  return (
    entry.kind === "command" ||
    entry.kind === "reasoning" ||
    Boolean(entry.output || entry.details || entry.fileChanges?.length)
  );
}

function DiffLines({ diff }: { diff: string }) {
  return (
    <pre className="m-0 max-h-72 overflow-auto py-1.5 font-mono text-[11px] leading-relaxed">
      {diff.split(/\r?\n/).map((line, index) => {
        const cls =
          line.startsWith("+") && !line.startsWith("+++")
            ? "diff-line-add"
            : line.startsWith("-") && !line.startsWith("---")
              ? "diff-line-del"
              : line.startsWith("@@")
                ? "diff-line-hunk"
                : "";
        return (
          <div
            key={index}
            className={cn("px-3 whitespace-pre-wrap break-all", cls)}
          >
            {line || " "}
          </div>
        );
      })}
    </pre>
  );
}

function FileChangeDetails({
  changes,
  fallback,
}: {
  changes: FileChangeItem[];
  fallback?: string | undefined;
}) {
  if (changes.length === 0) {
    return (
      <div className="activity-shell-output overflow-hidden rounded-lg border bg-muted/50">
        <div className="activity-shell-head border-b px-3 py-1.5 text-xs font-medium text-muted-foreground">
          变更
        </div>
        <pre className="activity-detail-body m-0 max-h-72 overflow-auto px-3 py-2 font-mono text-xs whitespace-pre-wrap break-all">
          {fallback ?? ""}
        </pre>
      </div>
    );
  }
  return (
    <div className="flex flex-col gap-2">
      {changes.map((change, index) => (
        <div
          key={`${change.path}-${index}`}
          className="activity-shell-output overflow-hidden rounded-lg border bg-muted/50"
        >
          <div className="activity-shell-head flex items-center justify-between gap-2 border-b px-3 py-1.5 text-xs">
            <span className="truncate font-mono text-foreground">
              {change.path}
            </span>
            <span className="flex shrink-0 items-center gap-1.5 font-mono text-[11px]">
              {change.additions > 0 ? (
                <span className="text-success-foreground">
                  +{change.additions}
                </span>
              ) : null}
              {change.deletions > 0 ? (
                <span className="text-destructive-foreground">
                  -{change.deletions}
                </span>
              ) : null}
            </span>
          </div>
          {change.diff ? (
            <DiffLines diff={change.diff} />
          ) : (
            <div className="px-3 py-2 text-xs text-muted-foreground">
              {change.kind ?? "已变更"}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}

function ActivityDetails({ entry }: { entry: TimelineEntry }) {
  if (entry.kind === "reasoning") {
    return (
      <div className="activity-detail-body activity-reasoning-body whitespace-pre-wrap rounded-lg border bg-muted/30 p-3 text-xs leading-relaxed text-muted-foreground">
        {entry.text || "正在思考…"}
        {isEntryRunning(entry) ? (
          <span className="stream-caret" aria-hidden="true" />
        ) : null}
      </div>
    );
  }
  const shell =
    "activity-shell-output overflow-hidden rounded-lg border bg-muted/50";
  const head =
    "activity-shell-head flex items-center justify-between border-b px-3 py-1.5 text-xs font-medium text-muted-foreground";
  const body =
    "activity-detail-body m-0 overflow-auto px-3 py-2 font-mono text-xs whitespace-pre-wrap break-all";
  if (entry.kind === "command") {
    return (
      <div className={shell}>
        <div className={head}>
          <span>Shell</span>
          {isEntryRunning(entry) ? (
            <span className="text-shimmer text-[11px]">运行中</span>
          ) : null}
        </div>
        <pre className={body}>
          <span className="activity-shell-prompt text-muted-foreground">
            ${" "}
          </span>
          {entry.text}
        </pre>
        <pre className={cn(body, "activity-output-body max-h-72 border-t")}>
          {entry.output || "等待输出…"}
        </pre>
        {typeof entry.exitCode === "number" ? (
          <div className="activity-exit-code border-t px-3 py-1.5 text-xs text-muted-foreground">
            退出码 {entry.exitCode}
          </div>
        ) : null}
      </div>
    );
  }
  if (entry.kind === "file" && entry.fileAction === "change") {
    return (
      <FileChangeDetails
        changes={entry.fileChanges ?? []}
        fallback={entry.details ?? entry.output ?? entry.text}
      />
    );
  }
  if (entry.kind === "tool") {
    return (
      <div className={shell}>
        <div className={head}>
          <span>{entry.text}</span>
          {entry.title ? (
            <span className="text-[11px] opacity-75">{entry.title}</span>
          ) : null}
        </div>
        {entry.details ? (
          <pre className={cn(body, "max-h-48 text-muted-foreground")}>
            {entry.details}
          </pre>
        ) : null}
        {entry.output ? (
          <pre className={cn(body, "max-h-72", entry.details && "border-t")}>
            {entry.output}
          </pre>
        ) : null}
        {!entry.details && !entry.output ? (
          <div className="px-3 py-2 text-xs text-muted-foreground">
            无附加参数或输出
          </div>
        ) : null}
      </div>
    );
  }
  return (
    <div className={shell}>
      <div className={head}>
        <span>{entry.title ?? "输出"}</span>
      </div>
      <pre className={cn(body, "max-h-72")}>
        {entry.details ?? entry.output ?? entry.text}
      </pre>
    </div>
  );
}

function ActivityRow({ entry }: { entry: TimelineEntry }) {
  const [userToggled, setUserToggled] = useState<boolean | null>(null);
  const running = isEntryRunning(entry);

  if (entry.kind === "assistant") {
    return (
      <div className="activity-commentary timeline-enter px-2 py-1 text-[13px] leading-relaxed text-muted-foreground">
        <span className="whitespace-pre-wrap">{entry.text}</span>
        {entry.streaming ? (
          <span className="stream-caret" aria-hidden="true" />
        ) : null}
      </div>
    );
  }

  const status = normalizedStatus(entry.status);
  const rowClass = `activity-row activity-row-${entry.kind}${status ? ` activity-row-${status}` : ""}`;
  const failed = status === "failed" || status === "error";
  const icon = <ActivityIcon entry={entry} />;
  const label = (
    <span
      className={cn(
        "activity-row-label min-w-0 flex-1 truncate",
        running && "text-shimmer"
      )}
    >
      {activityLabel(entry)}
    </span>
  );
  const rowStyle = cn(
    "flex items-center gap-2 rounded-md px-2 py-1.5 text-xs text-muted-foreground transition-colors",
    failed && "text-destructive-foreground"
  );

  if (!hasDetails(entry)) {
    return (
      <div className={cn(rowClass, rowStyle, "timeline-enter")}>
        {icon}
        {label}
      </div>
    );
  }

  const open = userToggled ?? false;
  return (
    <details className={cn(rowClass, "group/row timeline-enter")} open={open}>
      <summary
        onClick={(event) => {
          event.preventDefault();
          setUserToggled((prev) => !(prev ?? false));
        }}
        className={cn(
          rowStyle,
          "cursor-pointer list-none select-none hover:bg-accent [&::-webkit-details-marker]:hidden"
        )}
      >
        {icon}
        {label}
        <ChevronDown className="activity-row-chevron size-3 shrink-0 transition-transform duration-200 group-open/row:rotate-180" />
      </summary>
      <div className="activity-detail details-animated-body px-2 pt-1 pb-2">
        <ActivityDetails entry={entry} />
      </div>
    </details>
  );
}

export function ThreadActivityGroupView({
  group,
}: {
  group: ThreadActivityGroup;
}) {
  const [userToggled, setUserToggled] = useState<boolean | null>(null);
  const [elapsedSeconds, setElapsedSeconds] = useState(0);

  useEffect(() => {
    if (!group.running) {
      setElapsedSeconds(0);
      return;
    }
    const started = Date.now();
    const timer = window.setInterval(() => {
      setElapsedSeconds(Math.max(1, Math.floor((Date.now() - started) / 1000)));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [group.running]);

  const open = userToggled ?? group.running;
  const label = group.running ? activeGroupLabel(group) : group.summary;

  return (
    <details
      className="activity-group group/group timeline-enter my-1 mb-4 ml-9 phone:ml-0"
      open={open}
    >
      <summary
        onClick={(event) => {
          event.preventDefault();
          setUserToggled((prev) => !(prev ?? group.running));
        }}
        className="activity-group-summary flex w-fit max-w-full cursor-pointer list-none items-center gap-2 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors select-none hover:bg-accent [&::-webkit-details-marker]:hidden"
      >
        <GroupIcon group={group} />
        <span
          className={cn(
            "activity-group-label truncate",
            group.running && "text-shimmer"
          )}
        >
          {label}
        </span>
        {group.running && elapsedSeconds > 0 ? (
          <span className="shrink-0 tabular-nums text-[11px] text-muted-foreground/80">
            {elapsedSeconds}s
          </span>
        ) : null}
        <ChevronDown className="activity-group-chevron size-3.5 shrink-0 transition-transform duration-200 group-open/group:rotate-180" />
      </summary>
      <div className="activity-group-items details-animated-body mt-1 flex flex-col gap-0.5 border-l pl-2">
        {group.entries.map((entry) => (
          <ActivityRow entry={entry} key={entry.id} />
        ))}
      </div>
    </details>
  );
}
