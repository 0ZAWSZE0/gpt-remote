import { useState } from "react";
import { FileCode2, FlaskConical, Image, TerminalSquare, X } from "lucide-react";
import type { TimelineEntry } from "./timeline";

type ActivityTab = "changes" | "terminal" | "tests" | "artifacts";

const tabs: Array<{ id: ActivityTab; label: string; icon: typeof FileCode2 }> = [
  { id: "changes", label: "Changes", icon: FileCode2 },
  { id: "terminal", label: "Terminal", icon: TerminalSquare },
  { id: "tests", label: "Tests", icon: FlaskConical },
  { id: "artifacts", label: "Artifacts", icon: Image },
];

function tabEntries(entries: TimelineEntry[], tab: ActivityTab): TimelineEntry[] {
  if (tab === "changes") return entries.filter((entry) => entry.kind === "file");
  if (tab === "terminal") return entries.filter((entry) => entry.kind === "command");
  if (tab === "tests") {
    return entries.filter((entry) => entry.kind === "command" && /test|lint|build|pytest|vitest|cargo/i.test(entry.text));
  }
  return entries.filter((entry) => entry.title === "Artifact");
}

function EmptyActivity({ tab }: { tab: ActivityTab }) {
  const copy: Record<ActivityTab, string> = {
    changes: "File changes will appear here.",
    terminal: "Command output will appear here.",
    tests: "Test and build runs will appear here.",
    artifacts: "Screenshots and generated images will appear here.",
  };
  return <div className="activity-empty">{copy[tab]}</div>;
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
    <aside className="activity-panel">
      <div className="activity-header">
        <div className="activity-tabs" role="tablist">
          {tabs.map((item) => {
            const Icon = item.icon;
            return (
              <button
                key={item.id}
                className={`activity-tab ${tab === item.id ? "active" : ""}`}
                onClick={() => setTab(item.id)}
                role="tab"
                aria-selected={tab === item.id}
              >
                <Icon size={15} />
                <span>{item.label}</span>
              </button>
            );
          })}
        </div>
        <button className="icon-button" onClick={onClose} aria-label="Close activity panel"><X size={17} /></button>
      </div>
      <div className="activity-content">
        {rows.length === 0 ? <EmptyActivity tab={tab} /> : rows.map((entry) => (
          <article className="activity-item" key={entry.id}>
            <div className="activity-item-head">
              <strong>{entry.text || entry.title || entry.kind}</strong>
              {entry.status ? <span className={`status-pill ${entry.status}`}>{entry.status}</span> : null}
            </div>
            {entry.output ? <pre className="terminal-output">{entry.output}</pre> : null}
            {entry.details && tab === "changes" ? <pre className="code-output">{entry.details}</pre> : null}
            {!entry.output && !entry.details ? <div className="activity-meta">{entry.title ?? entry.kind}</div> : null}
          </article>
        ))}
      </div>
    </aside>
  );
}
