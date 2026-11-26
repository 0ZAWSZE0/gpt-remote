import { spawn } from "node:child_process";
import fs from "node:fs";
import readline from "node:readline";

const mode = process.env.GPT_REMOTE_FIXTURE_APP_SERVER_MODE ?? "healthy";
const pidFile = process.env.GPT_REMOTE_FIXTURE_APP_SERVER_PID_FILE;
let grandchild = null;
let initialized = false;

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

lines.on("close", () => process.exit(0));
recordPids();
