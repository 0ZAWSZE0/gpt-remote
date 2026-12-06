import { promises as fs } from "node:fs";
import path from "node:path";

export const MAX_LOCAL_IMAGE_BYTES = 25 * 1024 * 1024;

const MIME_TYPES = new Map<string, string>([
  [".png", "image/png"],
  [".jpg", "image/jpeg"],
  [".jpeg", "image/jpeg"],
  [".gif", "image/gif"],
  [".webp", "image/webp"],
  [".bmp", "image/bmp"],
]);

export interface LocalImage {
  realPath: string;
  mimeType: string;
  size: number;
}

function decodeLocalPath(value: string): string {
  let candidate = value.trim();
  if (/^file:\/\//i.test(candidate)) {
    try {
      candidate = decodeURIComponent(new URL(candidate).pathname);
    } catch {
      candidate = candidate.replace(/^file:\/\//i, "");
    }
    if (/^\/[A-Za-z]:[\\/]/.test(candidate)) candidate = candidate.slice(1);
  }
  return candidate;
}

export async function inspectLocalImage(
  rawPath: string
): Promise<LocalImage | null> {
  if (!rawPath || rawPath.length > 4096 || rawPath.includes("\0")) return null;
  const candidate = decodeLocalPath(rawPath);
  if (!path.isAbsolute(candidate)) return null;
  const mimeType = MIME_TYPES.get(path.extname(candidate).toLowerCase());
  if (!mimeType) return null;

  let realPath: string;
  try {
    realPath = await fs.realpath(candidate);
  } catch {
    return null;
  }
  const realMimeType = MIME_TYPES.get(path.extname(realPath).toLowerCase());
  if (!realMimeType) return null;
  const stats = await fs.stat(realPath);
  if (!stats.isFile() || stats.size < 1 || stats.size > MAX_LOCAL_IMAGE_BYTES) {
    return null;
  }
  return { realPath, mimeType: realMimeType, size: stats.size };
}
