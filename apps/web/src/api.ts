const JSON_HEADERS = { "content-type": "application/json" };

export class ApiError extends Error {
  constructor(
    message: string,
    readonly status: number
  ) {
    super(message);
  }
}

async function requestJson<T>(url: string, init?: RequestInit): Promise<T> {
  const response = await fetch(url, {
    credentials: "same-origin",
    ...init,
    headers: {
      ...(init?.body ? JSON_HEADERS : {}),
      ...init?.headers,
    },
  });
  if (!response.ok) {
    let message = `请求失败（${response.status}）`;
    try {
      const body = (await response.json()) as { error?: string };
      if (body.error) message = body.error;
    } catch {
      // Keep the status-based message.
    }
    throw new ApiError(message, response.status);
  }
  return (await response.json()) as T;
}

export interface SetupStatus {
  configured: boolean;
  bootstrapAvailable: boolean;
}

export interface MeResponse {
  authenticated: true;
  sessionId: string;
  expiresAt: number;
}

interface SignedOutResponse {
  authenticated: false;
}

export async function getSetupStatus(): Promise<SetupStatus> {
  return requestJson<SetupStatus>("/api/setup/status");
}

export async function getMe(): Promise<MeResponse | null> {
  const identity = await requestJson<MeResponse | SignedOutResponse>("/api/me");
  return identity.authenticated ? identity : null;
}

export async function login(password: string): Promise<void> {
  await requestJson("/api/login", {
    method: "POST",
    body: JSON.stringify({ password }),
  });
}

export async function setupOwner(
  token: string,
  password: string
): Promise<void> {
  await requestJson("/api/setup", {
    method: "POST",
    body: JSON.stringify({ token, password }),
  });
}

export async function logout(): Promise<void> {
  await requestJson("/api/logout", { method: "POST" });
}

export async function logoutAll(): Promise<void> {
  await requestJson("/api/logout-all", { method: "POST" });
}

export async function listHosts(): Promise<{
  hosts: import("@gpt-remote/protocol").HostSummary[];
}> {
  return requestJson("/api/hosts");
}

export async function enrollHost(code: string): Promise<unknown> {
  return requestJson("/api/hosts/enroll", {
    method: "POST",
    body: JSON.stringify({ code }),
  });
}

export interface CachedThread {
  hostId: string;
  threadId: string;
  projectId: string | null;
  title: string;
  preview: string;
  status: string;
  updatedAt: number;
  cachedAt: number;
}

export async function getCachedThreads(
  hostId: string
): Promise<CachedThread[]> {
  const result = await requestJson<{ threads: CachedThread[] }>(
    `/api/hosts/${encodeURIComponent(hostId)}/threads`
  );
  return result.threads;
}

export interface UploadedAttachment {
  id: string;
  name: string;
  mimeType: string;
  size: number;
  kind: "image" | "file";
  localPath: string;
  previewUrl: string | null;
}

async function fileToBase64(file: File): Promise<string> {
  const buffer = await file.arrayBuffer();
  const bytes = new Uint8Array(buffer);
  const chunks: string[] = [];
  const chunkSize = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    chunks.push(
      String.fromCharCode(...bytes.subarray(offset, offset + chunkSize))
    );
  }
  return btoa(chunks.join(""));
}

export async function uploadHostAttachment(
  hostId: string,
  file: File
): Promise<UploadedAttachment> {
  const dataBase64 = await fileToBase64(file);
  const result = await requestJson<{ attachment: UploadedAttachment }>(
    `/api/hosts/${encodeURIComponent(hostId)}/attachments`,
    {
      method: "POST",
      body: JSON.stringify({
        name: file.name || "attachment",
        mimeType: file.type || "application/octet-stream",
        dataBase64,
      }),
    }
  );
  return result.attachment;
}
