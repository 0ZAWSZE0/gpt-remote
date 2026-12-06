import { randomUUID } from "node:crypto";
import { promises as fs } from "node:fs";
import os from "node:os";
import path from "node:path";

export const MAX_ATTACHMENT_BYTES = 25 * 1024 * 1024;
const ATTACHMENT_TTL_MS = 24 * 60 * 60 * 1000;

const IMAGE_EXTENSIONS = new Map<string, string>([
  [".png", "image/png"],
  [".jpg", "image/jpeg"],
  [".jpeg", "image/jpeg"],
  [".gif", "image/gif"],
  [".webp", "image/webp"],
  [".bmp", "image/bmp"],
]);

const EXTENSION_BY_IMAGE_MIME = new Map<string, string>([
  ["image/png", ".png"],
  ["image/jpeg", ".jpg"],
  ["image/gif", ".gif"],
  ["image/webp", ".webp"],
  ["image/bmp", ".bmp"],
]);

export interface SavedAttachment {
  id: string;
  name: string;
  mimeType: string;
  size: number;
  kind: "image" | "file";
  localPath: string;
  previewUrl: string | null;
}

function attachmentsRootDir(): string {
  return path.join(os.tmpdir(), "gpt-remote-attachments");
}

function sanitizeSegment(value: string): string {
  return value.replace(/[^a-zA-Z0-9._-]/g, "_").slice(0, 64) || "default";
}

function sanitizeFilename(rawName: string, mimeType: string): string {
  const base = path.basename(rawName.trim() || "attachment");
  const cleaned =
    base.replace(/[<>:"/\\|?*\x00-\x1f]/g, "_").slice(0, 120) || "attachment";
  const ext = path.extname(cleaned).toLowerCase();
  if (!ext) {
    const inferredExt = EXTENSION_BY_IMAGE_MIME.get(mimeType.toLowerCase());
    if (inferredExt) return `${cleaned}${inferredExt}`;
  }
  return cleaned;
}

async function pruneExpiredAttachments(hostDir: string): Promise<void> {
  try {
    const entries = await fs.readdir(hostDir, { withFileTypes: true });
    const cutoff = Date.now() - ATTACHMENT_TTL_MS;
    await Promise.all(
      entries.map(async (entry) => {
        if (!entry.isFile()) return;
        const fullPath = path.join(hostDir, entry.name);
        try {
          const stats = await fs.stat(fullPath);
          if (stats.mtimeMs < cutoff) {
            await fs.unlink(fullPath);
          }
        } catch {
          // Ignore individual cleanup errors.
        }
      })
    );
  } catch {
    // Ignore directory read errors during best-effort pruning.
  }
}

export async function saveHostAttachment(options: {
  hostId: string;
  name: string;
  mimeType?: string | undefined;
  dataBase64: string;
}): Promise<SavedAttachment> {
  const rawBase64 = options.dataBase64
    .replace(/^data:[^;]+;base64,/, "")
    .trim();
  if (!rawBase64) {
    throw new Error("Attachment payload is empty");
  }
  const buffer = Buffer.from(rawBase64, "base64");
  if (buffer.length < 1 || buffer.length > MAX_ATTACHMENT_BYTES) {
    throw new Error(
      `Attachment size must be between 1 byte and ${MAX_ATTACHMENT_BYTES} bytes`
    );
  }

  const mimeType = (options.mimeType || "application/octet-stream")
    .trim()
    .toLowerCase();
  const safeName = sanitizeFilename(options.name, mimeType);
  const ext = path.extname(safeName).toLowerCase();
  const imageMime = IMAGE_EXTENSIONS.get(ext);
  const kind: "image" | "file" =
    imageMime || mimeType.startsWith("image/") ? "image" : "file";
  const resolvedMimeType = imageMime ?? mimeType;

  const hostDir = path.join(
    attachmentsRootDir(),
    sanitizeSegment(options.hostId)
  );
  await fs.mkdir(hostDir, { recursive: true });
  void pruneExpiredAttachments(hostDir);

  const id = randomUUID();
  const localPath = path.join(hostDir, `${id}-${safeName}`);
  await fs.writeFile(localPath, buffer);

  const previewUrl =
    kind === "image"
      ? `/api/hosts/${encodeURIComponent(options.hostId)}/image?path=${encodeURIComponent(localPath)}`
      : null;

  return {
    id,
    name: safeName,
    mimeType: resolvedMimeType,
    size: buffer.length,
    kind,
    localPath,
    previewUrl,
  };
}
