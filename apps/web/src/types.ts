export interface ProjectRoot {
  path: string;
}

export interface Project {
  id: string;
  name: string;
  roots: ProjectRoot[];
  createdAt: number;
  updatedAt: number;
  recencyAt: number | null;
}

export interface ModelOption {
  id: string;
  displayName: string;
  description: string;
  isDefault: boolean;
  inputModalities: string[];
  defaultReasoningEffort: string;
  supportedReasoningEfforts: Array<{
    reasoningEffort: string;
    description: string;
  }>;
}

export interface ProjectListResponse {
  data: Project[];
  nextCursor: string | null;
}

export interface ModelListResponse {
  data: ModelOption[];
  nextCursor: string | null;
}

export interface ThreadRecord {
  id: string;
  name: string | null;
  preview: string;
  projectId: string | null;
  cwd: string;
  model: string | null;
  reasoningEffort: string | null;
  status: { type: string } | string;
  createdAt: number;
  updatedAt: number;
  recencyAt: number | null;
  turns?: Turn[];
}

export interface ThreadListResponse {
  data: ThreadRecord[];
  nextCursor: string | null;
}

export interface SandboxPolicyValue {
  type: string;
  writableRoots?: string[];
  networkAccess?: boolean;
  excludeTmpdirEnvVar?: boolean;
  excludeSlashTmp?: boolean;
}

export interface ThreadReadResponse {
  thread: ThreadRecord;
  approvalPolicy?: unknown;
  approvalsReviewer?: string;
  sandbox?: SandboxPolicyValue;
  externalWriter?: boolean;
}

export interface UserInput {
  type: string;
  text?: string;
  url?: string;
  path?: string;
}

export interface ThreadItem {
  id: string;
  type: string;
  text?: string;
  content?: UserInput[];
  summary?: string[];
  command?: string;
  cwd?: string;
  aggregatedOutput?: string | null;
  exitCode?: number | null;
  status?: string;
  changes?: unknown[];
  [key: string]: unknown;
}

export interface Turn {
  id: string;
  status: string;
  items: ThreadItem[];
  error: unknown;
  startedAt?: number | null;
  completedAt?: number | null;
  durationMs?: number | null;
}

export interface TurnStartResponse {
  turn: Turn;
}

export interface ThreadStartResponse {
  thread: ThreadRecord;
  model: string;
  cwd: string;
  reasoningEffort: string | null;
}

export interface ServerRequest {
  id: string;
  hostId: string;
  method: string;
  params: Record<string, unknown>;
  receivedAt: number;
}
