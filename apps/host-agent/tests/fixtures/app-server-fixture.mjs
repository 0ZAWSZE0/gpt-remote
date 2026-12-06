import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";

const mode = process.env.GPT_REMOTE_FIXTURE_APP_SERVER_MODE ?? "healthy";
const pidFile = process.env.GPT_REMOTE_FIXTURE_APP_SERVER_PID_FILE;
const restartStateFile =
  process.env.GPT_REMOTE_FIXTURE_APP_SERVER_RESTART_STATE_FILE;
const turnControlFile = process.env.GPT_REMOTE_FIXTURE_TURN_CONTROL_FILE;
let grandchild = null;
let initialized = false;
process.stderr.write("Authorization: Bearer app-server-fixture-secret\n");
process.stderr.write("  app-server-folded-secret\n");
process.stderr.write("password=app-server-password-secret\n");
process.stderr.write(
  Buffer.from([0x69, 0x6e, 0x76, 0x61, 0x6c, 0x69, 0x64, 0x3d, 0xff, 0x0a])
);

let launchNumber = 1;
if (restartStateFile) {
  let launches = 0;
  try {
    const state = JSON.parse(fs.readFileSync(restartStateFile, "utf8"));
    launches = Number.isSafeInteger(state.launches) ? state.launches : 0;
  } catch (error) {
    if (error?.code !== "ENOENT") throw error;
  }
  launchNumber = launches + 1;
  fs.mkdirSync(path.dirname(restartStateFile), { recursive: true });
  fs.writeFileSync(
    restartStateFile,
    JSON.stringify({ launches: launchNumber }),
    "utf8"
  );
}

function recordPids() {
  if (!pidFile) return;
  fs.writeFileSync(
    pidFile,
    JSON.stringify({
      appServerPid: process.pid,
      grandchildPid: grandchild?.pid ?? null,
      initialized,
      managementTokenPresent: Boolean(process.env.GPT_REMOTE_MANAGEMENT_TOKEN),
      managementPortPresent: Boolean(process.env.GPT_REMOTE_MANAGEMENT_PORT),
      supervisedPresent: Boolean(process.env.GPT_REMOTE_SUPERVISED),
      hostInstanceIdPresent: Boolean(process.env.GPT_REMOTE_INSTANCE_ID),
    }),
    "utf8"
  );
}

if (mode === "exit-before-init") {
  process.exit(22);
}
if (mode === "fail-second-start" && launchNumber >= 2) {
  process.exit(24);
}

const lines = readline.createInterface({
  input: process.stdin,
  crlfDelay: Infinity,
});
lines.on("line", (line) => {
  let message;
  try {
    message = JSON.parse(line);
  } catch (error) {
    process.stderr.write(`fixture invalid JSON: ${error.message}\n`);
    return;
  }

  if (message.method === "initialize") {
    if (mode === "hang-init") return;
    initialized = true;
    if (process.env.GPT_REMOTE_FIXTURE_TREE === "1") {
      grandchild = spawn(
        process.execPath,
        ["-e", "setInterval(() => {}, 1000)"],
        {
          stdio: "ignore",
          windowsHide: true,
        }
      );
    }
    recordPids();
    process.stdout.write(
      JSON.stringify({
        id: message.id,
        result: {
          userAgent: "codex-fixture/1.0.0",
          capabilities: {
            appServer: true,
            threadEvents: true,
          },
        },
      }) + "\n"
    );
    if (mode === "crash-after-init") {
      setTimeout(() => process.exit(23), 100);
    }
    return;
  }

  if (message.id !== undefined && message.method) {
    process.stdout.write(
      JSON.stringify({
        id: message.id,
        result: { fixture: true },
      }) + "\n"
    );
  }
});

lines.on("close", () => {
  if (mode === "ignore-stdin-close") {
    setInterval(() => {}, 1000);
    return;
  }
  if (mode === "delayed-exit") {
    setTimeout(() => process.exit(0), 500);
    return;
  }
  process.exit(0);
});
if (turnControlFile) {
  let processedLines = 0;
  setInterval(() => {
    if (!initialized) return;
    try {
      const content = fs.readFileSync(turnControlFile, "utf8");
      const lines = content
        .split(/\r?\n/)
        .map((entry) => entry.trim())
        .filter((entry) => entry.length > 0);
      while (processedLines < lines.length) {
        const nextLine = lines[processedLines];
        processedLines += 1;
        if (nextLine === "exit") {
          process.exit(25);
        }
        process.stdout.write(nextLine + "\n");
      }
    } catch (error) {
      if (error?.code !== "ENOENT") throw error;
    }
  }, 25);
}
recordPids();
