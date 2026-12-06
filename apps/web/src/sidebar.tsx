import { useEffect, useMemo, useState, type FormEvent } from "react";
import { useNavigate, useRouterState } from "@tanstack/react-router";
import {
  Archive,
  ChevronRight,
  CircleDot,
  Folder,
  LogOut,
  Pin,
  Plus,
  Search,
  Server,
  SlidersHorizontal,
  SquarePen,
  Unplug,
  X,
} from "lucide-react";
import { useAuth } from "./auth-context";
import { useGateway } from "./gateway-context";
import { useWorkspace } from "./workspace-context";
import { enrollHost } from "./api";
import { buildProjectGroups } from "./project-groups";
import { BrandMark } from "./brand-mark";
import { StatusDot } from "./status-dot";
import type { ThreadRecord } from "./types";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Collapsible,
  CollapsiblePanel,
  CollapsibleTrigger,
} from "@/components/ui/collapsible";
import {
  Dialog,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogPanel,
  DialogPopup,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Spinner } from "@/components/ui/spinner";
import { cn } from "@/lib/utils";

function formatRelative(timestamp: number): string {
  const seconds = Math.max(1, Math.floor(Date.now() / 1000 - timestamp));
  if (seconds < 60) return "现在";
  if (seconds < 3600) return `${Math.floor(seconds / 60)} 分钟前`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3600)} 小时前`;
  if (seconds < 604_800) return `${Math.floor(seconds / 86_400)} 天前`;
  return new Date(timestamp * 1000).toLocaleDateString("zh-CN", {
    month: "short",
    day: "numeric",
  });
}

function statusLabel(status: string): string {
  if (status === "online") return "在线";
  if (status === "pending") return "等待批准";
  if (status === "incompatible") return "版本不兼容";
  return "离线";
}

function enrollmentCopy(): string {
  return "先启动 Codex 电脑上的本机助手，再输入它显示的一次性配对码。";
}

function HostEnrollmentDialog({
  open,
  onClose,
}: {
  open: boolean;
  onClose(): void;
}) {
  const [code, setCode] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      await enrollHost(code.trim());
      setCode("");
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "无法添加主机");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
    >
      <DialogPopup className="max-w-md">
        <form onSubmit={handleSubmit} className="contents">
          <DialogHeader>
            <span className="text-xs font-medium text-muted-foreground">
              连接电脑
            </span>
            <DialogTitle>添加 Codex 主机</DialogTitle>
            <DialogDescription>{enrollmentCopy()}</DialogDescription>
          </DialogHeader>
          <DialogPanel className="flex flex-col gap-4">
            <Field>
              <FieldLabel>主机配对码</FieldLabel>
              <Input
                className="[&_input]:font-mono [&_input]:uppercase [&_input]:tracking-widest"
                value={code}
                onChange={(event) => setCode(event.target.value.toUpperCase())}
                placeholder="ABCD-EFGH"
                autoFocus
              />
            </Field>
            {error ? (
              <Alert variant="error" className="form-error">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
          </DialogPanel>
          <DialogFooter>
            <Button type="button" variant="ghost" onClick={onClose}>
              取消
            </Button>
            <Button
              type="submit"
              loading={submitting}
              disabled={code.trim().length < 4}
            >
              <Plus /> 添加主机
            </Button>
          </DialogFooter>
        </form>
      </DialogPopup>
    </Dialog>
  );
}

const PINNED_THREADS_STORAGE_KEY = "gpt-remote.pinnedThreads";

function readPinnedThreadIds(): Set<string> {
  try {
    const raw = window.localStorage.getItem(PINNED_THREADS_STORAGE_KEY);
    if (!raw) return new Set();
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return new Set();
    return new Set(
      parsed.filter((item): item is string => typeof item === "string")
    );
  } catch {
    return new Set();
  }
}

function writePinnedThreadIds(ids: ReadonlySet<string>): void {
  try {
    window.localStorage.setItem(
      PINNED_THREADS_STORAGE_KEY,
      JSON.stringify([...ids])
    );
  } catch {
    // Ignore storage write failures in restricted environments.
  }
}

function isThreadStatusActive(status: ThreadRecord["status"]): boolean {
  if (typeof status === "string") return status === "active";
  return status?.type === "active";
}

function ThreadRow({
  thread,
  active,
  processing,
  pinned,
  archiving,
  canArchive,
  onSelect,
  onTogglePin,
  onArchive,
}: {
  thread: ThreadRecord;
  active: boolean;
  processing: boolean;
  pinned: boolean;
  archiving: boolean;
  canArchive: boolean;
  onSelect(): void;
  onTogglePin(): void;
  onArchive(): void;
}) {
  const title = thread.name || thread.preview || "未命名会话";
  return (
    <div
      className={cn(
        "group/row thread-row flex w-full items-center justify-between gap-1.5 rounded-md px-2 py-1.5 text-left text-sm transition-colors hover:bg-accent",
        active && "active bg-accent font-medium"
      )}
    >
      <button
        type="button"
        className="thread-row-title min-w-0 flex-1 cursor-pointer truncate text-left outline-none"
        onClick={onSelect}
      >
        {title}
      </button>
      <span className="shrink-0 group-hover/row:hidden group-focus-within/row:hidden">
        {processing ? (
          <Spinner
            className="thread-row-spinner size-3.5 text-muted-foreground"
            aria-label="正在处理"
          />
        ) : (
          <span className="thread-row-time inline-flex items-center gap-1 text-xs text-muted-foreground">
            {pinned ? (
              <Pin
                className="size-3 text-muted-foreground/80"
                aria-label="已置顶"
              />
            ) : null}
            {formatRelative(thread.recencyAt ?? thread.updatedAt)}
          </span>
        )}
      </span>
      <div className="thread-row-actions hidden shrink-0 items-center gap-0.5 group-hover/row:flex group-focus-within/row:flex">
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          className={cn(
            "text-muted-foreground hover:text-foreground",
            pinned && "text-foreground"
          )}
          aria-label={pinned ? "取消置顶" : "置顶会话"}
          aria-pressed={pinned}
          title={pinned ? "取消置顶" : "置顶会话"}
          onClick={(event) => {
            event.stopPropagation();
            onTogglePin();
          }}
        >
          <Pin className={cn(pinned && "fill-current")} />
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          className="text-muted-foreground hover:text-foreground"
          aria-label="归档会话"
          title="归档会话"
          disabled={!canArchive || archiving}
          onClick={(event) => {
            event.stopPropagation();
            onArchive();
          }}
        >
          {archiving ? <Spinner /> : <Archive />}
        </Button>
      </div>
    </div>
  );
}

function SidebarEmpty({
  icon,
  title,
  children,
}: {
  icon: React.ReactNode;
  title: string;
  children?: React.ReactNode;
}) {
  return (
    <Empty className="sidebar-empty p-4">
      <EmptyHeader>
        <EmptyMedia variant="icon">{icon}</EmptyMedia>
        <EmptyTitle className="text-sm">{title}</EmptyTitle>
        {children ? (
          <EmptyDescription className="text-xs">{children}</EmptyDescription>
        ) : null}
      </EmptyHeader>
    </Empty>
  );
}

function SectionHeading({
  label,
  open,
  onToggle,
  children,
}: {
  label: string;
  open: boolean;
  onToggle(): void;
  children?: React.ReactNode;
}) {
  return (
    <div className="sidebar-section-heading flex items-center justify-between px-1">
      <button
        type="button"
        className="sidebar-section-toggle flex flex-1 items-center gap-1 rounded px-1 py-1 text-xs font-medium text-muted-foreground hover:text-foreground"
        aria-expanded={open}
        onClick={onToggle}
      >
        <span>{label}</span>
        <ChevronRight
          className={cn("size-3.5 transition-transform", open && "rotate-90")}
        />
      </button>
      {children}
    </div>
  );
}

export function Sidebar() {
  const {
    hosts,
    selectedHost,
    projects,
    threads,
    refreshThreads,
    sidebarOpen,
    closeSidebar,
  } = useWorkspace();
  const { connectionState, notifications, request } = useGateway();
  const { logout } = useAuth();
  const navigate = useNavigate();
  const pathname = useRouterState({
    select: (state) => state.location.pathname,
  });
  const [query, setQuery] = useState("");
  const [showEnroll, setShowEnroll] = useState(false);
  const [pinnedExpanded, setPinnedExpanded] = useState(true);
  const [projectsExpanded, setProjectsExpanded] = useState(true);
  const [recentExpanded, setRecentExpanded] = useState(false);
  const [expandedProjectIds, setExpandedProjectIds] = useState<Set<string>>(
    () => new Set()
  );
  const [pinnedIds, setPinnedIds] = useState<Set<string>>(() =>
    readPinnedThreadIds()
  );
  const [archivingThreadIds, setArchivingThreadIds] = useState<Set<string>>(
    () => new Set()
  );
  const canArchive =
    selectedHost?.status === "online" && connectionState === "connected";

  const runningThreadIds = useMemo(() => {
    const active = new Set<string>();
    for (const thread of threads) {
      if (isThreadStatusActive(thread.status)) active.add(thread.id);
    }
    for (const event of notifications) {
      if (selectedHost?.id && event.hostId !== selectedHost.id) continue;
      const threadId =
        typeof event.params.threadId === "string"
          ? event.params.threadId
          : typeof (event.params.thread as { id?: unknown } | undefined)?.id ===
              "string"
            ? String((event.params.thread as { id: string }).id)
            : null;
      if (!threadId) continue;
      if (event.method === "turn/started") {
        active.add(threadId);
      } else if (
        event.method === "turn/completed" ||
        event.method === "turn/interrupted"
      ) {
        active.delete(threadId);
      } else if (event.method === "thread/status/changed") {
        const status = event.params.status as
          ThreadRecord["status"] | undefined;
        if (status && isThreadStatusActive(status)) active.add(threadId);
        else active.delete(threadId);
      }
    }
    return active;
  }, [notifications, selectedHost?.id, threads]);

  const groups = useMemo(
    () => buildProjectGroups(projects, threads, query),
    [projects, threads, query]
  );
  const pinnedThreads = useMemo(
    () =>
      groups
        .flatMap((group) => group.rows)
        .filter((thread) => pinnedIds.has(thread.id))
        .sort(
          (left, right) =>
            (right.recencyAt ?? right.updatedAt) -
            (left.recencyAt ?? left.updatedAt)
        ),
    [groups, pinnedIds]
  );
  const visibleProjects = useMemo(
    () =>
      groups
        .filter((group) => !group.isOther)
        .map((group) => ({
          ...group,
          rows: group.rows.filter((thread) => !pinnedIds.has(thread.id)),
        })),
    [groups, pinnedIds]
  );
  const recentThreads = useMemo(
    () =>
      groups
        .flatMap((group) => group.rows)
        .filter((thread) => !pinnedIds.has(thread.id))
        .sort(
          (left, right) =>
            (right.recencyAt ?? right.updatedAt) -
            (left.recencyAt ?? left.updatedAt)
        ),
    [groups, pinnedIds]
  );
  const searching = query.trim().length > 0;
  const showPinned = searching || pinnedExpanded;
  const showProjects = searching || projectsExpanded;
  const showRecent = searching || recentExpanded;

  useEffect(() => {
    const activeProject = groups.find((group) =>
      group.rows.some((thread) => pathname === `/thread/${thread.id}`)
    );
    if (!activeProject || activeProject.isOther) return;
    setExpandedProjectIds((current) => {
      if (current.has(activeProject.id)) return current;
      const next = new Set(current);
      next.add(activeProject.id);
      return next;
    });
  }, [groups, pathname]);

  function selectThread(threadId: string) {
    void navigate({ to: "/thread/$threadId", params: { threadId } });
    closeSidebar();
  }

  function togglePin(threadId: string) {
    setPinnedIds((current) => {
      const next = new Set(current);
      if (next.has(threadId)) next.delete(threadId);
      else next.add(threadId);
      writePinnedThreadIds(next);
      return next;
    });
  }

  async function archiveThread(threadId: string) {
    if (!selectedHost || !canArchive || archivingThreadIds.has(threadId))
      return;
    setArchivingThreadIds((current) => new Set(current).add(threadId));
    try {
      await request(selectedHost.id, "thread/archive", { threadId });
      setPinnedIds((current) => {
        if (!current.has(threadId)) return current;
        const next = new Set(current);
        next.delete(threadId);
        writePinnedThreadIds(next);
        return next;
      });
      await refreshThreads();
      if (pathname === `/thread/${threadId}`) {
        void navigate({ to: "/" });
      }
    } finally {
      setArchivingThreadIds((current) => {
        const next = new Set(current);
        next.delete(threadId);
        return next;
      });
    }
  }

  function toggleProject(projectId: string) {
    setExpandedProjectIds((current) => {
      const next = new Set(current);
      if (next.has(projectId)) next.delete(projectId);
      else next.add(projectId);
      return next;
    });
  }

  async function handleLogout() {
    await logout();
    await navigate({ to: "/login", replace: true });
  }

  return (
    <>
      <aside
        className={cn(
          "sidebar flex h-dvh w-[282px] min-w-[282px] shrink-0 flex-col border-r bg-card",
          "mobile:fixed mobile:top-0 mobile:left-0 mobile:z-40 mobile:-translate-x-[104%] mobile:shadow-xl mobile:transition-transform mobile:duration-200",
          sidebarOpen && "open mobile:translate-x-0"
        )}
      >
        <div className="sidebar-top flex flex-col gap-3 p-3">
          <div className="sidebar-brand flex items-center gap-2.5">
            <BrandMark className="size-8 text-xs" />
            <div className="flex min-w-0 flex-1 flex-col leading-tight">
              <strong className="text-sm font-semibold">GPT Remote</strong>
              <span className="text-xs text-muted-foreground">
                Codex 控制中心
              </span>
            </div>
            <Button
              variant="ghost"
              size="icon-sm"
              className="hidden mobile:inline-flex"
              onClick={closeSidebar}
              aria-label="关闭导航"
            >
              <X />
            </Button>
          </div>

          <Button
            variant="ghost"
            className="new-thread-button justify-start font-normal text-muted-foreground hover:text-foreground"
            onClick={() => {
              void navigate({ to: "/" });
              closeSidebar();
            }}
          >
            <SquarePen />
            <span className="flex-1 text-left">新建会话</span>
          </Button>

          <div className="search-box relative">
            <Search className="pointer-events-none absolute top-1/2 left-3 z-10 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
              className="[&_input]:ps-9"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="搜索会话"
            />
          </div>
        </div>

        <ScrollArea className="thread-catalog min-h-0 flex-1">
          {hosts.length === 0 ? (
            <SidebarEmpty icon={<Server />} title="还没有 Codex 主机">
              先启动本机助手，再用一次性配对码添加。
              <Button
                size="sm"
                variant="outline"
                className="mt-3"
                onClick={() => setShowEnroll(true)}
              >
                <Plus /> 添加主机
              </Button>
            </SidebarEmpty>
          ) : selectedHost?.status !== "online" ? (
            <SidebarEmpty
              icon={<Unplug />}
              title={`主机当前：${selectedHost ? statusLabel(selectedHost.status) : "离线"}`}
            >
              最近同步过的会话仍可查看，重新连接后可继续操作。
            </SidebarEmpty>
          ) : visibleProjects.length === 0 &&
            recentThreads.length === 0 &&
            pinnedThreads.length === 0 ? (
            <SidebarEmpty
              icon={<CircleDot />}
              title={query ? "没有匹配的会话" : "还没有会话"}
            >
              {query ? "换个关键词试试。" : "在右侧输入一条简短指令开始。"}
            </SidebarEmpty>
          ) : (
            <div className="sidebar-sections flex flex-col gap-2 px-2 pb-3">
              {pinnedThreads.length > 0 ? (
                <Collapsible open={showPinned} className="sidebar-section">
                  <SectionHeading
                    label="置顶"
                    open={showPinned}
                    onToggle={() => setPinnedExpanded((current) => !current)}
                  />
                  <CollapsiblePanel>
                    <div className="pinned-thread-list flex flex-col gap-0.5">
                      {pinnedThreads.map((thread) => (
                        <ThreadRow
                          key={thread.id}
                          thread={thread}
                          active={pathname === `/thread/${thread.id}`}
                          processing={runningThreadIds.has(thread.id)}
                          pinned
                          archiving={archivingThreadIds.has(thread.id)}
                          canArchive={canArchive}
                          onSelect={() => selectThread(thread.id)}
                          onTogglePin={() => togglePin(thread.id)}
                          onArchive={() => void archiveThread(thread.id)}
                        />
                      ))}
                    </div>
                  </CollapsiblePanel>
                </Collapsible>
              ) : null}

              <Collapsible open={showProjects} className="sidebar-section">
                <SectionHeading
                  label="项目"
                  open={showProjects}
                  onToggle={() => setProjectsExpanded((current) => !current)}
                >
                  {showProjects ? (
                    <div className="sidebar-section-actions flex items-center">
                      <Button
                        variant="ghost"
                        size="icon-xs"
                        aria-label="项目设置"
                        title="项目设置"
                      >
                        <SlidersHorizontal />
                      </Button>
                      <Button
                        variant="ghost"
                        size="icon-xs"
                        aria-label="添加项目"
                        title="添加项目"
                      >
                        <Plus />
                      </Button>
                    </div>
                  ) : null}
                </SectionHeading>
                <CollapsiblePanel>
                  <div className="project-list flex flex-col gap-0.5">
                    {visibleProjects.map((group) => {
                      const projectOpen = expandedProjectIds.has(group.id);
                      return (
                        <div className="project-item" key={group.id}>
                          <button
                            className="project-folder-row flex w-full items-center gap-1.5 rounded-md px-2 py-1.5 text-left text-sm hover:bg-accent"
                            type="button"
                            aria-expanded={projectOpen}
                            title={group.rootPath ?? group.name}
                            onClick={() => toggleProject(group.id)}
                          >
                            <ChevronRight
                              className={cn(
                                "size-3.5 shrink-0 text-muted-foreground transition-transform",
                                projectOpen && "rotate-90"
                              )}
                            />
                            <Folder className="project-folder size-4 shrink-0 text-muted-foreground" />
                            <span className="project-name min-w-0 flex-1 truncate">
                              {group.name}
                            </span>
                          </button>
                          {projectOpen ? (
                            <div className="project-child-list ml-4 flex flex-col gap-0.5 border-l pl-2">
                              {group.rows.length === 0 ? (
                                <div className="project-empty px-2 py-1.5 text-xs text-muted-foreground">
                                  还没有会话
                                </div>
                              ) : (
                                group.rows.map((thread) => (
                                  <ThreadRow
                                    key={thread.id}
                                    thread={thread}
                                    active={pathname === `/thread/${thread.id}`}
                                    processing={runningThreadIds.has(thread.id)}
                                    pinned={pinnedIds.has(thread.id)}
                                    archiving={archivingThreadIds.has(
                                      thread.id
                                    )}
                                    canArchive={canArchive}
                                    onSelect={() => selectThread(thread.id)}
                                    onTogglePin={() => togglePin(thread.id)}
                                    onArchive={() =>
                                      void archiveThread(thread.id)
                                    }
                                  />
                                ))
                              )}
                            </div>
                          ) : null}
                        </div>
                      );
                    })}
                  </div>
                </CollapsiblePanel>
              </Collapsible>

              <Collapsible open={showRecent} className="sidebar-section">
                <SectionHeading
                  label="最近"
                  open={showRecent}
                  onToggle={() => setRecentExpanded((current) => !current)}
                />
                <CollapsiblePanel>
                  <div className="recent-thread-list flex flex-col gap-0.5">
                    {recentThreads.length === 0 ? (
                      <div className="project-empty px-2 py-1.5 text-xs text-muted-foreground">
                        {query ? "没有匹配的最近会话" : "还没有最近会话"}
                      </div>
                    ) : (
                      recentThreads.map((thread) => (
                        <ThreadRow
                          key={thread.id}
                          thread={thread}
                          active={pathname === `/thread/${thread.id}`}
                          processing={runningThreadIds.has(thread.id)}
                          pinned={pinnedIds.has(thread.id)}
                          archiving={archivingThreadIds.has(thread.id)}
                          canArchive={canArchive}
                          onSelect={() => selectThread(thread.id)}
                          onTogglePin={() => togglePin(thread.id)}
                          onArchive={() => void archiveThread(thread.id)}
                        />
                      ))
                    )}
                  </div>
                </CollapsiblePanel>
              </Collapsible>
            </div>
          )}
        </ScrollArea>

        <div className="sidebar-footer flex flex-col gap-2 border-t p-3">
          <div className="connection-line flex items-center gap-2 text-xs text-muted-foreground">
            <StatusDot
              status={connectionState === "connected" ? "connected" : "offline"}
            />
            <span>
              {connectionState === "connected" ? "网关已连接" : "网关正在重连…"}
            </span>
          </div>
          <div className="footer-actions flex items-center justify-between">
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() => void handleLogout()}
              title="退出登录"
              aria-label="退出登录"
            >
              <LogOut />
            </Button>
            <Badge variant="outline" className="footer-hint">
              仅限局域网
            </Badge>
          </div>
        </div>
      </aside>
      <HostEnrollmentDialog
        open={showEnroll}
        onClose={() => setShowEnroll(false)}
      />
    </>
  );
}
