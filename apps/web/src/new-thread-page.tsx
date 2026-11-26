import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import { AlertCircle, ChevronDown, Cpu, Folder, LoaderCircle, Menu, Sparkles } from "lucide-react";
import { useWorkspace } from "./workspace-context";
import { useGateway } from "./gateway-context";
import { Composer } from "./composer";
import type { ThreadStartResponse, TurnStartResponse } from "./types";

const suggestions = [
  "Inspect the latest changes and find regressions",
  "Fix the failing tests and explain the root cause",
  "Review this project and propose the next useful improvement",
];

export function NewThreadPage() {
  const { selectedHost, selectedHostId, projects, models, projectsLoading, modelsLoading, projectsError, refreshThreads, openSidebar } = useWorkspace();
  const { request, connectionState } = useGateway();
  const navigate = useNavigate();
  const [projectId, setProjectId] = useState("");
  const [modelId, setModelId] = useState("");
  const [effort, setEffort] = useState("high");
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const selectedProject = useMemo(() => projects.find((project) => project.id === projectId) ?? projects[0], [projectId, projects]);
  const selectedModel = useMemo(() => models.find((model) => model.id === modelId) ?? models.find((model) => model.isDefault) ?? models[0], [modelId, models]);

  useEffect(() => {
    if (!selectedProject && projects[0]) setProjectId(projects[0].id);
    else if (selectedProject && selectedProject.id !== projectId) setProjectId(selectedProject.id);
  }, [projectId, projects, selectedProject]);

  useEffect(() => {
    if (!selectedModel && models[0]) {
      setModelId(models[0].id);
      setEffort(models[0].defaultReasoningEffort || "high");
    } else if (selectedModel && selectedModel.id !== modelId) {
      setModelId(selectedModel.id);
      setEffort(selectedModel.defaultReasoningEffort || "high");
    }
  }, [modelId, models, selectedModel]);

  const hostReady = Boolean(selectedHost && selectedHost.status === "online" && connectionState === "connected");
  const canSend = hostReady && Boolean(selectedProject) && Boolean(selectedModel) && text.trim().length > 0 && !sending;

  async function send() {
    if (!canSend || !selectedHostId || !selectedProject || !selectedModel) return;
    setSending(true);
    setError(null);
    try {
      const cwd = selectedProject.roots[0]?.path;
      if (!cwd) throw new Error("The selected project has no local path.");
      const started = (await request(selectedHostId, "thread/start", {
        cwd,
        projectId: selectedProject.id,
        model: selectedModel.id,
      })) as ThreadStartResponse;
      const threadId = started.thread.id;
      const startedTurn = (await request(selectedHostId, "turn/start", {
        threadId,
        input: [{ type: "text", text: text.trim(), text_elements: [] }],
        model: selectedModel.id,
        effort,
      })) as TurnStartResponse;
      sessionStorage.setItem(`gpt-remote:pending-turn:${threadId}`, startedTurn.turn.id);
      await refreshThreads();
      setText("");
      await navigate({ to: "/thread/$threadId", params: { threadId } });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not start the thread");
    } finally {
      setSending(false);
    }
  }

  const reasoningOptions = selectedModel?.supportedReasoningEfforts ?? [];

  return (
    <div className="view new-thread-view">
      <header className="view-topbar">
        <div className="topbar-left">
          <button className="icon-button mobile-only" onClick={openSidebar} aria-label="Open navigation"><Menu size={20} /></button>
          <div className="host-context">
            <span className={`status-dot ${selectedHost?.status ?? "offline"}`} />
            <span>{selectedHost?.name ?? "No Host"}</span>
          </div>
        </div>
        <div className="topbar-right">
          <span className={`connection-pill ${connectionState}`}>{connectionState === "connected" ? "Live" : "Reconnecting"}</span>
        </div>
      </header>

      <div className="new-thread-body">
        <div className="new-thread-content">
          <div className="hero-orbit" aria-hidden="true">
            <div className="orbit-core">›_</div>
            <span className="orbit-dot one" />
            <span className="orbit-dot two" />
            <span className="orbit-dot three" />
          </div>
          <span className="eyebrow">Codex on {selectedHost?.name ?? "your computer"}</span>
          <h1>What should Codex<br />work on?</h1>
          <p className="hero-copy">Start in a saved project. Your prompt runs against the same files, tools, and credentials as the desktop app.</p>

          {!hostReady ? (
            <div className="callout warning hero-callout">
              <AlertCircle size={18} />
              <span>{selectedHost ? `${selectedHost.name} is ${selectedHost.status}.` : "No Codex Host is connected."} Open the sidebar to add a Host or wait for it to reconnect.</span>
            </div>
          ) : projectsError ? (
            <div className="form-error">{projectsError.message}</div>
          ) : projectsLoading || modelsLoading ? (
            <div className="inline-loading"><LoaderCircle className="spin" size={18} /> Loading projects and models…</div>
          ) : projects.length === 0 ? (
            <div className="callout warning hero-callout">
              <Folder size={18} />
              <span>This Host has no saved projects. Add the project in the Codex desktop app first.</span>
            </div>
          ) : null}

          <div className="context-controls">
            <label className="context-chip">
              <Folder size={15} />
              <span>{selectedProject?.name ?? "Choose project"}</span>
              <select value={selectedProject?.id ?? ""} onChange={(event) => setProjectId(event.target.value)} disabled={!hostReady}>
                {projects.map((project) => <option key={project.id} value={project.id}>{project.name}</option>)}
              </select>
              <ChevronDown size={14} />
            </label>
            <label className="context-chip">
              <Cpu size={15} />
              <span>{selectedModel?.displayName ?? "Model"}</span>
              <select
                value={selectedModel?.id ?? ""}
                onChange={(event) => {
                  const next = models.find((model) => model.id === event.target.value);
                  setModelId(event.target.value);
                  if (next) setEffort(next.defaultReasoningEffort || "high");
                }}
                disabled={!hostReady}
              >
                {models.map((model) => <option key={model.id} value={model.id}>{model.displayName}</option>)}
              </select>
              <ChevronDown size={14} />
            </label>
            {reasoningOptions.length > 0 ? (
              <label className="context-chip compact">
                <Sparkles size={15} />
                <span>{effort}</span>
                <select value={effort} onChange={(event) => setEffort(event.target.value)} disabled={!hostReady}>
                  {reasoningOptions.map((option) => (
                    <option key={option.reasoningEffort} value={option.reasoningEffort}>{option.reasoningEffort}</option>
                  ))}
                </select>
                <ChevronDown size={14} />
              </label>
            ) : null}
          </div>

          <div className="suggestion-row">
            {suggestions.map((suggestion) => (
              <button key={suggestion} className="suggestion-chip" onClick={() => setText(suggestion)} disabled={!hostReady}>
                {suggestion}
              </button>
            ))}
          </div>

          {error ? <div className="form-error">{error}</div> : null}

          <Composer
            value={text}
            onChange={setText}
            onSubmit={() => void send()}
            disabled={!hostReady || !selectedProject || !selectedModel}
            sending={sending}
            placeholder="Describe the work, paste an error, or ask Codex to inspect the project…"
          />
          <div className="hero-footnote">Enter to send · Shift + Enter for a new line · Files stay on the Host</div>
        </div>
      </div>
    </div>
  );
}
