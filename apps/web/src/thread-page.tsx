import {
  isValidElement,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useNavigate, useParams } from "@tanstack/react-router";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import {
  AlertCircle,
  ArrowDown,
  ArrowLeft,
  Check,
  Copy,
  PanelRight,
  WifiOff,
} from "lucide-react";
import { useWorkspace } from "./workspace-context";
import { useGateway } from "./gateway-context";
import { buildTimeline, type TimelineEntry } from "./timeline";
import { groupThreadTimeline } from "./activity-groups";
import { ThreadActivityGroupView } from "./thread-activity-group";
import { Composer } from "./composer";
import { ApprovalCard } from "./approval-card";
import { ActivityPanel } from "./activity-panel";
import { BrandMark } from "./brand-mark";
import { isThreadNotFoundError, loadThread } from "./thread-loader";
import {
  ApprovalPolicyMenu,
  detectApprovalPreset,
  getApprovalPreset,
  type ApprovalPresetId,
} from "./approval-policy-menu";
import { ModelSettingsPopover } from "./model-settings-popover";
import { ViewTopbar } from "./view-topbar";
import {
  buildTurnInput,
  modelSupportsImages,
  useComposerAttachments,
} from "./attachments";
import { markdownUrlTransform, prepareMarkdownSource } from "./local-image";
import type { ThreadReadResponse, TurnStartResponse } from "./types";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Spinner } from "@/components/ui/spinner";
import { cn } from "@/lib/utils";

function extractCodeText(node: ReactNode): { language: string; code: string } {
  if (isValidElement<{ className?: string; children?: ReactNode }>(node)) {
    const className = node.props.className ?? "";
    const match = /language-([\w-]+)/.exec(className);
    const raw = node.props.children;
    const code = Array.isArray(raw)
      ? raw.join("")
      : typeof raw === "string"
        ? raw
        : "";
    return { language: match?.[1] ?? "", code: code.replace(/\n$/, "") };
  }
  return { language: "", code: typeof node === "string" ? node : "" };
}

function MarkdownCodeBlock({ children }: { children?: ReactNode }) {
  const [copied, setCopied] = useState(false);
  const { language, code } = extractCodeText(children);

  function copy() {
    if (!code || !navigator.clipboard) return;
    void navigator.clipboard.writeText(code).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    });
  }

  return (
    <div className="my-3 overflow-hidden rounded-lg border bg-muted/60">
      <div className="flex items-center justify-between border-b bg-muted/40 px-3 py-1.5 text-[11px] text-muted-foreground">
        <span className="font-mono">{language || "code"}</span>
        <button
          type="button"
          onClick={copy}
          className="inline-flex cursor-pointer items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
        >
          {copied ? (
            <Check className="size-3 text-success-foreground" />
          ) : (
            <Copy className="size-3" />
          )}
          <span>{copied ? "已复制" : "复制"}</span>
        </button>
      </div>
      <pre className="!my-0 !rounded-none !border-0 !bg-transparent">
        {children}
      </pre>
    </div>
  );
}

function Markdown({
  children,
  hostId,
  streaming = false,
}: {
  children: string;
  hostId: string | null;
  streaming?: boolean | undefined;
}) {
  return (
    <div className="markdown-body">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        urlTransform={(url, key) => markdownUrlTransform(hostId, url, key)}
        components={{
          pre: ({ children: preChildren }) => (
            <MarkdownCodeBlock>{preChildren}</MarkdownCodeBlock>
          ),
        }}
      >
        {prepareMarkdownSource(children)}
      </ReactMarkdown>
      {streaming ? <span className="stream-caret" aria-hidden="true" /> : null}
    </div>
  );
}

function AssistantAvatar({ className }: { className?: string }) {
  return (
    <BrandMark
      className={cn(
        "assistant-avatar size-7 rounded-lg text-[10px]",
        className
      )}
    />
  );
}

function TimelineEntryView({
  entry,
  hostId,
}: {
  entry: TimelineEntry;
  hostId: string | null;
}) {
  if (entry.kind === "user") {
    return (
      <div className="message-row user-row timeline-enter mb-5 flex justify-end">
        <div className="user-message max-w-[78%] rounded-2xl rounded-br-md bg-secondary px-4 py-2.5 phone:max-w-[88%]">
          <Markdown hostId={hostId}>{entry.text}</Markdown>
        </div>
      </div>
    );
  }
  if (entry.kind === "assistant") {
    return (
      <div className="message-row assistant-row timeline-enter mb-6 grid grid-cols-[28px_minmax(0,1fr)] gap-3 phone:grid-cols-[24px_minmax(0,1fr)] phone:gap-2.5">
        <AssistantAvatar />
        <div className="assistant-message min-w-0 pt-0.5">
          <Markdown hostId={hostId} streaming={entry.streaming}>
            {entry.text}
          </Markdown>
        </div>
      </div>
    );
  }
  if (entry.kind === "plan") {
    return (
      <article className="plan-card timeline-enter mb-5 rounded-xl border bg-card p-4">
        <div className="mb-2 flex items-center justify-between gap-2">
          <span
            className={cn(
              "text-xs font-medium text-muted-foreground",
              entry.streaming && "text-shimmer"
            )}
          >
            {entry.streaming ? "正在制定计划…" : "计划"}
          </span>
        </div>
        <Markdown hostId={hostId} streaming={entry.streaming}>
          {entry.text}
        </Markdown>
      </article>
    );
  }
  return (
    <Alert variant="info" className="notice-card timeline-enter mb-4">
      <AlertCircle />
      <AlertDescription>{entry.text}</AlertDescription>
    </Alert>
  );
}

export function ThreadPage() {
  const { threadId } = useParams({ strict: false }) as { threadId: string };
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const {
    selectedHost,
    selectedHostId,
    models,
    projects,
    openSidebar,
    refreshThreads,
  } = useWorkspace();
  const {
    request,
    notifications,
    serverRequests,
    leases,
    respondToServerRequest,
    connectionState,
  } = useGateway();
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [activityOpen, setActivityOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [draftModel, setDraftModel] = useState("");
  const [draftEffort, setDraftEffort] = useState("high");
  const [approvalPreset, setApprovalPreset] =
    useState<ApprovalPresetId>("custom");
  const scrollRef = useRef<HTMLDivElement>(null);
  const bottomRef = useRef<HTMLDivElement>(null);
  const trackedTurnId = useRef<string | null>(null);
  const [autoFollow, setAutoFollow] = useState(true);
  const [turnElapsed, setTurnElapsed] = useState(0);

  const online =
    selectedHost?.status === "online" && connectionState === "connected";
  const lastCompletedSeq = useRef<number>(-1);
  const threadQuery = useQuery({
    queryKey: ["thread", selectedHostId, threadId],
    queryFn: async () => loadThread(request, selectedHostId!, threadId),
    enabled: Boolean(selectedHostId && online),
    refetchInterval: (query) =>
      query.state.data?.externalWriter ? 2_500 : 15_000,
    retry: false,
  });
  const thread = threadQuery.data?.thread;
  const threadEvents = useMemo(
    () =>
      notifications.filter(
        (event) =>
          event.hostId === selectedHostId &&
          (event.params.threadId === threadId || !event.params.threadId)
      ),
    [notifications, selectedHostId, threadId]
  );
  const timeline = useMemo(
    () => buildTimeline(thread, threadEvents),
    [thread, threadEvents]
  );
  const timelineItems = useMemo(
    () => groupThreadTimeline(timeline.entries, timeline.runningTurnId),
    [timeline.entries, timeline.runningTurnId]
  );

  const selectedModel =
    models.find((model) => model.id === (draftModel || thread?.model)) ??
    models[0];
  const effortOptions = selectedModel?.supportedReasoningEfforts ?? [];
  const project = projects.find((item) => item.id === thread?.projectId);
  const title = thread?.name || thread?.preview?.split("\n")[0] || "会话";
  const lease = selectedHostId
    ? leases[`${selectedHostId}:${threadId}`]
    : undefined;
  const blockedByOther = Boolean(
    lease && !lease.mine && lease.staleAt > Date.now()
  );
  const externalWriter = Boolean(threadQuery.data?.externalWriter);
  const readOnly = blockedByOther || externalWriter;
  const running = Boolean(timeline.runningTurnId);
  const allowImages = modelSupportsImages(selectedModel);
  const { attachments, addFiles, removeAttachment, clearAttachments } =
    useComposerAttachments({
      hostId: selectedHostId,
      allowImages,
      onError: setError,
    });

  const relatedApprovals = serverRequests.filter((approval) => {
    if (approval.hostId !== selectedHostId) return false;
    const approvalThread =
      approval.params.threadId ?? approval.params.conversationId;
    return approvalThread === threadId || approvalThread === undefined;
  });

  useEffect(() => {
    const key = `gpt-remote:pending-turn:${threadId}`;
    const pending = sessionStorage.getItem(key);
    if (!pending) return;
    trackedTurnId.current = pending;
    sessionStorage.removeItem(key);
  }, [threadId]);

  useEffect(() => {
    const turnId = trackedTurnId.current;
    if (!turnId || !thread || !selectedHostId) return;
    const turn = thread.turns?.find((candidate) => candidate.id === turnId);
    if (!turn || !["completed", "failed", "interrupted"].includes(turn.status))
      return;
    trackedTurnId.current = null;
    window.dispatchEvent(
      new CustomEvent("gpt-remote:turn-finished", {
        detail: {
          hostId: selectedHostId,
          threadId,
          turnId,
          status: turn.status,
        },
      })
    );
  }, [selectedHostId, thread, threadId]);
  useEffect(() => {
    if (!thread) return;
    setDraftModel(thread.model ?? models[0]?.id ?? "");
    setDraftEffort(thread.reasoningEffort ?? "high");
    if (
      threadQuery.data?.approvalPolicy !== undefined ||
      threadQuery.data?.sandbox
    ) {
      setApprovalPreset(
        detectApprovalPreset({
          approvalPolicy: threadQuery.data.approvalPolicy,
          approvalsReviewer: threadQuery.data.approvalsReviewer,
          sandbox: threadQuery.data.sandbox,
        })
      );
    }
    document.title = `${thread.name || thread.preview || "会话"} · GPT Remote`;
  }, [
    models,
    thread,
    threadQuery.data?.approvalPolicy,
    threadQuery.data?.approvalsReviewer,
    threadQuery.data?.sandbox,
  ]);

  useEffect(() => {
    const latestSettings = [...threadEvents]
      .reverse()
      .find((event) => event.method === "thread/settings/updated");
    const settings = latestSettings?.params.threadSettings;
    if (!settings || typeof settings !== "object") return;
    const record = settings as {
      approvalPolicy?: unknown;
      approvalsReviewer?: string;
      sandboxPolicy?: { type?: string };
    };
    setApprovalPreset(
      detectApprovalPreset({
        approvalPolicy: record.approvalPolicy,
        approvalsReviewer: record.approvalsReviewer,
        sandbox: record.sandboxPolicy,
      })
    );
  }, [threadEvents]);

  useEffect(() => {
    if (!selectedHostId) return;
    const latestCompleted = [...threadEvents]
      .reverse()
      .find((event) => event.method === "turn/completed");
    if (latestCompleted && latestCompleted.seq > lastCompletedSeq.current) {
      lastCompletedSeq.current = latestCompleted.seq;
      void queryClient.invalidateQueries({
        queryKey: ["thread", selectedHostId, threadId],
      });
    }
  }, [queryClient, selectedHostId, threadEvents, threadId]);

  useEffect(() => {
    if (!running) {
      setTurnElapsed(0);
      return;
    }
    const base = timeline.runningTurnStartedAt ?? Date.now();
    const update = () =>
      setTurnElapsed(Math.max(0, Math.floor((Date.now() - base) / 1000)));
    update();
    const timer = window.setInterval(update, 1000);
    return () => window.clearInterval(timer);
  }, [running, timeline.runningTurnStartedAt]);

  useEffect(() => {
    if (!autoFollow) return;
    bottomRef.current?.scrollIntoView({ block: "end" });
  }, [
    autoFollow,
    timeline.entries.length,
    timeline.entries.at(-1)?.text,
    relatedApprovals.length,
  ]);

  function handleThreadScroll() {
    const el = scrollRef.current;
    if (!el) return;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    setAutoFollow(distanceFromBottom < 96);
  }

  function scrollToBottom() {
    setAutoFollow(true);
    bottomRef.current?.scrollIntoView({ behavior: "smooth", block: "end" });
  }

  if (!selectedHost) {
    return (
      <div className="view centered-state flex h-full items-center justify-center p-6">
        <Empty>
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <WifiOff />
            </EmptyMedia>
            <EmptyTitle>还没有选择主机</EmptyTitle>
            <EmptyDescription>
              打开左侧栏并选择一个 Codex 主机。
            </EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button variant="outline" onClick={openSidebar}>
              打开主机列表
            </Button>
          </EmptyContent>
        </Empty>
      </div>
    );
  }

  if (!online) {
    const incompatible = selectedHost.status === "incompatible";
    const reconnecting = selectedHost.status === "online";
    const heading = incompatible
      ? `${selectedHost.name} 版本不兼容`
      : reconnecting
        ? "网关正在重连"
        : `${selectedHost.name} 当前离线`;
    const copy = incompatible
      ? "请更新 GPT Remote 本机助手。当前主机缺少所需的 Codex 引擎连接能力。"
      : reconnecting
        ? "网关正在重连，连接恢复后会话内容会自动回来。"
        : "最近一次会话摘要仍可查看，但发送消息和继续对话需要本机助手在线。";
    return (
      <div className="view flex h-full flex-col">
        <ViewTopbar
          onOpenNavigation={openSidebar}
          left={
            <>
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={() => void navigate({ to: "/" })}
                aria-label="返回"
              >
                <ArrowLeft />
              </Button>
              <span className="topbar-title truncate text-sm font-medium">
                {title}
              </span>
            </>
          }
          right={
            <Badge
              variant={incompatible ? "error" : "warning"}
              className={`connection-pill ${incompatible ? "incompatible" : "offline"}`}
            >
              {incompatible
                ? "版本不兼容"
                : reconnecting
                  ? "正在重连"
                  : "主机离线"}
            </Badge>
          }
        />
        <div className="centered-state flex flex-1 items-center justify-center p-6">
          <Empty>
            <EmptyHeader>
              <EmptyMedia variant="icon">
                {incompatible ? <AlertCircle /> : <WifiOff />}
              </EmptyMedia>
              <EmptyTitle>{heading}</EmptyTitle>
              <EmptyDescription>{copy}</EmptyDescription>
            </EmptyHeader>
          </Empty>
        </div>
      </div>
    );
  }

  async function send() {
    if (!selectedHostId || readOnly) return;
    const input = buildTurnInput(text, attachments);
    if (input.length === 0) return;
    setAutoFollow(true);
    setSending(true);
    setError(null);
    try {
      const runTurn = async () => {
        if (running) {
          if (!timeline.runningTurnId)
            throw new Error("当前轮次还没有准备好。");
          await request(selectedHostId, "turn/steer", {
            threadId,
            expectedTurnId: timeline.runningTurnId,
            input,
          });
          return;
        }
        const startedTurn = (await request(selectedHostId, "turn/start", {
          threadId,
          input,
          ...(selectedModel ? { model: selectedModel.id } : {}),
          effort: draftEffort,
          ...getApprovalPreset(approvalPreset).turnParams,
        })) as TurnStartResponse;
        trackedTurnId.current = startedTurn.turn.id;
      };

      try {
        await runTurn();
      } catch (cause) {
        if (!isThreadNotFoundError(cause)) throw cause;
        const reloaded = await loadThread(request, selectedHostId, threadId);
        queryClient.setQueryData(
          ["thread", selectedHostId, threadId],
          reloaded
        );
        if (reloaded.externalWriter) return;
        await runTurn();
      }
      setText("");
      clearAttachments();
      await refreshThreads();
      await queryClient.invalidateQueries({
        queryKey: ["thread", selectedHostId, threadId],
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "消息发送失败");
    } finally {
      setSending(false);
    }
  }

  async function stop() {
    if (!selectedHostId || !timeline.runningTurnId || readOnly) return;
    try {
      await request(selectedHostId, "turn/interrupt", {
        threadId,
        turnId: timeline.runningTurnId,
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "停止本轮失败");
    }
  }

  async function applySettings() {
    if (!selectedHostId || readOnly) return;
    setError(null);
    try {
      await request(selectedHostId, "thread/settings/update", {
        threadId,
        model: draftModel || null,
        effort: draftEffort,
      });
      setSettingsOpen(false);
      await queryClient.invalidateQueries({
        queryKey: ["thread", selectedHostId, threadId],
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "设置保存失败");
    }
  }

  return (
    <div className="view thread-view flex h-full min-h-0 flex-col">
      <ViewTopbar
        onOpenNavigation={openSidebar}
        left={
          <>
            <Button
              variant="ghost"
              size="icon-sm"
              className="back-button"
              onClick={() => void navigate({ to: "/" })}
              aria-label="新建会话"
            >
              <ArrowLeft />
            </Button>
            <div className="thread-heading flex min-w-0 flex-col leading-tight">
              <span className="thread-title truncate text-sm font-medium phone:max-w-[44vw]">
                {title}
              </span>
              <span className="thread-subtitle truncate text-xs text-muted-foreground phone:hidden">
                {project?.name ?? thread?.cwd ?? selectedHost.name}
              </span>
            </div>
          </>
        }
        right={
          <Button
            variant={activityOpen ? "secondary" : "ghost"}
            size="icon-sm"
            className={cn("activity-toggle", activityOpen && "active")}
            onClick={() => setActivityOpen((open) => !open)}
            aria-label="切换活动面板"
            aria-pressed={activityOpen}
          >
            <PanelRight />
          </Button>
        }
      />

      <div
        className={cn(
          "thread-layout flex min-h-0 flex-1",
          activityOpen && "with-activity"
        )}
      >
        <section className="thread-main relative flex min-w-0 flex-1 flex-col">
          <div
            ref={scrollRef}
            onScroll={handleThreadScroll}
            className="thread-scroll min-h-0 flex-1 overflow-y-auto"
          >
            <div className="thread-content mx-auto w-[min(820px,calc(100%-48px))] pt-6 pb-8 phone:w-[calc(100%-26px)]">
              {threadQuery.isLoading ? (
                <div className="inline-loading flex items-center gap-2 text-sm text-muted-foreground">
                  <Spinner /> 正在加载会话…
                </div>
              ) : null}
              {threadQuery.error ? (
                <Alert variant="error" className="form-error mb-4">
                  <AlertDescription>
                    {threadQuery.error.message}
                  </AlertDescription>
                </Alert>
              ) : null}
              {!threadQuery.isLoading && timeline.entries.length === 0 ? (
                <Empty className="thread-empty py-16">
                  <EmptyHeader>
                    <EmptyMedia>
                      <BrandMark className="size-12 text-lg" />
                    </EmptyMedia>
                    <EmptyTitle>会话已就绪</EmptyTitle>
                    <EmptyDescription>
                      可以让 Codex 检查、修改、测试或解释这个项目。
                    </EmptyDescription>
                  </EmptyHeader>
                </Empty>
              ) : null}
              {timelineItems.map((item) =>
                item.kind === "activity" ? (
                  <ThreadActivityGroupView
                    group={item.group}
                    key={item.group.id}
                  />
                ) : (
                  <TimelineEntryView
                    entry={item.entry}
                    hostId={selectedHostId}
                    key={item.entry.id}
                  />
                )
              )}
              {relatedApprovals.map((approval) => (
                <div className="mb-5" key={approval.id}>
                  <ApprovalCard
                    request={approval}
                    onRespond={(result, responseError) => {
                      respondToServerRequest(
                        approval.hostId,
                        approval.id,
                        result,
                        responseError
                      );
                    }}
                  />
                </div>
              ))}
              {running && !relatedApprovals.length ? (
                <div className="typing-row timeline-enter flex items-center gap-3">
                  <AssistantAvatar />
                  <div className="flex items-center gap-2 text-xs text-muted-foreground">
                    <span
                      className="typing-dots inline-flex gap-1"
                      aria-label="Codex 正在思考"
                    >
                      {[0, 1, 2].map((index) => (
                        <i
                          key={index}
                          className="size-1.5 rounded-full bg-muted-foreground"
                          style={{
                            animation: "typing-dot 1.2s infinite",
                            animationDelay: `${index * 0.15}s`,
                          }}
                        />
                      ))}
                    </span>
                    <span className="text-shimmer">正在处理…</span>
                    {turnElapsed > 0 ? (
                      <span className="tabular-nums text-[11px] opacity-80">
                        {turnElapsed}s
                      </span>
                    ) : null}
                  </div>
                </div>
              ) : null}
              <div ref={bottomRef} />
            </div>
          </div>

          {!autoFollow ? (
            <div className="pointer-events-none absolute inset-x-0 bottom-28 z-10 flex justify-center">
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={scrollToBottom}
                className="pointer-events-auto rounded-full bg-background/95 shadow-md backdrop-blur"
              >
                <ArrowDown className="size-3.5" />
                <span>回到底部</span>
              </Button>
            </div>
          ) : null}

          <div className="thread-composer-wrap mx-auto flex w-[min(820px,calc(100%-48px))] flex-col gap-2 pb-4 phone:w-[calc(100%-20px)] phone:pb-[calc(8px+env(safe-area-inset-bottom))]">
            {blockedByOther ? (
              <Alert variant="warning" className="lease-banner">
                <AlertCircle />
                <AlertDescription>
                  {lease?.deviceLabel ?? "另一台设备"}{" "}
                  正在操作此会话，你仍然可以查看。
                </AlertDescription>
              </Alert>
            ) : externalWriter ? (
              <Alert
                variant="warning"
                className="lease-banner external-writer-banner"
              >
                <AlertCircle />
                <AlertDescription>
                  此会话正在其他 Codex
                  客户端中打开，当前为只读模式，你仍然可以查看。
                </AlertDescription>
              </Alert>
            ) : null}
            {error ? (
              <Alert variant="error" className="form-error compact-error">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <Composer
              value={text}
              onChange={setText}
              onSubmit={() => void send()}
              onStop={running ? () => void stop() : undefined}
              running={running}
              sending={sending}
              disabled={readOnly}
              attachmentsDisabled={readOnly}
              attachments={attachments}
              onAddFiles={addFiles}
              onRemoveAttachment={removeAttachment}
              imageAttachmentsDisabled={!allowImages}
              placeholder={running ? "引导当前轮次…" : "和 Codex 一起工作"}
              footer={
                <ApprovalPolicyMenu
                  value={approvalPreset}
                  onChange={setApprovalPreset}
                  disabled={readOnly}
                />
              }
              rightMeta={
                <ModelSettingsPopover
                  open={settingsOpen}
                  onOpenChange={setSettingsOpen}
                  models={models}
                  modelId={draftModel}
                  modelLabel={
                    selectedModel?.displayName ?? thread?.model ?? "Codex"
                  }
                  effort={draftEffort}
                  efforts={effortOptions.map(
                    (option) => option.reasoningEffort
                  )}
                  disabled={readOnly}
                  onModelChange={(value) => {
                    const next = models.find((model) => model.id === value);
                    setDraftModel(value);
                    if (next)
                      setDraftEffort(next.defaultReasoningEffort || "high");
                  }}
                  onEffortChange={setDraftEffort}
                  onApply={() => void applySettings()}
                />
              }
            />
          </div>
        </section>

        <ActivityPanel
          entries={timeline.entries}
          open={activityOpen}
          onClose={() => setActivityOpen(false)}
        />
      </div>
    </div>
  );
}
