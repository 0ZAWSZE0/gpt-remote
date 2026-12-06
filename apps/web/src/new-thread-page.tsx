import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import { AlertCircle, Folder } from "lucide-react";
import { useWorkspace } from "./workspace-context";
import { useGateway } from "./gateway-context";
import { Composer } from "./composer";
import { BrandMark } from "./brand-mark";
import {
  ApprovalPolicyMenu,
  getApprovalPreset,
  type ApprovalPresetId,
} from "./approval-policy-menu";
import { ModelSettingsPopover } from "./model-settings-popover";
import { OptionSelect } from "./option-select";
import { StatusDot } from "./status-dot";
import { ViewTopbar } from "./view-topbar";
import {
  buildTurnInput,
  modelSupportsImages,
  useComposerAttachments,
} from "./attachments";
import type { ThreadStartResponse, TurnStartResponse } from "./types";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
const suggestions = [
  "检查最近的改动并找出回归问题",
  "修复失败的测试并解释根因",
  "审查这个项目并提出下一步改进",
];

export function NewThreadPage() {
  const {
    selectedHost,
    selectedHostId,
    preferredProjectId,
    setPreferredProjectId,
    projects,
    models,
    projectsLoading,
    modelsLoading,
    projectsError,
    refreshThreads,
    openSidebar,
  } = useWorkspace();
  const { request, connectionState } = useGateway();
  const navigate = useNavigate();
  const [projectId, setProjectId] = useState(preferredProjectId ?? "");
  const [modelId, setModelId] = useState("");
  const [effort, setEffort] = useState("high");
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [approvalPreset, setApprovalPreset] =
    useState<ApprovalPresetId>("custom");
  const [error, setError] = useState<string | null>(null);

  const selectedProject = useMemo(
    () => projects.find((project) => project.id === projectId) ?? projects[0],
    [projectId, projects]
  );
  const selectedModel = useMemo(
    () =>
      models.find((model) => model.id === modelId) ??
      models.find((model) => model.isDefault) ??
      models[0],
    [modelId, models]
  );

  useEffect(() => {
    const preferred = preferredProjectId
      ? projects.find((project) => project.id === preferredProjectId)
      : null;
    if (preferred && preferred.id !== projectId) {
      setProjectId(preferred.id);
    } else if (!selectedProject && projects[0]) {
      setProjectId(projects[0].id);
      setPreferredProjectId(projects[0].id);
    } else if (selectedProject && selectedProject.id !== projectId) {
      setProjectId(selectedProject.id);
    }
  }, [
    preferredProjectId,
    projectId,
    projects,
    selectedProject,
    setPreferredProjectId,
  ]);

  useEffect(() => {
    if (!selectedModel && models[0]) {
      setModelId(models[0].id);
      setEffort(models[0].defaultReasoningEffort || "high");
    } else if (selectedModel && selectedModel.id !== modelId) {
      setModelId(selectedModel.id);
      setEffort(selectedModel.defaultReasoningEffort || "high");
    }
  }, [modelId, models, selectedModel]);

  const hostReady = Boolean(
    selectedHost &&
    selectedHost.status === "online" &&
    connectionState === "connected"
  );
  const allowImages = modelSupportsImages(selectedModel);
  const { attachments, addFiles, removeAttachment, clearAttachments } =
    useComposerAttachments({
      hostId: selectedHostId,
      allowImages,
      onError: setError,
    });
  const hasUploadingAttachments = attachments.some(
    (item) => item.status === "uploading"
  );
  const hasReadyAttachments = attachments.some(
    (item) => item.status === "ready"
  );
  const canSend =
    hostReady &&
    Boolean(selectedProject) &&
    Boolean(selectedModel) &&
    !sending &&
    !hasUploadingAttachments &&
    (text.trim().length > 0 || hasReadyAttachments);

  async function send() {
    if (!canSend || !selectedHostId || !selectedProject || !selectedModel)
      return;
    const input = buildTurnInput(text, attachments);
    if (input.length === 0) return;
    setSending(true);
    setError(null);
    try {
      const cwd = selectedProject.roots[0]?.path;
      if (!cwd) throw new Error("所选项目没有本地路径。");
      const preset = getApprovalPreset(approvalPreset);
      const started = (await request(selectedHostId, "thread/start", {
        cwd,
        projectId: selectedProject.id,
        model: selectedModel.id,
        ...preset.threadParams,
      })) as ThreadStartResponse;
      const threadId = started.thread.id;
      const startedTurn = (await request(selectedHostId, "turn/start", {
        threadId,
        input,
        model: selectedModel.id,
        effort,
        ...preset.turnParams,
      })) as TurnStartResponse;
      sessionStorage.setItem(
        `gpt-remote:pending-turn:${threadId}`,
        startedTurn.turn.id
      );
      await refreshThreads();
      setText("");
      clearAttachments();
      await navigate({ to: "/thread/$threadId", params: { threadId } });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "无法创建会话");
    } finally {
      setSending(false);
    }
  }

  const reasoningOptions = selectedModel?.supportedReasoningEfforts ?? [];

  const hostStatusLabel =
    selectedHost?.status === "online"
      ? "在线"
      : selectedHost?.status === "pending"
        ? "等待批准"
        : selectedHost?.status === "incompatible"
          ? "版本不兼容"
          : "离线";

  return (
    <div className="view new-thread-view flex h-full min-h-0 flex-col">
      <ViewTopbar
        onOpenNavigation={openSidebar}
        left={
          <div className="host-context flex items-center gap-2 text-sm">
            <StatusDot status={selectedHost?.status ?? "offline"} />
            <span>{selectedHost?.name ?? "未连接主机"}</span>
          </div>
        }
        right={
          <Badge
            variant={connectionState === "connected" ? "success" : "warning"}
            className={`connection-pill ${connectionState}`}
          >
            {connectionState === "connected" ? "已连接" : "正在重连"}
          </Badge>
        }
      />

      <div className="new-thread-body flex min-h-0 flex-1 items-center justify-center overflow-y-auto px-6 py-8 phone:items-start phone:px-3.5 phone:py-6">
        <div className="new-thread-content flex w-full max-w-[720px] flex-col items-center gap-4 text-center">
          <BrandMark className="size-14 rounded-2xl text-xl phone:size-12" />
          <span className="text-xs font-medium text-muted-foreground">
            Codex 运行在 {selectedHost?.name ?? "你的电脑"}
          </span>
          <h1 className="m-0 font-heading text-4xl leading-tight font-semibold tracking-tight phone:text-3xl">
            让 Codex
            <br />
            做什么？
          </h1>
          <p className="hero-copy m-0 max-w-md text-sm text-muted-foreground phone:text-xs">
            从已保存的项目开始。指令会使用与桌面版相同的文件、工具和登录状态。
          </p>

          {!hostReady ? (
            <Alert variant="warning" className="hero-callout text-left">
              <AlertCircle />
              <AlertDescription>
                {selectedHost
                  ? `主机 ${selectedHost.name} 当前${hostStatusLabel}。`
                  : "还没有连接 Codex 主机。"}{" "}
                打开左侧栏添加主机，或等待它重新连接。
              </AlertDescription>
            </Alert>
          ) : projectsError ? (
            <Alert variant="error" className="form-error text-left">
              <AlertDescription>{projectsError.message}</AlertDescription>
            </Alert>
          ) : projectsLoading || modelsLoading ? (
            <div className="inline-loading flex items-center gap-2 text-sm text-muted-foreground">
              <Spinner /> 正在加载项目和模型…
            </div>
          ) : projects.length === 0 ? (
            <Alert variant="warning" className="hero-callout text-left">
              <Folder />
              <AlertDescription>
                这台主机还没有保存的项目。请先在 Codex 桌面应用中添加项目。
              </AlertDescription>
            </Alert>
          ) : null}

          <div className="context-controls mt-2 flex flex-wrap items-center justify-center gap-2">
            <OptionSelect
              aria-label="项目"
              size="sm"
              className="context-chip w-auto min-w-0"
              icon={<Folder />}
              value={selectedProject?.id ?? ""}
              options={projects.map((project) => ({
                value: project.id,
                label: project.name,
              }))}
              disabled={!hostReady}
              onValueChange={(value) => {
                setProjectId(value);
                setPreferredProjectId(value);
              }}
            />
          </div>

          <div className="suggestion-row flex flex-wrap justify-center gap-2 phone:hidden">
            {suggestions.map((suggestion) => (
              <Button
                key={suggestion}
                variant="outline"
                size="sm"
                className="suggestion-chip rounded-full"
                onClick={() => setText(suggestion)}
                disabled={!hostReady}
              >
                {suggestion}
              </Button>
            ))}
          </div>

          {error ? (
            <Alert variant="error" className="form-error text-left">
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          ) : null}

          <div className="w-full text-left">
            <Composer
              value={text}
              onChange={setText}
              onSubmit={() => void send()}
              disabled={!hostReady || !selectedProject || !selectedModel}
              sending={sending}
              placeholder="和 Codex 一起工作"
              attachmentsDisabled={!hostReady}
              attachments={attachments}
              onAddFiles={addFiles}
              onRemoveAttachment={removeAttachment}
              imageAttachmentsDisabled={!allowImages}
              footer={
                <ApprovalPolicyMenu
                  value={approvalPreset}
                  onChange={setApprovalPreset}
                  disabled={!hostReady}
                />
              }
              rightMeta={
                selectedModel ? (
                  <ModelSettingsPopover
                    open={settingsOpen}
                    onOpenChange={setSettingsOpen}
                    models={models}
                    modelId={selectedModel.id}
                    modelLabel={selectedModel.displayName}
                    effort={effort}
                    efforts={reasoningOptions.map(
                      (option) => option.reasoningEffort
                    )}
                    disabled={!hostReady}
                    onModelChange={(value) => {
                      const next = models.find((model) => model.id === value);
                      setModelId(value);
                      if (next)
                        setEffort(next.defaultReasoningEffort || "high");
                    }}
                    onEffortChange={setEffort}
                  />
                ) : undefined
              }
            />
          </div>
          <div className="hero-footnote text-xs text-muted-foreground phone:hidden">
            Enter 发送 · Shift + Enter 换行 · 文件保留在本机主机
          </div>
        </div>
      </div>
    </div>
  );
}
