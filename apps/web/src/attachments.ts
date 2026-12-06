import { useCallback, useEffect, useRef, useState } from "react";
import { uploadHostAttachment } from "./api";
import type { ModelOption } from "./types";

export const MAX_ATTACHMENT_BYTES = 25 * 1024 * 1024;
export const MAX_ATTACHMENTS_PER_TURN = 4;
export const MAX_TOTAL_ATTACHMENT_BYTES = 50 * 1024 * 1024;

const IMAGE_EXTENSIONS = /\.(png|jpe?g|gif|webp|bmp)$/i;

export interface ComposerAttachment {
  id: string;
  name: string;
  mimeType: string;
  size: number;
  kind: "image" | "file";
  status: "uploading" | "ready" | "error";
  localPath?: string | undefined;
  previewUrl?: string | undefined;
  objectUrl?: string | undefined;
  error?: string | undefined;
}

export interface TurnInputItem {
  type: string;
  text?: string;
  text_elements?: unknown[];
  path?: string;
}

export function isImageFile(file: Pick<File, "name" | "type">): boolean {
  return file.type.startsWith("image/") || IMAGE_EXTENSIONS.test(file.name);
}

export function modelSupportsImages(
  model: ModelOption | null | undefined
): boolean {
  if (
    !model ||
    !Array.isArray(model.inputModalities) ||
    model.inputModalities.length === 0
  ) {
    return true;
  }
  return model.inputModalities.includes("image");
}

export function formatAttachmentSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function buildTurnInput(
  text: string,
  attachments: ComposerAttachment[]
): TurnInputItem[] {
  const ready = attachments.filter(
    (item) => item.status === "ready" && item.localPath
  );
  const fileRefs = ready
    .filter((item) => item.kind === "file")
    .map((item) => `[附件: ${item.name}](${item.localPath})`);

  const combinedText = [text.trim(), ...fileRefs].filter(Boolean).join("\n\n");
  const input: TurnInputItem[] = [];
  if (combinedText) {
    input.push({ type: "text", text: combinedText, text_elements: [] });
  }
  for (const item of ready) {
    if (item.kind === "image" && item.localPath) {
      input.push({ type: "localImage", path: item.localPath });
    }
  }
  return input;
}

export function validateAttachmentBatch(
  files: File[],
  existing: ComposerAttachment[],
  allowImages: boolean
): { accepted: File[]; errors: string[] } {
  const accepted: File[] = [];
  const errors: string[] = [];
  let count = existing.length;
  let totalBytes = existing.reduce((sum, item) => sum + item.size, 0);

  for (const file of files) {
    const isImage = isImageFile(file);
    if (isImage && !allowImages) {
      errors.push(`当前模型不支持图片附件：${file.name}`);
      continue;
    }
    if (count >= MAX_ATTACHMENTS_PER_TURN) {
      errors.push(`每轮最多添加 ${MAX_ATTACHMENTS_PER_TURN} 个附件`);
      break;
    }
    if (file.size < 1) {
      errors.push(`空文件无法上传：${file.name}`);
      continue;
    }
    if (file.size > MAX_ATTACHMENT_BYTES) {
      errors.push(`${file.name} 超过单文件 25 MB 限制`);
      continue;
    }
    if (totalBytes + file.size > MAX_TOTAL_ATTACHMENT_BYTES) {
      errors.push("每轮附件总大小不能超过 50 MB");
      continue;
    }
    accepted.push(file);
    count += 1;
    totalBytes += file.size;
  }

  return { accepted, errors };
}

export function createPendingAttachment(file: File): ComposerAttachment {
  const kind = isImageFile(file) ? "image" : "file";
  const objectUrl =
    kind === "image" &&
    typeof URL !== "undefined" &&
    typeof URL.createObjectURL === "function"
      ? URL.createObjectURL(file)
      : undefined;
  return {
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 10)}`,
    name: file.name || (kind === "image" ? "pasted-image.png" : "attachment"),
    mimeType: file.type || "application/octet-stream",
    size: file.size,
    kind,
    status: "uploading",
    ...(objectUrl ? { objectUrl } : {}),
  };
}

export function revokeAttachmentUrls(attachments: ComposerAttachment[]): void {
  if (typeof URL === "undefined" || typeof URL.revokeObjectURL !== "function")
    return;
  for (const item of attachments) {
    if (item.objectUrl) {
      URL.revokeObjectURL(item.objectUrl);
    }
  }
}

export async function uploadAttachmentItem(
  hostId: string,
  file: File,
  pendingId: string,
  updateAttachment: (id: string, patch: Partial<ComposerAttachment>) => void
): Promise<void> {
  try {
    const uploaded = await uploadHostAttachment(hostId, file);
    updateAttachment(pendingId, {
      status: "ready",
      localPath: uploaded.localPath,
      previewUrl: uploaded.previewUrl ?? undefined,
      name: uploaded.name,
      mimeType: uploaded.mimeType,
      size: uploaded.size,
      kind: uploaded.kind,
    });
  } catch (cause) {
    updateAttachment(pendingId, {
      status: "error",
      error: cause instanceof Error ? cause.message : "上传失败",
    });
  }
}

export function useComposerAttachments({
  hostId,
  allowImages,
  onError,
}: {
  hostId: string | null;
  allowImages: boolean;
  onError?: (message: string) => void;
}) {
  const [attachments, setAttachments] = useState<ComposerAttachment[]>([]);
  const attachmentsRef = useRef<ComposerAttachment[]>([]);
  attachmentsRef.current = attachments;

  useEffect(() => {
    return () => {
      revokeAttachmentUrls(attachmentsRef.current);
    };
  }, []);

  const updateAttachment = useCallback(
    (id: string, patch: Partial<ComposerAttachment>) => {
      setAttachments((current) =>
        current.map((item) => (item.id === id ? { ...item, ...patch } : item))
      );
    },
    []
  );

  const addFiles = useCallback(
    (files: File[]) => {
      if (!hostId || files.length === 0) return;
      const { accepted, errors } = validateAttachmentBatch(
        files,
        attachmentsRef.current,
        allowImages
      );
      if (errors[0] && onError) {
        onError(errors[0]);
      }
      if (accepted.length === 0) return;

      const pendingItems = accepted.map((file) =>
        createPendingAttachment(file)
      );
      setAttachments((current) => [...current, ...pendingItems]);

      accepted.forEach((file, index) => {
        const pending = pendingItems[index];
        if (!pending) return;
        void uploadAttachmentItem(hostId, file, pending.id, updateAttachment);
      });
    },
    [allowImages, hostId, onError, updateAttachment]
  );

  const removeAttachment = useCallback((id: string) => {
    setAttachments((current) => {
      const target = current.find((item) => item.id === id);
      if (target) revokeAttachmentUrls([target]);
      return current.filter((item) => item.id !== id);
    });
  }, []);

  const clearAttachments = useCallback(() => {
    setAttachments((current) => {
      revokeAttachmentUrls(current);
      return [];
    });
  }, []);

  return {
    attachments,
    addFiles,
    removeAttachment,
    clearAttachments,
  };
}
