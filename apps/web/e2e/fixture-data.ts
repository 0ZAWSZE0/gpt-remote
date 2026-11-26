import type { HostSummary } from "@gpt-remote/protocol";
import type { ModelOption, Project, ThreadRecord, Turn } from "../src/types";

export const FIXTURE_NOW = Date.parse("2026-11-26T12:00:00.000Z");
const FIXTURE_NOW_SECONDS = Math.floor(FIXTURE_NOW / 1000);
const MINUTE = 60_000;
const MINUTE_SECONDS = 60;

export const FIXTURE_OWNER = {
  authenticated: true as const,
  sessionId: "fixture-owner-session",
  expiresAt: FIXTURE_NOW + 30 * 24 * 60 * MINUTE,
};

export const FIXTURE_HOST: HostSummary = {
  id: "host-fixture-001",
  name: "Fixture Codex Host",
  status: "online",
  platform: "win32",
  agentVersion: "0.1.0-fixture",
  lastSeenAt: FIXTURE_NOW,
  capabilities: [
    "project/list",
    "model/list",
    "thread/list",
    "thread/read",
    "turn/start",
    "turn/steer",
    "turn/interrupt",
  ],
};

export const FIXTURE_PROJECT: Project = {
  id: "project-fixture-001",
  name: "gpt-remote",
  roots: [{ path: "C:\\code\\gpt-remote-fixture" }],
  createdAt: FIXTURE_NOW - 30 * 24 * 60 * MINUTE,
  updatedAt: FIXTURE_NOW - 5 * MINUTE,
  recencyAt: FIXTURE_NOW - 5 * MINUTE,
};

export const FIXTURE_MODEL: ModelOption = {
  id: "gpt-5-codex",
  displayName: "GPT-5 Codex",
  description: "Deterministic release fixture model",
  isDefault: true,
  inputModalities: ["text"],
  defaultReasoningEffort: "high",
  supportedReasoningEfforts: [
    { reasoningEffort: "medium", description: "Balanced reasoning" },
    { reasoningEffort: "high", description: "Extended reasoning" },
  ],
};

const completedTurn: Turn = {
  id: "turn-fixture-complete",
  status: "completed",
  error: null,
  startedAt: FIXTURE_NOW - 8 * MINUTE,
  completedAt: FIXTURE_NOW - 7 * MINUTE,
  durationMs: MINUTE,
  items: [
    {
      id: "item-user-fixture",
      type: "userMessage",
      content: [
        { type: "text", text: "Verify the release-hardening Web UI fixture." },
      ],
    },
    {
      id: "item-assistant-fixture",
      type: "agentMessage",
      text: "The Web Control Plane is rendering from a deterministic fixture.\n\nNo Owner password, live Gateway, or Codex Host is involved.",
    },
    {
      id: "item-command-fixture",
      type: "commandExecution",
      command: "pnpm test:e2e",
      cwd: "C:\\code\\gpt-remote-fixture",
      aggregatedOutput: "6 passed (fixture)",
      exitCode: 0,
      status: "completed",
    },
    {
      id: "item-file-fixture",
      type: "fileChange",
      status: "completed",
      changes: [
        { path: "apps/web/playwright.config.ts" },
        { path: "apps/web/e2e/control-plane.spec.ts" },
      ],
    },
    {
      id: "item-artifact-fixture",
      type: "imageView",
      path: "apps/web/e2e/__screenshots__/thread-desktop-dark-1440x900.png",
      status: "completed",
    },
  ],
};

const navigationTurn: Turn = {
  id: "turn-fixture-navigation",
  status: "completed",
  error: null,
  startedAt: FIXTURE_NOW - 125 * MINUTE,
  completedAt: FIXTURE_NOW - 124 * MINUTE,
  durationMs: MINUTE,
  items: [
    {
      id: "item-navigation-assistant",
      type: "agentMessage",
      text: "This fixed Thread proves drawer navigation without contacting a Codex Host.",
    },
  ],
};

export const FIXTURE_NAVIGATION_THREAD: ThreadRecord = {
  id: "thread-fixture-navigation",
  name: "Navigation fixture",
  preview: "Navigate between deterministic Threads.",
  projectId: FIXTURE_PROJECT.id,
  cwd: FIXTURE_PROJECT.roots[0]!.path,
  model: FIXTURE_MODEL.id,
  reasoningEffort: "medium",
  status: "idle",
  createdAt: FIXTURE_NOW_SECONDS - 4 * 60 * MINUTE_SECONDS,
  updatedAt: FIXTURE_NOW_SECONDS - 2 * 60 * MINUTE_SECONDS,
  recencyAt: FIXTURE_NOW_SECONDS - 2 * 60 * MINUTE_SECONDS,
  turns: [navigationTurn],
};

export const FIXTURE_THREAD: ThreadRecord = {
  id: "thread-fixture-001",
  name: "Hermetic release fixture",
  preview: "Verify the Web Control Plane release path.",
  projectId: FIXTURE_PROJECT.id,
  cwd: FIXTURE_PROJECT.roots[0]!.path,
  model: FIXTURE_MODEL.id,
  reasoningEffort: "high",
  status: "idle",
  createdAt: FIXTURE_NOW_SECONDS - 10 * MINUTE_SECONDS,
  updatedAt: FIXTURE_NOW_SECONDS - 3 * MINUTE_SECONDS,
  recencyAt: FIXTURE_NOW_SECONDS - 3 * MINUTE_SECONDS,
  turns: [completedTurn],
};

export const FIXTURE = {
  now: FIXTURE_NOW,
  owner: FIXTURE_OWNER,
  host: FIXTURE_HOST,
  project: FIXTURE_PROJECT,
  model: FIXTURE_MODEL,
  thread: FIXTURE_THREAD,
  projects: [FIXTURE_PROJECT],
  models: [FIXTURE_MODEL],
  threads: [FIXTURE_THREAD, FIXTURE_NAVIGATION_THREAD],
} as const;
