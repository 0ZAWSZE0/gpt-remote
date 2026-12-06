import {
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
  type ClipboardEvent,
  type DragEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import {
  AlertCircle,
  ArrowUp,
  FileText,
  Paperclip,
  Square,
  Upload,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Composer as CossComposer,
  ComposerActionGroup,
  ComposerActions,
  ComposerInput,
  ComposerSubmit,
  getComposerText,
  type ComposerValue,
} from "@/components/ui/composer";
import { Spinner } from "@/components/ui/spinner";
import { cn } from "@/lib/utils";
import { formatAttachmentSize, type ComposerAttachment } from "./attachments";

export interface ComposerProps {
  value: string;
  onChange(value: string): void;
  onSubmit(): void;
  onStop?: (() => void) | undefined;
  disabled?: boolean | undefined;
  running?: boolean | undefined;
  sending?: boolean | undefined;
  placeholder?: string | undefined;
  footer?: ReactNode | undefined;
  rightMeta?: ReactNode | undefined;
  attachmentsDisabled?: boolean | undefined;
  attachments?: ComposerAttachment[] | undefined;
  onAddFiles?: ((files: File[]) => void) | undefined;
  onRemoveAttachment?: ((id: string) => void) | undefined;
  imageAttachmentsDisabled?: boolean | undefined;
  attachmentDisabledReason?: string | undefined;
}

function extractClipboardFiles(clipboardData: DataTransfer | null): File[] {
  if (!clipboardData) return [];
  const files: File[] = [];
  if (clipboardData.items && clipboardData.items.length > 0) {
    for (const item of Array.from(clipboardData.items)) {
      if (item.kind === "file") {
        const file = item.getAsFile();
        if (file) files.push(file);
      }
    }
  }
  if (
    files.length === 0 &&
    clipboardData.files &&
    clipboardData.files.length > 0
  ) {
    files.push(...Array.from(clipboardData.files));
  }
  return files;
}

function hasFileTransfer(dataTransfer: DataTransfer | null): boolean {
  if (!dataTransfer) return false;
  if (dataTransfer.files && dataTransfer.files.length > 0) return true;
  if (dataTransfer.types) {
    return Array.from(dataTransfer.types).includes("Files");
  }
  return false;
}

export function Composer({
  value,
  onChange,
  onSubmit,
  onStop,
  disabled = false,
  running = false,
  sending = false,
  placeholder = "给 Codex 发消息…",
  footer,
  rightMeta,
  attachmentsDisabled = true,
  attachments = [],
  onAddFiles,
  onRemoveAttachment,
  imageAttachmentsDisabled = false,
  attachmentDisabledReason,
}: ComposerProps) {
  const fileInputRef = useRef<HTMLInputElement>(null);
  const dragDepthRef = useRef(0);
  const [dragging, setDragging] = useState(false);

  const composerValue = useMemo<ComposerValue>(
    () => (value ? [{ type: "text", text: value }] : []),
    [value]
  );

  const canAttach = !disabled && !attachmentsDisabled && Boolean(onAddFiles);
  const hasUploading = attachments.some((item) => item.status === "uploading");
  const hasReadyAttachments = attachments.some(
    (item) => item.status === "ready"
  );
  const canSubmit =
    !disabled &&
    !sending &&
    !hasUploading &&
    (Boolean(value.trim()) || hasReadyAttachments);

  function handleKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (
      event.key === "Enter" &&
      !event.shiftKey &&
      !event.nativeEvent.isComposing
    ) {
      event.preventDefault();
      if (canSubmit) onSubmit();
    }
  }

  function handlePaste(event: ClipboardEvent<HTMLTextAreaElement>) {
    if (!canAttach || !onAddFiles) return;
    const files = extractClipboardFiles(event.clipboardData);
    if (files.length === 0) return;
    event.preventDefault();
    onAddFiles(files);
  }

  function handleDragEnter(event: DragEvent<HTMLFormElement>) {
    if (!canAttach || !hasFileTransfer(event.dataTransfer)) return;
    event.preventDefault();
    event.stopPropagation();
    dragDepthRef.current += 1;
    setDragging(true);
  }

  function handleDragOver(event: DragEvent<HTMLFormElement>) {
    if (!canAttach || !hasFileTransfer(event.dataTransfer)) return;
    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = "copy";
    if (!dragging) setDragging(true);
  }

  function handleDragLeave(event: DragEvent<HTMLFormElement>) {
    if (!canAttach) return;
    event.preventDefault();
    event.stopPropagation();
    dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
    if (dragDepthRef.current === 0) {
      setDragging(false);
    }
  }

  function handleDrop(event: DragEvent<HTMLFormElement>) {
    if (!canAttach || !onAddFiles) return;
    const files = Array.from(event.dataTransfer?.files ?? []);
    if (files.length === 0 && !hasFileTransfer(event.dataTransfer)) return;
    event.preventDefault();
    event.stopPropagation();
    dragDepthRef.current = 0;
    setDragging(false);
    if (files.length > 0) {
      onAddFiles(files);
    }
  }

  function handleFileChange(event: ChangeEvent<HTMLInputElement>) {
    const files = Array.from(event.target.files ?? []);
    event.target.value = "";
    if (files.length > 0 && onAddFiles) {
      onAddFiles(files);
    }
  }

  const attachTitle = attachmentsDisabled
    ? (attachmentDisabledReason ?? "暂不支持附件")
    : imageAttachmentsDisabled
      ? "当前模型不支持图片，仅可添加文件"
      : "添加或粘贴/拖入文件与图片";

  return (
    <CossComposer
      className={cn(
        "composer relative",
        disabled && "disabled",
        dragging && "ring-2 ring-primary/60 border-primary bg-primary/[0.03]"
      )}
      value={composerValue}
      onValueChange={(next) => onChange(getComposerText(next))}
      onSubmit={() => {
        if (canSubmit) onSubmit();
      }}
      onDragEnter={handleDragEnter}
      onDragOver={handleDragOver}
      onDragLeave={handleDragLeave}
      onDrop={handleDrop}
      disabled={disabled}
      allowEmpty={hasReadyAttachments}
      submitDisabled={!canSubmit}
    >
      <input
        ref={fileInputRef}
        type="file"
        multiple
        className="hidden"
        aria-label="选择附件文件"
        onChange={handleFileChange}
      />

      {dragging ? (
        <div
          data-testid="composer-drop-overlay"
          className="pointer-events-none absolute inset-0 z-20 flex items-center justify-center gap-2 rounded-[inherit] border-2 border-dashed border-primary bg-background/90 text-sm font-medium text-primary backdrop-blur-[1px]"
        >
          <Upload className="size-4" />
          <span>松开以上传文件或图片</span>
        </div>
      ) : null}

      {attachments.length > 0 ? (
        <div
          data-testid="composer-attachments"
          className="flex flex-wrap gap-2 px-3 pt-2.5 pb-1"
        >
          {attachments.map((item) => {
            const thumbUrl = item.objectUrl ?? item.previewUrl;
            return (
              <div
                key={item.id}
                data-testid="composer-attachment-item"
                className={cn(
                  "group relative flex max-w-[220px] items-center gap-2 rounded-lg border bg-muted/50 px-2 py-1.5 text-xs",
                  item.status === "error" &&
                    "border-destructive/50 bg-destructive/10 text-destructive-foreground"
                )}
              >
                {item.kind === "image" && thumbUrl ? (
                  <img
                    src={thumbUrl}
                    alt={item.name}
                    className="size-9 shrink-0 rounded object-cover"
                  />
                ) : (
                  <div className="flex size-9 shrink-0 items-center justify-center rounded bg-background/80 text-muted-foreground">
                    <FileText className="size-4" />
                  </div>
                )}
                <div className="min-w-0 flex-1">
                  <div
                    className="truncate font-medium text-foreground"
                    title={item.name}
                  >
                    {item.name}
                  </div>
                  <div className="flex items-center gap-1 text-[11px] text-muted-foreground">
                    {item.status === "uploading" ? (
                      <>
                        <Spinner className="size-3" />
                        <span>上传中…</span>
                      </>
                    ) : item.status === "error" ? (
                      <>
                        <AlertCircle className="size-3 text-destructive-foreground" />
                        <span
                          className="truncate text-destructive-foreground"
                          title={item.error}
                        >
                          {item.error ?? "上传失败"}
                        </span>
                      </>
                    ) : (
                      <span>{formatAttachmentSize(item.size)}</span>
                    )}
                  </div>
                </div>
                {onRemoveAttachment ? (
                  <button
                    type="button"
                    onClick={() => onRemoveAttachment(item.id)}
                    aria-label={`移除附件 ${item.name}`}
                    className="inline-flex size-5 shrink-0 cursor-pointer items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                  >
                    <X className="size-3" />
                  </button>
                ) : null}
              </div>
            );
          })}
        </div>
      ) : null}

      <ComposerInput
        render={
          <textarea rows={1} onKeyDown={handleKeyDown} onPaste={handlePaste} />
        }
        placeholder={placeholder}
        aria-label="给 Codex 发消息"
      />
      <ComposerActions className="composer-toolbar pt-1">
        <ComposerActionGroup align="start" className="composer-left">
          <Button
            variant="ghost"
            size="icon-sm"
            type="button"
            disabled={!canAttach}
            onClick={() => fileInputRef.current?.click()}
            title={attachTitle}
            aria-label="添加附件"
          >
            <Paperclip />
          </Button>
          {footer}
        </ComposerActionGroup>
        <ComposerActionGroup align="end" className="composer-actions">
          {rightMeta}
          {running && onStop ? (
            <Button
              className="composer-stop"
              variant="outline"
              size="icon-sm"
              type="button"
              onClick={onStop}
              title="停止本轮"
              aria-label="停止本轮"
            >
              <Square fill="currentColor" className="size-3" />
            </Button>
          ) : null}
          <ComposerSubmit
            render={
              <Button
                className="composer-send rounded-full"
                size="icon-sm"
                loading={sending}
                aria-label={running ? "引导当前轮次" : "发送消息"}
              />
            }
          >
            <ArrowUp />
          </ComposerSubmit>
        </ComposerActionGroup>
      </ComposerActions>
    </CossComposer>
  );
}
