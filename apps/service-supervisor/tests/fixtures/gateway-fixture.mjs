import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const port = Number.parseInt(process.env.GPT_REMOTE_PORT ?? "", 10);
if (!Number.isSafeInteger(port) || port <= 0) {
  throw new Error("GPT_REMOTE_PORT is required");
}
const host = process.env.GPT_REMOTE_HOST ?? "127.0.0.1";
const dataDir = process.env.GPT_REMOTE_DATA_DIR;
if (!dataDir) throw new Error("GPT_REMOTE_DATA_DIR is required");
fs.mkdirSync(dataDir, { recursive: true });
let mode = process.env.GPT_REMOTE_FIXTURE_MODE ?? "healthy";
const grandchild =
  mode === "tree"
    ? spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], {
        stdio: "ignore",
        windowsHide: true,
      })
    : null;
fs.writeFileSync(
  path.join(dataDir, "gateway-fixture-launch.json"),
  JSON.stringify(
    {
      argv: process.argv.slice(1),
      host,
      port,
      dataDir,
      webDistDir: process.env.GPT_REMOTE_WEB_DIST ?? null,
      nodeEnv: process.env.NODE_ENV ?? null,
      instanceId: process.env.GPT_REMOTE_INSTANCE_ID ?? null,
      supervised: process.env.GPT_REMOTE_SUPERVISED ?? null,
      pid: process.pid,
      grandchildPid: grandchild?.pid ?? null,
    },
    null,
    2
  )
);

const controlFile = process.env.GPT_REMOTE_FIXTURE_CONTROL_FILE;
let healthRequests = 0;

function currentMode() {
  if (controlFile) {
    try {
      mode = fs.readFileSync(controlFile, "utf8").trim() || mode;
    } catch (error) {
      if (error?.code !== "ENOENT") throw error;
    }
  }
  return mode;
}

const server = http.createServer((request, response) => {
  if (request.url !== "/api/health") {
    response.writeHead(404, { "content-type": "application/json" });
    response.end(JSON.stringify({ ok: false, service: "gateway-fixture" }));
    return;
  }

  healthRequests += 1;
  const activeMode = currentMode();
  if (activeMode === "hang") return;
  if (activeMode === "exit") {
    response.destroy();
    process.exit(17);
  }
  response.setHeader("content-type", "application/json");
  response.setHeader("cache-control", "no-store");
  if (activeMode === "invalid-identity") {
    response.end(JSON.stringify({ ok: true, service: "not-the-gateway" }));
    return;
  }
  if (activeMode === "not-ok") {
    response.end(JSON.stringify({ ok: false, service: "gpt-remote-gateway" }));
    return;
  }
  response.end(
    JSON.stringify({
      ok: true,
      service: "gpt-remote-gateway",
      fixtureHealthRequests: healthRequests,
      instanceId: process.env.GPT_REMOTE_INSTANCE_ID ?? null,
    })
  );
});

server.listen(port, host, () => {
  process.stdout.write(`gateway fixture listening on ${host}:${port}\n`);
});

const shutdown = () => server.close(() => process.exit(0));
process.on("SIGINT", shutdown);
process.on("SIGTERM", shutdown);
