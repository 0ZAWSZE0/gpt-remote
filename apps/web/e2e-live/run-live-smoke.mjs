#!/usr/bin/env node

import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { WebSocket } from "ws";

const webRoot = fileURLToPath(new URL("../", import.meta.url));
const packageManager = process.platform === "win32" ? "pnpm.cmd" : "pnpm";

function notRun(reasons) {
  console.log("LIVE SMOKE: NOT RUN");
  for (const reason of reasons) console.log(`Reason: ${reason}`);
  process.exitCode = 2;
}

function fail(reason) {
  console.log("LIVE SMOKE: FAIL");
  console.log(`Reason: ${reason}`);
  process.exitCode = 1;
}

function loadConfiguration() {
  const reasons = [];
  if (process.env.GPT_REMOTE_LIVE_SMOKE !== "1") {
    reasons.push("set GPT_REMOTE_LIVE_SMOKE=1 to opt in explicitly");
  }

  const gatewayValue = process.env.GPT_REMOTE_LIVE_GATEWAY_URL?.trim();
  let gatewayUrl = null;
  if (!gatewayValue) {
    reasons.push("GPT_REMOTE_LIVE_GATEWAY_URL is required");
  } else {
    try {
      gatewayUrl = new URL(gatewayValue);
      if (!["http:", "https:"].includes(gatewayUrl.protocol)) {
        reasons.push("GPT_REMOTE_LIVE_GATEWAY_URL must use http or https");
        gatewayUrl = null;
      } else if (gatewayUrl.username || gatewayUrl.password) {
        reasons.push(
          "GPT_REMOTE_LIVE_GATEWAY_URL must not contain credentials"
        );
        gatewayUrl = null;
      } else if (
        gatewayUrl.pathname !== "/" ||
        gatewayUrl.search ||
        gatewayUrl.hash
      ) {
        reasons.push(
          "GPT_REMOTE_LIVE_GATEWAY_URL must not contain a path, query, or fragment"
        );
        gatewayUrl = null;
      }
    } catch {
      reasons.push("GPT_REMOTE_LIVE_GATEWAY_URL must be a valid URL");
    }
  }

  const password = process.env.GPT_REMOTE_LIVE_OWNER_PASSWORD;
  if (!password) reasons.push("GPT_REMOTE_LIVE_OWNER_PASSWORD is required");

  const threadId = process.env.GPT_REMOTE_LIVE_THREAD_ID?.trim();
  if (!threadId) reasons.push("GPT_REMOTE_LIVE_THREAD_ID is required");

  return {
    reasons,
    config: reasons.length === 0 ? { gatewayUrl, password, threadId } : null,
  };
}

function gatewayEndpoint(gatewayUrl, pathname) {
  const endpoint = new URL(gatewayUrl);
  endpoint.pathname = pathname;
  endpoint.search = "";
  endpoint.hash = "";
  return endpoint;
}

async function checkGatewayHealth(gatewayUrl) {
  try {
    const response = await fetch(gatewayEndpoint(gatewayUrl, "/api/health"), {
      headers: { accept: "application/json" },
      signal: AbortSignal.timeout(5_000),
    });
    if (!response.ok) return false;
    const body = await response.json();
    return body?.ok === true && body?.service === "gpt-remote-gateway";
  } catch {
    return false;
  }
}

function sessionCookie(response) {
  const cookies =
    typeof response.headers.getSetCookie === "function"
      ? response.headers.getSetCookie()
      : [response.headers.get("set-cookie")].filter(Boolean);
  for (const cookie of cookies) {
    const pair = cookie.split(";", 1)[0];
    if (pair.startsWith("gpt_remote_session=")) return pair;
  }
  return null;
}

async function authenticateOwner(gatewayUrl, password) {
  let response;
  try {
    response = await fetch(gatewayEndpoint(gatewayUrl, "/api/login"), {
      method: "POST",
      headers: {
        accept: "application/json",
        "content-type": "application/json",
      },
      body: JSON.stringify({ password }),
      signal: AbortSignal.timeout(15_000),
    });
  } catch {
    return {
      reason:
        "Owner login request failed; verify the real Gateway is reachable",
    };
  }

  if (!response.ok) {
    return {
      reason: `Owner login failed (HTTP ${response.status}); verify GPT_REMOTE_LIVE_OWNER_PASSWORD`,
    };
  }
  const cookie = sessionCookie(response);
  if (!cookie) {
    return { reason: "Owner login did not establish a Gateway session" };
  }
  return { cookie };
}

async function discoverOnlineHost(gatewayUrl, cookie) {
  let response;
  try {
    response = await fetch(gatewayEndpoint(gatewayUrl, "/api/hosts"), {
      headers: { accept: "application/json", cookie },
      signal: AbortSignal.timeout(15_000),
    });
  } catch {
    return {
      reason:
        "Codex Host discovery failed; verify the real Gateway is reachable",
    };
  }
  if (!response.ok) {
    return { reason: `Codex Host discovery failed (HTTP ${response.status})` };
  }

  let body;
  try {
    body = await response.json();
  } catch {
    return { reason: "Codex Host discovery returned an invalid response" };
  }
  const hosts = Array.isArray(body?.hosts) ? body.hosts : [];
  const online = hosts.filter(
    (host) =>
      host?.status === "online" &&
      typeof host.id === "string" &&
      typeof host.name === "string"
  );
  if (online.length === 0) {
    return {
      reason:
        "no online Codex Host; start the Host Agent for the enrolled Host",
    };
  }

  const requestedHostId = process.env.GPT_REMOTE_LIVE_HOST_ID?.trim();
  if (requestedHostId) {
    const selected = online.find((host) => host.id === requestedHostId);
    return selected
      ? { host: selected }
      : {
          reason:
            "GPT_REMOTE_LIVE_HOST_ID does not identify an online Codex Host",
        };
  }
  if (online.length > 1) {
    return {
      reason:
        "multiple online Codex Hosts; set GPT_REMOTE_LIVE_HOST_ID to choose one",
    };
  }
  return { host: online[0] };
}

class GatewayBrowserRpc {
  #socket;
  #nextId = 0;
  #pending = new Map();

  constructor(socket) {
    this.#socket = socket;
    socket.on("message", (raw) => this.#handleMessage(raw));
    socket.on("close", () => this.#rejectAll());
    socket.on("error", () => this.#rejectAll());
  }

  static async connect(gatewayUrl, cookie) {
    const endpoint = new URL(gatewayUrl);
    endpoint.protocol = endpoint.protocol === "https:" ? "wss:" : "ws:";
    endpoint.pathname = "/ws/browser";
    endpoint.search = "";
    endpoint.hash = "";

    const socket = new WebSocket(endpoint, {
      headers: { cookie },
      handshakeTimeout: 15_000,
    });
    await new Promise((resolve, reject) => {
      const timer = setTimeout(
        () => reject(new Error("WebSocket open timed out")),
        15_000
      );
      socket.once("open", () => {
        clearTimeout(timer);
        resolve();
      });
      socket.once("error", () => {
        clearTimeout(timer);
        reject(new Error("WebSocket open failed"));
      });
    });
    return new GatewayBrowserRpc(socket);
  }

  request(hostId, method, params) {
    const id = String(++this.#nextId);
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.#pending.delete(id);
        reject(new Error("Gateway RPC timed out"));
      }, 30_000);
      this.#pending.set(id, { resolve, reject, timer });
      this.#socket.send(
        JSON.stringify({ type: "rpc", id, hostId, method, params })
      );
    });
  }

  close() {
    this.#rejectAll();
    this.#socket.close();
  }

  #handleMessage(raw) {
    let message;
    try {
      message = JSON.parse(raw.toString());
    } catch {
      return;
    }
    if (message.type !== "rpc.response") return;
    const pending = this.#pending.get(String(message.id));
    if (!pending) return;
    this.#pending.delete(String(message.id));
    clearTimeout(pending.timer);
    if (message.error) pending.reject(new Error("Gateway RPC failed"));
    else pending.resolve(message.result);
  }

  #rejectAll() {
    for (const pending of this.#pending.values()) {
      clearTimeout(pending.timer);
      pending.reject(new Error("Gateway RPC connection closed"));
    }
    this.#pending.clear();
  }
}

async function verifyLivePrerequisites(gatewayUrl, cookie, host, threadId) {
  let rpc;
  try {
    rpc = await GatewayBrowserRpc.connect(gatewayUrl, cookie);
  } catch {
    return {
      reason:
        "Gateway browser connection failed; verify the real Gateway allows this client",
    };
  }

  try {
    let threadResult;
    try {
      threadResult = await rpc.request(host.id, "thread/read", {
        threadId,
        includeTurns: true,
      });
    } catch {
      return { reason: "loaded Thread is not usable on the online Codex Host" };
    }
    if (!threadResult?.thread || threadResult.thread.id !== threadId) {
      return { reason: "loaded Thread is not usable on the online Codex Host" };
    }

    let projectResult;
    try {
      projectResult = await rpc.request(host.id, "project/list", {
        limit: 100,
      });
    } catch {
      return { reason: "Codex project discovery failed on the online Host" };
    }
    if (
      !Array.isArray(projectResult?.data) ||
      projectResult.data.length === 0 ||
      typeof projectResult.data[0]?.id !== "string" ||
      typeof projectResult.data[0]?.name !== "string"
    ) {
      return {
        reason: "no saved Codex project is available on the online Host",
      };
    }

    let modelResult;
    try {
      modelResult = await rpc.request(host.id, "model/list", {});
    } catch {
      return { reason: "Codex model discovery failed on the online Host" };
    }
    const model =
      modelResult?.data?.find?.((candidate) => candidate?.isDefault) ??
      modelResult?.data?.[0];
    if (!Array.isArray(modelResult?.data) || typeof model?.id !== "string") {
      return { reason: "no Codex model is available on the online Host" };
    }

    return {
      thread: threadResult.thread,
      project: projectResult.data[0],
      model,
    };
  } finally {
    rpc.close();
  }
}

function withoutLiveEnvironment(environment) {
  const result = {};
  for (const [key, value] of Object.entries(environment)) {
    if (!key.startsWith("GPT_REMOTE_LIVE_")) result[key] = value;
  }
  return result;
}

function runProcess(command, args, options) {
  return new Promise((resolve) => {
    const child =
      process.platform === "win32"
        ? spawn(`${command} ${args.join(" ")}`, {
            cwd: options.cwd,
            env: options.env,
            stdio: ["ignore", "pipe", "pipe"],
            shell: true,
            windowsHide: true,
          })
        : spawn(command, args, {
            cwd: options.cwd,
            env: options.env,
            stdio: ["ignore", "pipe", "pipe"],
            windowsHide: true,
          });
    let output = "";
    const append = (chunk) => {
      output += chunk.toString();
      if (output.length > 2_000_000) output = output.slice(-2_000_000);
    };
    child.stdout.on("data", append);
    child.stderr.on("data", append);
    child.once("error", () => resolve({ status: 1, output }));
    child.once("close", (status) => resolve({ status: status ?? 1, output }));
  });
}

function escapedSecretVariants(value) {
  const urlEncoded = encodeURIComponent(value);
  const jsonEscaped = JSON.stringify(value).slice(1, -1);
  const jsonUnicodeEscaped = jsonEscaped.replace(/[<>&']/g, (character) => {
    return (
      String.fromCharCode(92) +
      `u${character.charCodeAt(0).toString(16).padStart(4, "0")}`
    );
  });
  const htmlEscaped = value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
  const htmlHexEscaped = value
    .replaceAll("&", "&#x26;")
    .replaceAll("<", "&#x3C;")
    .replaceAll(">", "&#x3E;")
    .replaceAll('"', "&#x22;")
    .replaceAll("'", "&#x27;");
  const lowerHexUrlEncoded = urlEncoded.replace(/%[0-9A-F]{2}/g, (escape) =>
    escape.toLowerCase()
  );

  return [
    ...new Set([
      value,
      urlEncoded,
      lowerHexUrlEncoded,
      jsonEscaped,
      jsonUnicodeEscaped,
      htmlEscaped,
      htmlHexEscaped,
    ]),
  ].filter(Boolean);
}

function redactOutput(output, secrets) {
  let sanitized = output;
  const values = secrets
    .filter((value) => typeof value === "string" && value.length > 0)
    .flatMap(escapedSecretVariants)
    .sort((left, right) => right.length - left.length);
  for (const value of values) {
    sanitized = sanitized.split(value).join("[REDACTED]");
  }
  return sanitized.replace(
    /gpt_remote_session=[^\s;]+/g,
    "gpt_remote_session=[REDACTED]"
  );
}

function printSanitizedFailure(output, secrets) {
  const sanitized = redactOutput(output, secrets).trim();
  if (!sanitized) return;
  const lines = sanitized.split(/\r?\n/);
  console.log(lines.slice(-80).join("\n"));
}

function readChildCreatedThreadId(resultPath) {
  try {
    const result = JSON.parse(readFileSync(resultPath, "utf8"));
    return typeof result?.threadId === "string" ? result.threadId : null;
  } catch {
    return null;
  }
}

function playwrightEnvironment(
  config,
  host,
  loaded,
  marker,
  outputDir,
  resultPath
) {
  return {
    ...process.env,
    GPT_REMOTE_LIVE_SMOKE: "1",
    GPT_REMOTE_LIVE_GATEWAY_URL: config.gatewayUrl.toString(),
    GPT_REMOTE_LIVE_OWNER_PASSWORD: config.password,
    GPT_REMOTE_LIVE_THREAD_ID: config.threadId,
    GPT_REMOTE_LIVE_HOST_ID: host.id,
    GPT_REMOTE_LIVE_HOST_NAME: host.name,
    GPT_REMOTE_LIVE_PROJECT_ID: loaded.project.id,
    GPT_REMOTE_LIVE_MODEL_ID: loaded.model.id,
    GPT_REMOTE_LIVE_PROMPT_MARKER: marker,
    GPT_REMOTE_LIVE_OUTPUT_DIR: outputDir,
    GPT_REMOTE_LIVE_RESULT_PATH: resultPath,
    CI: "1",
  };
}

async function main() {
  const { reasons, config } = loadConfiguration();
  if (!config) {
    notRun(reasons);
    return;
  }

  if (!(await checkGatewayHealth(config.gatewayUrl))) {
    notRun([
      "Gateway health check failed; start the real Gateway and verify GPT_REMOTE_LIVE_GATEWAY_URL",
    ]);
    return;
  }

  const authentication = await authenticateOwner(
    config.gatewayUrl,
    config.password
  );
  if (!authentication.cookie) {
    notRun([authentication.reason]);
    return;
  }

  const discovery = await discoverOnlineHost(
    config.gatewayUrl,
    authentication.cookie
  );
  if (!discovery.host) {
    notRun([discovery.reason]);
    return;
  }

  const loaded = await verifyLivePrerequisites(
    config.gatewayUrl,
    authentication.cookie,
    discovery.host,
    config.threadId
  );
  if (!loaded.thread) {
    notRun([loaded.reason]);
    return;
  }

  const typecheck = await runProcess(packageManager, ["run", "typecheck:e2e"], {
    cwd: webRoot,
    env: withoutLiveEnvironment(process.env),
  });
  if (typecheck.status !== 0) {
    fail("live smoke TypeScript gate failed");
    printSanitizedFailure(typecheck.output, []);
    return;
  }

  const marker = `gpt-remote-live-${Date.now()}-${randomUUID().slice(0, 8)}`;
  const outputDir = mkdtempSync(path.join(tmpdir(), "gpt-remote-live-smoke-"));
  const resultPath = path.join(outputDir, "live-result.json");
  const secrets = [
    config.password,
    authentication.cookie,
    config.threadId,
    discovery.host.id,
    discovery.host.name,
    loaded.project.id,
    loaded.model.id,
    marker,
  ];

  try {
    const probe = await runProcess(
      packageManager,
      [
        "exec",
        "playwright",
        "test",
        "--config",
        "playwright.live.config.ts",
        "--reporter=line",
      ],
      {
        cwd: webRoot,
        env: playwrightEnvironment(
          config,
          discovery.host,
          loaded,
          marker,
          outputDir,
          resultPath
        ),
      }
    );

    const childCreatedThreadId = readChildCreatedThreadId(resultPath);
    if (childCreatedThreadId) secrets.push(childCreatedThreadId);

    if (probe.status === 0) {
      console.log("LIVE SMOKE: PASS");
      console.log(
        "Checked: loaded Thread usability through the live Web Control Plane"
      );
      console.log(
        "Checked: prompt-created Thread reached the online Host and streamed a response"
      );
      console.log("Checked: the live completion notification was raised");
      return;
    }

    if (
      /playwright install|Executable doesn't exist|browserType\.launch/i.test(
        probe.output
      )
    ) {
      notRun([
        "Playwright Chromium is unavailable; install the browser before retrying the live smoke",
      ]);
      return;
    }

    fail("real Chromium live smoke failed");
    printSanitizedFailure(probe.output, secrets);
  } finally {
    rmSync(outputDir, { recursive: true, force: true });
  }
}

main().catch(() => {
  fail("unexpected live smoke harness failure");
});
