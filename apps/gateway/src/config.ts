import path from "node:path";
import { fileURLToPath } from "node:url";

const packageRoot = fileURLToPath(new URL("..", import.meta.url));

function parseInteger(value: string | undefined, fallback: number): number {
  if (!value) return fallback;
  const parsed = Number.parseInt(value, 10);
  return Number.isFinite(parsed) ? parsed : fallback;
}

export interface GatewayConfig {
  host: string;
  port: number;
  dataDir: string;
  dbPath: string;
  webDistDir: string;
  sessionDays: number;
  bootstrapTokenPath: string;
}

export function loadConfig(env: NodeJS.ProcessEnv = process.env): GatewayConfig {
  const dataDir = path.resolve(env.GPT_REMOTE_DATA_DIR ?? path.join(packageRoot, "data"));
  return {
    host: env.GPT_REMOTE_HOST ?? "0.0.0.0",
    port: parseInteger(env.GPT_REMOTE_PORT, 8787),
    dataDir,
    dbPath: path.join(dataDir, "gpt-remote.db"),
    webDistDir: path.resolve(env.GPT_REMOTE_WEB_DIST ?? path.join(packageRoot, "..", "web", "dist")),
    sessionDays: parseInteger(env.GPT_REMOTE_SESSION_DAYS, 30),
    bootstrapTokenPath: path.join(dataDir, "bootstrap-token"),
  };
}

export const gatewayPackageRoot = packageRoot;

