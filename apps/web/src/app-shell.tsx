import { useEffect, useRef, useState, type ReactNode } from "react";
import { Outlet } from "@tanstack/react-router";
import { AlertTriangle, CheckCircle2, ShieldAlert, X } from "lucide-react";
import { useGateway } from "./gateway-context";
import { useWorkspace } from "./workspace-context";
import { Sidebar } from "./sidebar";

interface NotificationToast {
  id: string;
  kind: "complete" | "approval";
  message: string;
}

function ErrorToast() {
  const { lastError, clearError } = useGateway();
  if (!lastError) return null;
  return (
    <div className="error-toast" role="alert">
      <AlertTriangle size={17} />
      <span>{lastError}</span>
      <button className="icon-button" onClick={clearError} aria-label="Dismiss error"><X size={15} /></button>
    </div>
  );
}

function stripTitleBadge(value: string): string {
  return value.replace(/^\(\d+\)\s*/, "");
}

function GlobalNotifications() {
  const { notifications, serverRequests } = useGateway();
  const [toasts, setToasts] = useState<NotificationToast[]>([]);
  const [unread, setUnread] = useState(0);
  const seenNotifications = useRef(new Set<string>());
  const seenRequests = useRef(new Set<string>());
  const seenCompletionKeys = useRef(new Set<string>());

  useEffect(() => {
    const additions: NotificationToast[] = [];
    for (const event of notifications) {
      const id = `${event.hostId}:${event.seq}`;
      if (seenNotifications.current.has(id)) continue;
      seenNotifications.current.add(id);
      const turn = event.params.turn && typeof event.params.turn === "object"
        ? event.params.turn as Record<string, unknown>
        : null;
      const turnId = typeof event.params.turnId === "string"
        ? event.params.turnId
        : typeof turn?.id === "string"
          ? turn.id
          : null;
      const completionKey = `${event.hostId}:${turnId ?? event.seq}`;
      const turnStatus = typeof turn?.status === "string" ? turn.status : null;
      if ((event.method === "turn/completed" || event.method === "turn/interrupted") && !seenCompletionKeys.current.has(completionKey)) {
        seenCompletionKeys.current.add(completionKey);
        additions.push({
          id: `complete:${completionKey}`,
          kind: "complete",
          message: event.method === "turn/interrupted" || turnStatus === "interrupted"
            ? "Codex turn was interrupted."
            : turnStatus === "failed"
              ? "Codex turn failed."
              : "Codex finished a turn.",
        });
      }
    }
    if (additions.length === 0) return;
    if (document.hidden) setUnread((value) => value + additions.length);
    setToasts((current) => [...current, ...additions].slice(-3));
  }, [notifications]);

  useEffect(() => {
    const additions: NotificationToast[] = [];
    for (const request of serverRequests) {
      if (seenRequests.current.has(request.id)) continue;
      seenRequests.current.add(request.id);
      additions.push({
        id: `approval:${request.id}`,
        kind: "approval",
        message: "Codex is waiting for your approval.",
      });
    }
    if (additions.length === 0) return;
    if (document.hidden) setUnread((value) => value + additions.length);
    setToasts((current) => [...current, ...additions].slice(-3));
  }, [serverRequests]);

  useEffect(() => {
    const handleTurnFinished = (raw: Event) => {
      const detail = (raw as CustomEvent<{ hostId?: string; turnId?: string; status?: string }>).detail;
      if (!detail?.hostId || !detail.turnId) return;
      const key = `${detail.hostId}:${detail.turnId}`;
      if (seenCompletionKeys.current.has(key)) return;
      seenCompletionKeys.current.add(key);
      if (document.hidden) setUnread((value) => value + 1);
      setToasts((current) => [
        ...current,
        {
          id: `complete:${key}`,
          kind: "complete" as const,
          message: detail.status === "interrupted"
            ? "Codex turn was interrupted."
            : detail.status === "failed"
              ? "Codex turn failed."
              : "Codex finished a turn.",
        },
      ].slice(-3));
    };
    window.addEventListener("gpt-remote:turn-finished", handleTurnFinished);
    return () => window.removeEventListener("gpt-remote:turn-finished", handleTurnFinished);
  }, []);
  useEffect(() => {
    if (toasts.length === 0) return;
    const timer = window.setTimeout(() => setToasts([]), 6_000);
    return () => window.clearTimeout(timer);
  }, [toasts]);

  useEffect(() => {
    const handleVisibility = () => {
      if (!document.hidden) setUnread(0);
    };
    document.addEventListener("visibilitychange", handleVisibility);
    window.addEventListener("focus", handleVisibility);
    return () => {
      document.removeEventListener("visibilitychange", handleVisibility);
      window.removeEventListener("focus", handleVisibility);
    };
  }, []);

  useEffect(() => {
    if (unread === 0) return;
    const title = document.querySelector("title");
    if (!title) return;
    const applyBadge = () => {
      const base = stripTitleBadge(document.title);
      const desired = `(${unread}) ${base}`;
      if (document.title !== desired) document.title = desired;
    };
    applyBadge();
    const observer = new MutationObserver(applyBadge);
    observer.observe(title, { childList: true, subtree: true, characterData: true });
    return () => {
      observer.disconnect();
      document.title = stripTitleBadge(document.title);
    };
  }, [unread]);

  if (toasts.length === 0) return null;
  return (
    <div className="notification-stack" aria-live="polite">
      {toasts.map((toast) => (
        <div className={`notification-toast ${toast.kind}`} key={toast.id} role="status">
          {toast.kind === "approval" ? <ShieldAlert size={18} /> : <CheckCircle2 size={18} />}
          <span>{toast.message}</span>
          <button
            className="icon-button"
            aria-label="Dismiss notification"
            onClick={() => setToasts((current) => current.filter((item) => item.id !== toast.id))}
          >
            <X size={15} />
          </button>
        </div>
      ))}
    </div>
  );
}

export function AppShell({ children }: { children: ReactNode }) {
  const { sidebarOpen, closeSidebar } = useWorkspace();
  return (
    <div className="app-shell">
      <Sidebar />
      {sidebarOpen ? <button className="sidebar-scrim" aria-label="Close sidebar" onClick={closeSidebar} /> : null}
      <main className="workspace">
        {children ?? <Outlet />}
      </main>
      <GlobalNotifications />
      <ErrorToast />
    </div>
  );
}