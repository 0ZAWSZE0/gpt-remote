import { useMemo, useState, type FormEvent } from "react";
import { useNavigate, useRouterState } from "@tanstack/react-router";
import {
  ChevronDown,
  CircleDot,
  Laptop,
  LoaderCircle,
  LogOut,
  MessageSquarePlus,
  Plus,
  Search,
  Server,
  Smartphone,
  Unplug,
  X,
} from "lucide-react";
import { useAuth } from "./auth-context";
import { useGateway } from "./gateway-context";
import { useWorkspace } from "./workspace-context";
import { enrollHost } from "./api";
import type { Project, ThreadRecord } from "./types";

function formatRelative(timestamp: number): string {
  const seconds = Math.max(1, Math.floor(Date.now() / 1000 - timestamp));
  if (seconds < 60) return "now";
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3600)}h`;
  if (seconds < 604_800) return `${Math.floor(seconds / 86_400)}d`;
  return new Date(timestamp * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

function statusLabel(status: string): string {
  if (status === "online") return "Online";
  if (status === "pending") return "Waiting for approval";
  if (status === "incompatible") return "Incompatible";
  return "Offline";
}

function enrollmentCopy(): string {
  return "Start the Host Agent on your Codex computer, then enter the one-time code it shows.";
}

function HostEnrollmentDialog({ onClose }: { onClose(): void }) {
  const [code, setCode] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      await enrollHost(code.trim());
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not enroll Host");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="modal-backdrop" role="presentation" onMouseDown={onClose}>
      <section className="modal-card small" role="dialog" aria-modal="true" aria-labelledby="enroll-title" onMouseDown={(event) => event.stopPropagation()}>
        <div className="modal-header">
          <div>
            <span className="eyebrow">Connect a computer</span>
            <h2 id="enroll-title">Add a Codex Host</h2>
          </div>
          <button className="icon-button" onClick={onClose} aria-label="Close"><X size={18} /></button>
        </div>
        <p className="muted">{enrollmentCopy()}</p>
        <form onSubmit={handleSubmit} className="stack">
          <label className="field">
            <span>Host enrollment code</span>
            <input
              className="text-input code-input"
              value={code}
              onChange={(event) => setCode(event.target.value.toUpperCase())}
              placeholder="ABCD-EFGH"
              autoFocus
            />
          </label>
          {error ? <div className="form-error">{error}</div> : null}
          <button className="button primary wide" disabled={submitting || code.trim().length < 4}>
            {submitting ? <LoaderCircle className="spin" size={17} /> : <Plus size={17} />}
            Add Host
          </button>
        </form>
      </section>
    </div>
  );
}

function ThreadRow({ thread, active, onSelect }: { thread: ThreadRecord; active: boolean; onSelect(): void }) {
  const title = thread.name || thread.preview || "Untitled thread";
  return (
    <button className={`thread-row ${active ? "active" : ""}`} onClick={onSelect}>
      <span className="thread-row-title">{title}</span>
      <span className="thread-row-time">{formatRelative(thread.recencyAt ?? thread.updatedAt)}</span>
    </button>
  );
}

export function Sidebar() {
  const { hosts, selectedHost, selectedHostId, setSelectedHostId, projects, threads, sidebarOpen, closeSidebar, openSidebar } = useWorkspace();
  const { connectionState } = useGateway();
  const { logout } = useAuth();
  const navigate = useNavigate();
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const [query, setQuery] = useState("");
  const [showEnroll, setShowEnroll] = useState(false);
  const [hostMenuOpen, setHostMenuOpen] = useState(false);

  const filteredThreads = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return threads;
    return threads.filter((thread) => `${thread.name ?? ""} ${thread.preview}`.toLowerCase().includes(needle));
  }, [query, threads]);

  const groups = useMemo(() => {
    const byId = new Map<string, Project>(projects.map((project) => [project.id, project]));
    const grouped = new Map<string, ThreadRecord[]>();
    for (const thread of filteredThreads) {
      const key = thread.projectId ?? "__none";
      grouped.set(key, [...(grouped.get(key) ?? []), thread]);
    }
    return [...grouped.entries()].map(([id, rows]) => ({
      id,
      name: id === "__none" ? "Other threads" : byId.get(id)?.name ?? "Project",
      rows: rows.sort((a, b) => (b.recencyAt ?? b.updatedAt) - (a.recencyAt ?? a.updatedAt)),
    }));
  }, [filteredThreads, projects]);

  function selectThread(threadId: string) {
    void navigate({ to: "/thread/$threadId", params: { threadId } });
    closeSidebar();
  }

  function selectHost(hostId: string) {
    setSelectedHostId(hostId);
    setHostMenuOpen(false);
    void navigate({ to: "/" });
  }

  async function handleLogout() {
    await logout();
    await navigate({ to: "/login", replace: true });
  }

  const mobileOnline = selectedHost?.platform === "android" || selectedHost?.platform === "ios";

  return (
    <>
      <aside className={`sidebar ${sidebarOpen ? "open" : ""}`}>
        <div className="sidebar-top">
          <div className="sidebar-brand">
            <div className="brand-mark small"><span>›_</span></div>
            <div className="sidebar-brand-copy">
              <strong>GPT Remote</strong>
              <span>Codex control plane</span>
            </div>
            <button className="icon-button mobile-only" onClick={closeSidebar} aria-label="Close navigation"><X size={18} /></button>
          </div>

          <button className="new-thread-button" onClick={() => { void navigate({ to: "/" }); closeSidebar(); }}>
            <MessageSquarePlus size={18} />
            <span>New thread</span>
            <kbd>⌘ N</kbd>
          </button>

          <div className="host-picker-wrap">
            <button className="host-picker" onClick={() => setHostMenuOpen((open) => !open)} disabled={hosts.length === 0}>
              <span className={`status-dot ${selectedHost?.status ?? "offline"}`} />
              <span className="host-picker-copy">
                <strong>{selectedHost?.name ?? "No Host connected"}</strong>
                <span>{selectedHost ? statusLabel(selectedHost.status) : "Add a computer to begin"}</span>
              </span>
              <ChevronDown size={15} className={hostMenuOpen ? "rotated" : ""} />
            </button>
            {hostMenuOpen ? (
              <div className="host-menu">
                {hosts.map((host) => (
                  <button key={host.id} className={`host-menu-row ${host.id === selectedHostId ? "selected" : ""}`} onClick={() => selectHost(host.id)}>
                    {host.platform?.includes("win") ? <Laptop size={16} /> : <Server size={16} />}
                    <span>{host.name}</span>
                    <span className={`mini-status ${host.status}`}>{statusLabel(host.status)}</span>
                  </button>
                ))}
                <button className="host-menu-add" onClick={() => { setHostMenuOpen(false); setShowEnroll(true); }}>
                  <Plus size={16} /> Add Host
                </button>
              </div>
            ) : null}
          </div>

          <div className="search-box">
            <Search size={16} />
            <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search threads" />
          </div>
        </div>

        <div className="thread-catalog">
          {hosts.length === 0 ? (
            <div className="sidebar-empty">
              <div className="empty-icon"><Server size={23} /></div>
              <strong>No Codex Host yet</strong>
              <p>Start the Host Agent, then add it with a one-time code.</p>
              <button className="button secondary small" onClick={() => setShowEnroll(true)}><Plus size={15} /> Add Host</button>
            </div>
          ) : selectedHost?.status !== "online" ? (
            <div className="sidebar-empty">
              <div className="empty-icon"><Unplug size={22} /></div>
              <strong>Host is {selectedHost ? selectedHost.status : "offline"}</strong>
              <p>Threads remain available from the last synchronized summary.</p>
            </div>
          ) : groups.length === 0 ? (
            <div className="sidebar-empty">
              <div className="empty-icon"><CircleDot size={22} /></div>
              <strong>{query ? "No matching threads" : "No threads yet"}</strong>
              <p>{query ? "Try a different search." : "Start with a short instruction in the main panel."}</p>
            </div>
          ) : (
            groups.map((group) => (
              <section className="thread-group" key={group.id}>
                <div className="thread-group-label">{group.name}</div>
                {group.rows.map((thread) => (
                  <ThreadRow
                    key={thread.id}
                    thread={thread}
                    active={pathname === `/thread/${thread.id}`}
                    onSelect={() => selectThread(thread.id)}
                  />
                ))}
              </section>
            ))
          )}
        </div>

        <div className="sidebar-footer">
          <div className="connection-line">
            {connectionState === "connected" ? <CircleDot size={14} /> : <Unplug size={14} />}
            <span>{connectionState === "connected" ? "Gateway connected" : "Gateway reconnecting…"}</span>
            <button className="icon-button mobile-only" onClick={openSidebar} aria-label="Open navigation"><Smartphone size={16} /></button>
          </div>
          <div className="footer-actions">
            <button className="icon-button" onClick={() => void handleLogout()} title="Sign out"><LogOut size={17} /></button>
            <span className="footer-hint">LAN only</span>
          </div>
        </div>
      </aside>
      {showEnroll ? <HostEnrollmentDialog onClose={() => setShowEnroll(false)} /> : null}
    </>
  );
}
