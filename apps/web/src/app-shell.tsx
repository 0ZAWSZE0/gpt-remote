import { useEffect, useRef, useState, type ReactNode } from "react";
import { Outlet } from "@tanstack/react-router";
import { toastManager } from "@/components/ui/toast";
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
  useEffect(() => {
    if (!lastError) return;
    toastManager.add({
      type: "error",
      title: lastError,
      timeout: 8_000,
      onClose: clearError,
    });
  }, [clearError, lastError]);
  return null;
}

function pushToasts(additions: NotificationToast[]) {
  for (const toast of additions) {
    toastManager.add({
      id: toast.id,
      type: toast.kind === "approval" ? "warning" : "success",
      title: toast.message,
      timeout: 6_000,
    });
  }
}

function stripTitleBadge(value: string): string {
  return value.replace(/^\(\d+\)\s*/, "");
}

function GlobalNotifications() {
  const { notifications, serverRequests } = useGateway();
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
      const turn =
        event.params.turn && typeof event.params.turn === "object"
          ? (event.params.turn as Record<string, unknown>)
          : null;
      const turnId =
        typeof event.params.turnId === "string"
          ? event.params.turnId
          : typeof turn?.id === "string"
            ? turn.id
            : null;
      const completionKey = `${event.hostId}:${turnId ?? event.seq}`;
      const turnStatus = typeof turn?.status === "string" ? turn.status : null;
      if (
        (event.method === "turn/completed" ||
          event.method === "turn/interrupted") &&
        !seenCompletionKeys.current.has(completionKey)
      ) {
        seenCompletionKeys.current.add(completionKey);
        additions.push({
          id: `complete:${completionKey}`,
          kind: "complete",
          message:
            event.method === "turn/interrupted" || turnStatus === "interrupted"
              ? "Codex 本轮已中断。"
              : turnStatus === "failed"
                ? "Codex 本轮执行失败。"
                : "Codex 已完成本轮。",
        });
      }
    }
    if (additions.length === 0) return;
    if (document.hidden) setUnread((value) => value + additions.length);
    pushToasts(additions);
  }, [notifications]);

  useEffect(() => {
    const additions: NotificationToast[] = [];
    for (const request of serverRequests) {
      if (seenRequests.current.has(request.id)) continue;
      seenRequests.current.add(request.id);
      additions.push({
        id: `approval:${request.id}`,
        kind: "approval",
        message: "Codex 正在等待你的批准。",
      });
    }
    if (additions.length === 0) return;
    if (document.hidden) setUnread((value) => value + additions.length);
    pushToasts(additions);
  }, [serverRequests]);

  useEffect(() => {
    const handleTurnFinished = (raw: Event) => {
      const detail = (
        raw as CustomEvent<{
          hostId?: string;
          turnId?: string;
          status?: string;
        }>
      ).detail;
      if (!detail?.hostId || !detail.turnId) return;
      const key = `${detail.hostId}:${detail.turnId}`;
      if (seenCompletionKeys.current.has(key)) return;
      seenCompletionKeys.current.add(key);
      if (document.hidden) setUnread((value) => value + 1);
      pushToasts([
        {
          id: `complete:${key}`,
          kind: "complete",
          message:
            detail.status === "interrupted"
              ? "Codex 本轮已中断。"
              : detail.status === "failed"
                ? "Codex 本轮执行失败。"
                : "Codex 已完成本轮。",
        },
      ]);
    };
    window.addEventListener("gpt-remote:turn-finished", handleTurnFinished);
    return () =>
      window.removeEventListener(
        "gpt-remote:turn-finished",
        handleTurnFinished
      );
  }, []);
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
    observer.observe(title, {
      childList: true,
      subtree: true,
      characterData: true,
    });
    return () => {
      observer.disconnect();
      document.title = stripTitleBadge(document.title);
    };
  }, [unread]);

  return null;
}

export function AppShell({ children }: { children: ReactNode }) {
  const { sidebarOpen, closeSidebar } = useWorkspace();
  return (
    <div className="app-shell flex h-dvh w-full overflow-hidden bg-background">
      <Sidebar />
      {sidebarOpen ? (
        <button
          className="sidebar-scrim fixed inset-0 z-30 hidden bg-black/50 backdrop-blur-[2px] mobile:block"
          aria-label="关闭侧边栏"
          onClick={closeSidebar}
        />
      ) : null}
      <main className="workspace flex min-w-0 flex-1 flex-col">
        {children ?? <Outlet />}
      </main>
      <GlobalNotifications />
      <ErrorToast />
    </div>
  );
}
