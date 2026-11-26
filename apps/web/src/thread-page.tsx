import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate, useParams } from "@tanstack/react-router";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import {
  AlertCircle,
  ArrowLeft,
  ChevronDown,
  Cpu,
  LoaderCircle,
  Menu,
  PanelRight,
  Settings2,
  Sparkles,
  WifiOff,
  X,
} from "lucide-react";
import { useWorkspace } from "./workspace-context";
import { useGateway } from "./gateway-context";
import { buildTimeline, type TimelineEntry } from "./timeline";
import { Composer } from "./composer";
import { ApprovalCard } from "./approval-card";
import { ActivityPanel } from "./activity-panel";
import type { ThreadReadResponse, TurnStartResponse } from "./types";

function Markdown({ children }: { children: string }) {
  return (
    <div className="markdown-body">
      <ReactMarkdown remarkPlugins={[remarkGfm]}>{children}</ReactMarkdown>
    </div>
  );
}

function statusClass(status: string | undefined): string {
  return status ? status.toLowerCase().replace(/[^a-z0-9_-]/g, "-") : "";
}

function TimelineEntryView({ entry }: { entry: TimelineEntry }) {
  if (entry.kind === "user") {
    return (
      <div className="message-row user-row">
        <div className="user-message"><Markdown>{entry.text}</Markdown></div>
      </div>
    );
  }
  if (entry.kind === "assistant") {
    return (
      <div className="message-row assistant-row">
        <div className="assistant-avatar">›_</div>
        <div className="assistant-message"><Markdown>{entry.text}</Markdown></div>
      </div>
    );
  }
  if (entry.kind === "reasoning") {
    return (
      <details className="reasoning-card">
        <summary><Sparkles size={15} /> <span>{entry.title ?? "Reasoning"}</span><ChevronDown size={14} /></summary>
        <div className="reasoning-content">{entry.text || "Reasoning in progress…"}</div>
      </details>
    );
  }
  if (entry.kind === "plan") {
    return (
      <article className="plan-card">
        <span className="eyebrow">Plan</span>
        <pre>{entry.text}</pre>
      </article>
    );
  }
  if (entry.kind === "command") {
    return (
      <details className={`tool-card command-card ${statusClass(entry.status)}`} open={!entry.output}>
        <summary>
          <span className="tool-command">$ {entry.text}</span>
          {entry.status ? <span className={`status-pill ${statusClass(entry.status)}`}>{entry.status}</span> : null}
          <ChevronDown size={15} />
        </summary>
        {entry.output ? <pre className="terminal-output">{entry.output}</pre> : <div className="tool-waiting">Waiting for output…</div>}
      </details>
    );
  }
  if (entry.kind === "file") {
    return (
      <details className="tool-card file-card">
        <summary><span className="tool-command">{entry.text || "File changes"}</span><ChevronDown size={15} /></summary>
        {entry.details ? <pre className="code-output">{entry.details}</pre> : null}
      </details>
    );
  }
  if (entry.kind === "tool") {
    return (
      <details className="tool-card tool-call-card">
        <summary><span className="tool-command">{entry.text}</span>{entry.status ? <span className={`status-pill ${statusClass(entry.status)}`}>{entry.status}</span> : null}<ChevronDown size={15} /></summary>
      </details>
    );
  }
  return (
    <div className="notice-card"><AlertCircle size={16} /><span>{entry.text}</span></div>
  );
}

export function ThreadPage() {
  const { threadId } = useParams({ strict: false }) as { threadId: string };
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { selectedHost, selectedHostId, models, projects, openSidebar, refreshThreads } = useWorkspace();
  const { request, notifications, serverRequests, leases, respondToServerRequest, connectionState } = useGateway();
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [activityOpen, setActivityOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [draftModel, setDraftModel] = useState("");
  const [draftEffort, setDraftEffort] = useState("high");
  const bottomRef = useRef<HTMLDivElement>(null);
  const trackedTurnId = useRef<string | null>(null);

  const online = selectedHost?.status === "online" && connectionState === "connected";
  const threadQuery = useQuery({
    queryKey: ["thread", selectedHostId, threadId],
    queryFn: async () => (await request(selectedHostId!, "thread/read", { threadId, includeTurns: true })) as ThreadReadResponse,
    enabled: Boolean(selectedHostId && online),
    retry: false,
  });
  const thread = threadQuery.data?.thread;
  const threadEvents = useMemo(
    () => notifications.filter((event) => event.hostId === selectedHostId && (event.params.threadId === threadId || !event.params.threadId)),
    [notifications, selectedHostId, threadId],
  );
  const timeline = useMemo(() => buildTimeline(thread, threadEvents), [thread, threadEvents]);

  const selectedModel = models.find((model) => model.id === (draftModel || thread?.model)) ?? models[0];
  const effortOptions = selectedModel?.supportedReasoningEfforts ?? [];
  const project = projects.find((item) => item.id === thread?.projectId);
  const title = thread?.name || thread?.preview?.split("\n")[0] || "Thread";
  const lease = selectedHostId ? leases[`${selectedHostId}:${threadId}`] : undefined;
  const blockedByOther = Boolean(lease && !lease.mine && lease.staleAt > Date.now());
  const running = Boolean(timeline.runningTurnId);

  const relatedApprovals = serverRequests.filter((approval) => {
    if (approval.hostId !== selectedHostId) return false;
    const approvalThread = approval.params.threadId ?? approval.params.conversationId;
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
    if (!turn || !["completed", "failed", "interrupted"].includes(turn.status)) return;
    trackedTurnId.current = null;
    window.dispatchEvent(new CustomEvent("gpt-remote:turn-finished", {
      detail: { hostId: selectedHostId, threadId, turnId, status: turn.status },
    }));
  }, [selectedHostId, thread, threadId]);
  useEffect(() => {
    if (!thread) return;
    setDraftModel(thread.model ?? models[0]?.id ?? "");
    setDraftEffort(thread.reasoningEffort ?? "high");
    document.title = `${thread.name || thread.preview || "Thread"} · GPT Remote`;
  }, [models, thread]);

  useEffect(() => {
    if (!selectedHostId) return;
    const justCompleted = threadEvents.some((event) => event.method === "turn/completed");
    if (justCompleted) {
      void queryClient.invalidateQueries({ queryKey: ["thread", selectedHostId, threadId] });
    }
  }, [queryClient, selectedHostId, threadEvents, threadId]);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ block: "end" });
  }, [timeline.entries.length, timeline.entries.at(-1)?.text, relatedApprovals.length]);

  if (!selectedHost) {
    return (
      <div className="view centered-state">
        <div className="empty-icon"><WifiOff size={24} /></div>
        <h2>No Host selected</h2>
        <p>Open the sidebar and choose a Codex Host.</p>
        <button className="button secondary" onClick={openSidebar}>Open Hosts</button>
      </div>
    );
  }

  if (!online) {
    const incompatible = selectedHost.status === "incompatible";
    const reconnecting = selectedHost.status === "online";
    const heading = incompatible
      ? `${selectedHost.name} is incompatible`
      : reconnecting
        ? "Gateway reconnecting"
        : `${selectedHost.name} is offline`;
    const copy = incompatible
      ? "Update the GPT Remote Host Agent. This Host does not advertise the required app-server relay capabilities."
      : reconnecting
        ? "The Gateway connection is reconnecting. Thread content will return automatically when it is ready."
        : "The last thread summary is still listed, but message content and new turns require the Host Agent.";
    return (
      <div className="view">
        <header className="view-topbar">
          <div className="topbar-left">
            <button className="icon-button mobile-only" onClick={openSidebar} aria-label="Open navigation"><Menu size={20} /></button>
            <button className="icon-button" onClick={() => void navigate({ to: "/" })} aria-label="Back"><ArrowLeft size={19} /></button>
            <span className="topbar-title">{title}</span>
          </div>
          <span className={`connection-pill ${incompatible ? "incompatible" : "offline"}`}>{incompatible ? "Incompatible" : reconnecting ? "Reconnecting" : "Host offline"}</span>
        </header>
        <div className="centered-state">
          <div className="empty-icon">{incompatible ? <AlertCircle size={24} /> : <WifiOff size={24} />}</div>
          <h2>{heading}</h2>
          <p>{copy}</p>
        </div>
      </div>
    );
  }

  async function send() {
    if (!selectedHostId || !text.trim() || blockedByOther) return;
    setSending(true);
    setError(null);
    try {
      const input = [{ type: "text", text: text.trim(), text_elements: [] }];
      if (running) {
        if (!timeline.runningTurnId) throw new Error("The active turn is not available yet.");
        await request(selectedHostId, "turn/steer", {
          threadId,
          expectedTurnId: timeline.runningTurnId,
          input,
        });
      } else {
        const startedTurn = (await request(selectedHostId, "turn/start", {
          threadId,
          input,
          ...(selectedModel ? { model: selectedModel.id } : {}),
          effort: draftEffort,
        })) as TurnStartResponse;
        trackedTurnId.current = startedTurn.turn.id;
      }
      setText("");
      await refreshThreads();
      await queryClient.invalidateQueries({ queryKey: ["thread", selectedHostId, threadId] });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not send the message");
    } finally {
      setSending(false);
    }
  }

  async function stop() {
    if (!selectedHostId || !timeline.runningTurnId) return;
    try {
      await request(selectedHostId, "turn/interrupt", { threadId, turnId: timeline.runningTurnId });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not stop the turn");
    }
  }

  async function applySettings() {
    if (!selectedHostId) return;
    setError(null);
    try {
      await request(selectedHostId, "thread/settings/update", {
        threadId,
        model: draftModel || null,
        effort: draftEffort,
      });
      setSettingsOpen(false);
      await queryClient.invalidateQueries({ queryKey: ["thread", selectedHostId, threadId] });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not update settings");
    }
  }

  return (
    <div className="view thread-view">
      <header className="view-topbar">
        <div className="topbar-left">
          <button className="icon-button mobile-only" onClick={openSidebar} aria-label="Open navigation"><Menu size={20} /></button>
          <button className="icon-button back-button" onClick={() => void navigate({ to: "/" })} aria-label="New thread"><ArrowLeft size={19} /></button>
          <div className="thread-heading">
            <span className="thread-title">{title}</span>
            <span className="thread-subtitle">{project?.name ?? thread?.cwd ?? selectedHost.name}</span>
          </div>
        </div>
        <div className="topbar-right">
          <div className="settings-wrap">
            <button className="model-pill" onClick={() => setSettingsOpen((open) => !open)}>
              <Cpu size={14} /> <span>{selectedModel?.displayName ?? thread?.model ?? "Model"}</span>
              <span className="model-effort">{draftEffort}</span>
              <ChevronDown size={13} />
            </button>
            {settingsOpen ? (
              <div className="settings-popover">
                <div className="settings-popover-head"><strong>Run settings</strong><button className="icon-button" onClick={() => setSettingsOpen(false)} aria-label="Close settings"><X size={15} /></button></div>
                <label className="field compact-field"><span>Model</span>
                  <select className="text-input" value={draftModel} onChange={(event) => {
                    const next = models.find((model) => model.id === event.target.value);
                    setDraftModel(event.target.value);
                    if (next) setDraftEffort(next.defaultReasoningEffort || "high");
                  }}>
                    {models.map((model) => <option key={model.id} value={model.id}>{model.displayName}</option>)}
                  </select>
                </label>
                <label className="field compact-field"><span>Reasoning</span>
                  <select className="text-input" value={draftEffort} onChange={(event) => setDraftEffort(event.target.value)}>
                    {effortOptions.map((option) => <option key={option.reasoningEffort} value={option.reasoningEffort}>{option.reasoningEffort}</option>)}
                  </select>
                </label>
                <div className="settings-readonly"><Settings2 size={14} /> Sandbox and approval policy are controlled by the Host.</div>
                <button className="button primary wide" onClick={() => void applySettings()}>Apply</button>
              </div>
            ) : null}
          </div>
          <button className={`icon-button activity-toggle ${activityOpen ? "active" : ""}`} onClick={() => setActivityOpen((open) => !open)} aria-label="Toggle activity panel"><PanelRight size={19} /></button>
        </div>
      </header>

      <div className={`thread-layout ${activityOpen ? "with-activity" : ""}`}>
        <section className="thread-main">
          <div className="thread-scroll">
            <div className="thread-content">
              {threadQuery.isLoading ? <div className="inline-loading"><LoaderCircle className="spin" size={18} /> Loading thread…</div> : null}
              {threadQuery.error ? <div className="form-error">{threadQuery.error.message}</div> : null}
              {!threadQuery.isLoading && timeline.entries.length === 0 ? (
                <div className="thread-empty"><span className="thread-empty-mark">›_</span><h2>Thread ready</h2><p>Ask Codex to inspect, change, test, or explain something in this project.</p></div>
              ) : null}
              {timeline.entries.map((entry) => <TimelineEntryView entry={entry} key={entry.id} />)}
              {relatedApprovals.map((approval) => (
                <ApprovalCard
                  key={approval.id}
                  request={approval}
                  onRespond={(result, responseError) => {
                    respondToServerRequest(approval.hostId, approval.id, result, responseError);
                  }}
                />
              ))}
              {running && !relatedApprovals.length ? <div className="typing-row"><span className="assistant-avatar">›_</span><span className="typing-dots"><i /><i /><i /></span></div> : null}
              <div ref={bottomRef} />
            </div>
          </div>

          <div className="thread-composer-wrap">
            {blockedByOther ? (
              <div className="lease-banner"><AlertCircle size={16} /><span>{lease?.deviceLabel ?? "Another device"} is driving this thread. You can still review it.</span></div>
            ) : null}
            {error ? <div className="form-error compact-error">{error}</div> : null}
            <Composer
              value={text}
              onChange={setText}
              onSubmit={() => void send()}
              onStop={running ? () => void stop() : undefined}
              running={running}
              sending={sending}
              disabled={blockedByOther}
              placeholder={running ? "Steer the active turn…" : "Message Codex…"}
            />
            <div className="composer-footnote">
              <span>{running ? "Sending now will steer the active turn" : `${selectedModel?.displayName ?? "Codex"} · ${draftEffort}`}</span>
              <span>{thread?.cwd}</span>
            </div>
          </div>
        </section>

        <ActivityPanel entries={timeline.entries} open={activityOpen} onClose={() => setActivityOpen(false)} />
      </div>
    </div>
  );
}

