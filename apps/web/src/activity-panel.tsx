import { useState } from "react";
import {
  FileCode2,
  FlaskConical,
  Image,
  TerminalSquare,
  X,
} from "lucide-react";
import type { TimelineEntry } from "./timeline";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Tabs, TabsList, TabsTab } from "@/components/ui/tabs";

type ActivityTab = "changes" | "terminal" | "tests" | "artifacts";

const tabs: Array<{ id: ActivityTab; label: string; icon: typeof FileCode2 }> =
  [
    { id: "changes", label: "文件变更", icon: FileCode2 },
    { id: "terminal", label: "终端", icon: TerminalSquare },
    { id: "tests", label: "测试", icon: FlaskConical },
    { id: "artifacts", label: "附件", icon: Image },
  ];

function tabEntries(
  entries: TimelineEntry[],
  tab: ActivityTab
): TimelineEntry[] {
  if (tab === "changes")
    return entries.filter((entry) => entry.kind === "file");
  if (tab === "terminal")
    return entries.filter((entry) => entry.kind === "command");
  if (tab === "tests") {
    return entries.filter(
      (entry) =>
        entry.kind === "command" &&
        /test|lint|build|pytest|vitest|cargo/i.test(entry.text)
    );
  }
  return entries.filter((entry) => entry.title === "附件");
}

function EmptyActivity({ tab }: { tab: ActivityTab }) {
  const copy: Record<ActivityTab, string> = {
    changes: "这里会显示文件变更。",
    terminal: "这里会显示命令输出。",
    tests: "这里会显示测试和构建记录。",
    artifacts: "这里会显示截图和生成的图片。",
  };
  return (
    <div className="activity-empty p-6 text-center text-sm text-muted-foreground">
      {copy[tab]}
    </div>
  );
}

function statusVariant(status: string) {
  const value = status.toLowerCase();
  if (value === "completed") return "success" as const;
  if (value === "failed" || value === "error") return "error" as const;
  if (value === "inprogress" || value === "pending") return "info" as const;
  return "outline" as const;
}

export function ActivityPanel({
  entries,
  open,
  onClose,
}: {
  entries: TimelineEntry[];
  open: boolean;
  onClose(): void;
}) {
  const [tab, setTab] = useState<ActivityTab>("changes");
  if (!open) return null;
  const rows = tabEntries(entries, tab);
  return (
    <aside
      className={
        "activity-panel flex w-[360px] shrink-0 flex-col border-l bg-card " +
        "mobile:fixed mobile:inset-x-2.5 mobile:bottom-2.5 mobile:z-50 mobile:h-[min(58vh,560px)] mobile:w-auto mobile:overflow-hidden mobile:rounded-2xl mobile:border mobile:shadow-xl"
      }
    >
      <div className="activity-header flex items-center justify-between gap-2 border-b px-2 pt-1">
        <Tabs
          value={tab}
          onValueChange={(value) => setTab(value as ActivityTab)}
          className="min-w-0"
        >
          <TabsList variant="underline" className="activity-tabs">
            {tabs.map((item) => {
              const Icon = item.icon;
              return (
                <TabsTab key={item.id} value={item.id} className="activity-tab">
                  <Icon />
                  <span>{item.label}</span>
                </TabsTab>
              );
            })}
          </TabsList>
        </Tabs>
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={onClose}
          aria-label="关闭活动面板"
        >
          <X />
        </Button>
      </div>
      <ScrollArea className="activity-content min-h-0 flex-1">
        <div className="flex flex-col gap-3 p-3">
          {rows.length === 0 ? (
            <EmptyActivity tab={tab} />
          ) : (
            rows.map((entry) => (
              <article
                className="activity-item flex flex-col gap-2 rounded-lg border p-3"
                key={entry.id}
              >
                <div className="activity-item-head flex items-start justify-between gap-2">
                  <strong className="min-w-0 text-xs font-medium break-all">
                    {entry.text || entry.title || entry.kind}
                  </strong>
                  {entry.status ? (
                    <Badge
                      size="sm"
                      variant={statusVariant(entry.status)}
                      className="status-pill"
                    >
                      {entry.status}
                    </Badge>
                  ) : null}
                </div>
                {entry.output ? (
                  <pre className="terminal-output m-0 max-h-64 overflow-auto rounded-md bg-muted/60 p-2.5 font-mono text-xs whitespace-pre-wrap break-all">
                    {entry.output}
                  </pre>
                ) : null}
                {entry.details && tab === "changes" ? (
                  <pre className="code-output m-0 max-h-64 overflow-auto rounded-md bg-muted/60 p-2.5 font-mono text-xs whitespace-pre-wrap break-all">
                    {entry.details}
                  </pre>
                ) : null}
                {!entry.output && !entry.details ? (
                  <div className="activity-meta text-xs text-muted-foreground">
                    {entry.title ?? entry.kind}
                  </div>
                ) : null}
              </article>
            ))
          )}
        </div>
      </ScrollArea>
    </aside>
  );
}
