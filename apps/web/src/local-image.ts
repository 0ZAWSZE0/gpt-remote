import { defaultUrlTransform } from "react-markdown";

const LOCAL_IMAGE_EXTENSIONS = /\.(png|jpe?g|gif|webp|bmp)$/i;
const LOCAL_IMAGE_DESTINATION_PREFIX =
  /^(?:[A-Za-z]:[\\/]|\\\\|\/(?:Users|home|mnt|tmp)\/)/;
const MARKDOWN_IMAGE_DESTINATION =
  /(!\[[^\]\n]*\]\(\s*)(<[^>\n]+>|[^)\n]+)(\))/g;

export function prepareMarkdownSource(markdown: string): string {
  return markdown.replace(
    MARKDOWN_IMAGE_DESTINATION,
    (match, prefix: string, destination: string, suffix: string) => {
      const unwrapped =
        destination.startsWith("<") && destination.endsWith(">")
          ? destination.slice(1, -1)
          : destination;
      if (!LOCAL_IMAGE_DESTINATION_PREFIX.test(unwrapped)) return match;
      return `${prefix}${destination.replace(/\\/g, "/")}${suffix}`;
    }
  );
}

export function normalizeLocalImagePath(value: string): string | null {
  let candidate = value.trim();
  if (!candidate) return null;
  try {
    candidate = decodeURIComponent(candidate);
  } catch {
    // Keep the original text when it is not valid percent encoding.
  }
  if (/^file:\/\//i.test(candidate)) {
    try {
      candidate = decodeURIComponent(new URL(candidate).pathname);
    } catch {
      candidate = candidate.replace(/^file:\/\//i, "");
    }
  }
  if (/^\/[A-Za-z]:[\\/]/.test(candidate)) candidate = candidate.slice(1);
  const windowsAbsolute = /^[A-Za-z]:[\\/]/.test(candidate);
  if (windowsAbsolute) {
    candidate = candidate.replace(/\\/g, "/").replace(/\/{2,}/g, "/");
  }
  const uncAbsolute = /^\\\\[^\\]+\\[^\\]+/.test(candidate);
  const unixAbsolute = /^\/(?:Users|home|mnt|tmp)\//.test(candidate);
  if (!windowsAbsolute && !uncAbsolute && !unixAbsolute) return null;
  return LOCAL_IMAGE_EXTENSIONS.test(candidate) ? candidate : null;
}

export function localImageRequestUrl(
  hostId: string | null,
  value: string
): string | null {
  if (!hostId) return null;
  const localPath = normalizeLocalImagePath(value);
  if (!localPath) return null;
  return `/api/hosts/${encodeURIComponent(hostId)}/image?path=${encodeURIComponent(localPath)}`;
}

export function markdownUrlTransform(
  hostId: string | null,
  value: string,
  key: string
): string {
  if (key === "src") {
    const requestUrl = localImageRequestUrl(hostId, value);
    if (requestUrl) return requestUrl;
  }
  return defaultUrlTransform(value);
}
