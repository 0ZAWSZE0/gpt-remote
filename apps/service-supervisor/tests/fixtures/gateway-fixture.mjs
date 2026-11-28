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

const launchLog = process.env.GPT_REMOTE_FIXTURE_LAUNCH_LOG;
if (launchLog) {
  fs.appendFileSync(
    launchLog,
    `${JSON.stringify({
      argv: process.argv.slice(1),
      host,
      port,
      instanceId: process.env.GPT_REMOTE_INSTANCE_ID ?? null,
      supervised: process.env.GPT_REMOTE_SUPERVISED ?? null,
      pid: process.pid,
      startedAt: Date.now(),
    })}
`
  );
}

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
  if (activeMode === "exit-once") {
    if (controlFile) fs.writeFileSync(controlFile, "healthy");
    response.destroy();
    process.exit(17);
  }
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
  if (process.env.GPT_REMOTE_FIXTURE_LOG_SECRET === "1") {
    process.stdout.write("Authorization: Bearer fixture-bearer-secret\n");
    process.stdout.write("  fixture-folded-secret\n");
    process.stderr.write("password=fixture-password-secret\n");
    process.stderr.write(
      Buffer.from([0x69, 0x6e, 0x76, 0x61, 0x6c, 0x69, 0x64, 0x3d, 0xff, 0x0a])
    );
  }
});

const shutdown = () => server.close(() => process.exit(0));
process.on("SIGINT", shutdown);
process.on("SIGTERM", shutdown);

let controlBuffer = "";
process.stdin.setEncoding("utf8");
process.stdin.on("data", (chunk) => {
  controlBuffer += chunk;
  while (true) {
    const newline = controlBuffer.indexOf("\n");
    if (newline === -1) break;
    const line = controlBuffer.slice(0, newline).replace(/\r$/, "");
    controlBuffer = controlBuffer.slice(newline + 1);
    let command;
    try {
      command = JSON.parse(line);
    } catch {
      continue;
    }
    const entries =
      command && typeof command === "object" ? Object.entries(command) : [];
    if (
      entries.length !== 1 ||
      entries[0][0] !== "type" ||
      entries[0][1] !== "shutdown"
    ) {
      continue;
    }
    const acceptedMode = currentMode();
    fs.writeFileSync(
      path.join(dataDir, "gateway-fixture-shutdown.json"),
      JSON.stringify(
        {
          command: "shutdown",
          mode: acceptedMode,
          accepted: true,
          exited: acceptedMode !== "ignore-shutdown",
        },
        null,
        2
      )
    );
    if (acceptedMode !== "ignore-shutdown") shutdown();
  }
  if (controlBuffer.length > 2048) {
    controlBuffer = "";
    process.exit(2);
  }
});
process.stdin.resume();
