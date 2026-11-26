import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { WebSocketServer } from "ws";

const runnerPath = fileURLToPath(
  new URL("./run-live-smoke.mjs", import.meta.url)
);

function liveEnvironment(overrides = {}) {
  const environment = { ...process.env };
  for (const key of Object.keys(environment)) {
    if (key.startsWith("GPT_REMOTE_LIVE_")) delete environment[key];
  }
  return { ...environment, ...overrides };
}

function runLiveSmoke(overrides = {}, arguments_ = []) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [runnerPath, ...arguments_], {
      env: liveEnvironment(overrides),
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stdout = "";
    let stderr = "";
    child.stdout.setEncoding("utf8");
    child.stderr.setEncoding("utf8");
    child.stdout.on("data", (chunk) => {
      stdout += chunk;
    });
    child.stderr.on("data", (chunk) => {
      stderr += chunk;
    });
    child.once("error", reject);
    child.once("close", (status) => {
      resolve({ status, stdout, stderr });
    });
  });
}

test("reports NOT RUN with a non-zero status when live smoke is not explicitly enabled", async () => {
  const result = await runLiveSmoke();
  const output = `${result.stdout}${result.stderr}`;

  assert.equal(result.status, 2, output);
  assert.match(output, /^LIVE SMOKE: NOT RUN$/m);
  assert.match(output, /GPT_REMOTE_LIVE_SMOKE=1/);
  assert.doesNotMatch(output, /^LIVE SMOKE: PASS$/m);
});
test("reports missing live inputs without echoing supplied secrets", async () => {
  const password = "owner-password-sentinel-6f718d";
  const result = await runLiveSmoke({
    GPT_REMOTE_LIVE_SMOKE: "1",
    GPT_REMOTE_LIVE_GATEWAY_URL: "http://127.0.0.1:9",
    GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
  });
  const output = `${result.stdout}${result.stderr}`;

  assert.equal(result.status, 2, output);
  assert.match(output, /^LIVE SMOKE: NOT RUN$/m);
  assert.match(output, /GPT_REMOTE_LIVE_THREAD_ID/);
  assert.doesNotMatch(output, new RegExp(password));
  assert.doesNotMatch(output, /^LIVE SMOKE: PASS$/m);
});
async function listen(server) {
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  const address = server.address();
  if (!address || typeof address === "string") {
    throw new Error("The test Gateway did not expose a TCP address");
  }
  return `http://127.0.0.1:${address.port}`;
}

async function close(server) {
  server.closeAllConnections?.();
  await new Promise((resolve, reject) => {
    server.close((error) => (error ? reject(error) : resolve()));
  });
}

async function startGatewayFixture({
  host,
  hosts,
  health = {
    statusCode: 200,
    body: { ok: true, service: "gpt-remote-gateway" },
  },
  login = {
    statusCode: 200,
    body: { ok: true },
    setCookie: "gpt_remote_session=fake-session; Path=/; HttpOnly",
  },
  handleRpc = () => {
    throw new Error("Unexpected RPC");
  },
} = {}) {
  const hostList = hosts ?? (host ? [host] : []);
  const server = createServer((request, response) => {
    let route;
    if (request.url === "/api/health") route = health;
    else if (request.url === "/api/login") route = login;
    else if (request.url === "/api/hosts") {
      route = { statusCode: 200, body: { hosts: hostList } };
    }

    if (!route) {
      response.writeHead(404).end();
      return;
    }

    const headers = { "content-type": "application/json" };
    if (route.setCookie) headers["set-cookie"] = route.setCookie;
    response.writeHead(route.statusCode, headers);
    response.end(JSON.stringify(route.body));
  });
  const sockets = new WebSocketServer({ noServer: true });
  server.on("upgrade", (request, socket, head) => {
    sockets.handleUpgrade(request, socket, head, (websocket) => {
      sockets.emit("connection", websocket, request);
    });
  });
  sockets.on("connection", (socket) => {
    socket.send(
      JSON.stringify({ type: "ready", connectionId: "test", hosts: hostList })
    );
    socket.on("message", (raw) => {
      const message = JSON.parse(raw.toString());
      if (message.type !== "rpc") return;

      try {
        socket.send(
          JSON.stringify({
            type: "rpc.response",
            id: message.id,
            result: handleRpc(message),
          })
        );
      } catch (error) {
        socket.send(
          JSON.stringify({
            type: "rpc.response",
            id: message.id,
            error: {
              code: -32000,
              message: error instanceof Error ? error.message : String(error),
            },
          })
        );
      }
    });
  });

  return {
    gatewayUrl: await listen(server),
    async dispose() {
      for (const client of sockets.clients) client.terminate();
      await close(sockets);
      await close(server);
    },
  };
}

function onlineHost(overrides = {}) {
  return {
    id: "online-host-sentinel",
    name: "Online Host sentinel",
    status: "online",
    platform: "windows",
    agentVersion: "test",
    lastSeenAt: 1,
    capabilities: ["app-server.rpc", "event.stream"],
    ...overrides,
  };
}

function createFakePackageManager(lines, files = {}) {
  const directory = mkdtempSync(path.join(tmpdir(), "gpt-remote-live-bin-"));
  for (const [name, contents] of Object.entries(files)) {
    writeFileSync(path.join(directory, name), contents);
  }
  const command = path.join(
    directory,
    process.platform === "win32" ? "pnpm.cmd" : "pnpm"
  );
  writeFileSync(
    command,
    lines.join(process.platform === "win32" ? "\r\n" : "\n")
  );
  if (process.platform !== "win32") chmodSync(command, 0o755);
  return {
    directory,
    pathValue: `${directory}${path.delimiter}${process.env.PATH ?? ""}`,
  };
}

test("reports NOT RUN when Gateway health is unavailable", async () => {
  const password = "owner-password-sentinel-a3f11c";
  const threadId = "loaded-thread-sentinel-94bc";
  const fixture = await startGatewayFixture({
    health: {
      statusCode: 503,
      body: { error: `unavailable ${password}` },
    },
  });

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 2, output);
    assert.match(output, /^LIVE SMOKE: NOT RUN$/m);
    assert.match(output, /Gateway health check failed/);
    assert.doesNotMatch(output, new RegExp(password));
    assert.doesNotMatch(output, new RegExp(threadId));
  } finally {
    await fixture.dispose();
  }
});

test("reports NOT RUN when Owner authentication is rejected without echoing the password", async () => {
  const password = "owner-password-sentinel-19adc7";
  const threadId = "loaded-thread-sentinel-a80b";
  const fixture = await startGatewayFixture({
    login: {
      statusCode: 401,
      body: { error: `Invalid password ${password}` },
    },
  });

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 2, output);
    assert.match(output, /^LIVE SMOKE: NOT RUN$/m);
    assert.match(output, /Owner login failed \(HTTP 401\)/);
    assert.doesNotMatch(output, new RegExp(password));
    assert.doesNotMatch(output, new RegExp(threadId));
  } finally {
    await fixture.dispose();
  }
});

test("reports NOT RUN when no Codex Host is online", async () => {
  const password = "owner-password-sentinel-53b217";
  const threadId = "loaded-thread-sentinel-ce41";
  const fixture = await startGatewayFixture({
    hosts: [
      onlineHost({
        id: "offline-host-sentinel",
        name: "Offline Host sentinel",
        status: "offline",
        capabilities: [],
      }),
    ],
  });

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 2, output);
    assert.match(output, /^LIVE SMOKE: NOT RUN$/m);
    assert.match(output, /no online Codex Host/i);
    assert.doesNotMatch(output, new RegExp(password));
    assert.doesNotMatch(output, new RegExp(threadId));
    assert.doesNotMatch(output, /offline-host-sentinel/);
  } finally {
    await fixture.dispose();
  }
});

test("reports NOT RUN when the configured loaded Thread is not usable", async () => {
  const password = "owner-password-sentinel-c04529";
  const threadId = "loaded-thread-sentinel-71dc";
  const fixture = await startGatewayFixture({
    host: onlineHost(),
    handleRpc() {
      throw new Error(`Thread not found: ${threadId}`);
    },
  });

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 2, output);
    assert.match(output, /^LIVE SMOKE: NOT RUN$/m);
    assert.match(output, /loaded Thread is not usable/i);
    assert.doesNotMatch(output, new RegExp(password));
    assert.doesNotMatch(output, new RegExp(threadId));
  } finally {
    await fixture.dispose();
  }
});

test("reports NOT RUN when the online Host has no project for a prompt-created Thread", async () => {
  const password = "owner-password-sentinel-80f3ce";
  const threadId = "loaded-thread-sentinel-2c47";
  const fixture = await startGatewayFixture({
    host: onlineHost({ id: "online-host-project-check" }),
    handleRpc(message) {
      if (message.method === "thread/read") return { thread: { id: threadId } };
      if (message.method === "project/list") return { data: [], nextCursor: null };
      if (message.method === "model/list") {
        return { data: [{ id: "test-model" }], nextCursor: null };
      }
      throw new Error(`Unexpected RPC: ${message.method}`);
    },
  });

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 2, output);
    assert.match(output, /^LIVE SMOKE: NOT RUN$/m);
    assert.match(output, /no saved Codex project/i);
    assert.doesNotMatch(output, new RegExp(password));
    assert.doesNotMatch(output, new RegExp(threadId));
  } finally {
    await fixture.dispose();
  }
});

test("redacts secrets from a failed Chromium child process at the command boundary", async () => {
  const password = "owner-password-sentinel-child-4b21";
  const threadId = "loaded-thread-sentinel-child-7e9a";
  const host = onlineHost({ id: "online-host-sentinel-child" });
  const projectId = "project-sentinel-child";
  const modelId = "model-sentinel-child";
  const fixture = await startGatewayFixture({
    host,
    handleRpc(message) {
      if (message.method === "thread/read") return { thread: { id: threadId } };
      if (message.method === "project/list") {
        return {
          data: [{ id: projectId, name: "Redaction project" }],
          nextCursor: null,
        };
      }
      if (message.method === "model/list") {
        return { data: [{ id: modelId, isDefault: true }], nextCursor: null };
      }
      throw new Error(`Unexpected RPC: ${message.method}`);
    },
  });
  const fakePackageManager = createFakePackageManager(
    process.platform === "win32"
      ? [
          "@echo off",
          'if "%1"=="run" exit /b 0',
          "echo secret=%GPT_REMOTE_LIVE_OWNER_PASSWORD%",
          "echo thread=%GPT_REMOTE_LIVE_THREAD_ID%",
          "echo host=%GPT_REMOTE_LIVE_HOST_ID%",
          "echo project=%GPT_REMOTE_LIVE_PROJECT_ID%",
          "echo model=%GPT_REMOTE_LIVE_MODEL_ID%",
          "echo marker=%GPT_REMOTE_LIVE_PROMPT_MARKER%",
          "exit /b 1",
        ]
      : [
          "#!/bin/sh",
          'if [ "$1" = "run" ]; then exit 0; fi',
          'echo "secret=$GPT_REMOTE_LIVE_OWNER_PASSWORD"',
          'echo "thread=$GPT_REMOTE_LIVE_THREAD_ID"',
          'echo "host=$GPT_REMOTE_LIVE_HOST_ID"',
          'echo "project=$GPT_REMOTE_LIVE_PROJECT_ID"',
          'echo "model=$GPT_REMOTE_LIVE_MODEL_ID"',
          'echo "marker=$GPT_REMOTE_LIVE_PROMPT_MARKER"',
          "exit 1",
        ]
  );

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
      PATH: fakePackageManager.pathValue,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 1, output);
    assert.match(output, /^LIVE SMOKE: FAIL$/m);
    assert.doesNotMatch(output, /^LIVE SMOKE: PASS$/m);
    assert.doesNotMatch(output, /^LIVE SMOKE: NOT RUN$/m);
    for (const sensitiveValue of [
      password,
      threadId,
      host.id,
      projectId,
      modelId,
      /gpt-remote-live-\d+-[a-f0-9]{8}/,
    ]) {
      if (sensitiveValue instanceof RegExp) {
        assert.doesNotMatch(output, sensitiveValue);
      } else {
        assert.doesNotMatch(output, new RegExp(sensitiveValue));
      }
    }
  } finally {
    await fixture.dispose();
    rmSync(fakePackageManager.directory, { recursive: true, force: true });
  }
});

test("redacts raw, URL-encoded, JSON-escaped, and HTML-escaped secrets", async () => {
  const password = `owner&secret<"quoted">'/ plus 密`;
  const threadId = "loaded-thread-sentinel-escaped-91f4";
  const fixture = await startGatewayFixture({
    host: onlineHost({ id: "online-host-escaped-check" }),
    handleRpc(message) {
      if (message.method === "thread/read") return { thread: { id: threadId } };
      if (message.method === "project/list") {
        return {
          data: [{ id: "project-escaped-check", name: "Escaped project" }],
          nextCursor: null,
        };
      }
      if (message.method === "model/list") {
        return {
          data: [{ id: "model-escaped-check", isDefault: true }],
          nextCursor: null,
        };
      }
      throw new Error(`Unexpected RPC: ${message.method}`);
    },
  });
  const emitScript = [
    'const secret = process.env.GPT_REMOTE_LIVE_OWNER_PASSWORD ?? "";',
    'const html = secret.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll(\'"\', "&quot;").replaceAll("\'", "&#39;");',
    'const htmlHex = secret.replaceAll("&", "&#x26;").replaceAll("<", "&#x3C;").replaceAll(">", "&#x3E;").replaceAll(\'"\', "&#x22;").replaceAll("\'", "&#x27;");',
    'console.log(`raw=${secret}`);',
    'console.log(`url=${encodeURIComponent(secret)}`);',
    'console.log(`json=${JSON.stringify(secret).slice(1, -1)}`);',
    'console.log(`html=${html}`);',
    'console.log(`htmlHex=${htmlHex}`);',
    "process.exit(1);",
  ].join("\n");
  const fakePackageManager = createFakePackageManager(
    process.platform === "win32"
      ? [
          "@echo off",
          'if "%1"=="run" exit /b 0',
          `"${process.execPath}" "%~dp0emit-secret.mjs"`,
          "exit /b 1",
        ]
      : [
          "#!/bin/sh",
          'if [ "$1" = "run" ]; then exit 0; fi',
          `"${process.execPath}" "$(dirname "$0")/emit-secret.mjs"`,
          "exit 1",
        ],
    { "emit-secret.mjs": emitScript }
  );

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
      PATH: fakePackageManager.pathValue,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 1, output);
    assert.match(output, /^LIVE SMOKE: FAIL$/m);
    for (const label of ["raw", "url", "json", "html", "htmlHex"]) {
      assert.match(output, new RegExp(`^${label}=.*\[REDACTED\]`, "m"));
    }
  } finally {
    await fixture.dispose();
    rmSync(fakePackageManager.directory, { recursive: true, force: true });
  }
});

test("reports NOT RUN when the online Host has no model", async () => {
  const password = "owner-password-sentinel-model-3f7a";
  const threadId = "loaded-thread-sentinel-model-91c2";
  const host = {
    id: "online-host-model-check",
    name: "Model check Host",
    status: "online",
    platform: "windows",
    agentVersion: "test",
    lastSeenAt: 1,
    capabilities: ["app-server.rpc", "event.stream"],
  };
  const fixture = await startGatewayFixture({
    host,
    handleRpc(message) {
      if (message.method === "thread/read") return { thread: { id: threadId } };
      if (message.method === "project/list") {
        return {
          data: [{ id: "project-model-check", name: "Model check project" }],
          nextCursor: null,
        };
      }
      if (message.method === "model/list") {
        return { data: [], nextCursor: null };
      }
      throw new Error(`Unexpected RPC: ${message.method}`);
    },
  });

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 2, output);
    assert.match(output, /^LIVE SMOKE: NOT RUN$/m);
    assert.match(output, /no Codex model is available/i);
    assert.doesNotMatch(output, /^LIVE SMOKE: PASS$/m);
    assert.doesNotMatch(output, new RegExp(password));
    assert.doesNotMatch(output, new RegExp(threadId));
  } finally {
    await fixture.dispose();
  }
});

test("reports NOT RUN when Chromium is unavailable", async () => {
  const password = "owner-password-sentinel-browser-6c12";
  const threadId = "loaded-thread-sentinel-browser-42ab";
  const host = {
    id: "online-host-browser-check",
    name: "Browser check Host",
    status: "online",
    platform: "windows",
    agentVersion: "test",
    lastSeenAt: 1,
    capabilities: ["app-server.rpc", "event.stream"],
  };
  const fixture = await startGatewayFixture({
    host,
    handleRpc(message) {
      if (message.method === "thread/read") return { thread: { id: threadId } };
      if (message.method === "project/list") {
        return {
          data: [
            { id: "project-browser-check", name: "Browser check project" },
          ],
          nextCursor: null,
        };
      }
      if (message.method === "model/list") {
        return {
          data: [{ id: "model-browser-check", isDefault: true }],
          nextCursor: null,
        };
      }
      throw new Error(`Unexpected RPC: ${message.method}`);
    },
  });
  const fakePackageManager = createFakePackageManager(
    process.platform === "win32"
      ? [
          "@echo off",
          'if "%1"=="run" exit /b 0',
          "echo browserType.launch: Executable doesn't exist at C:\\Playwright\\chrome.exe",
          "exit /b 1",
        ]
      : [
          "#!/bin/sh",
          'if [ "$1" = "run" ]; then exit 0; fi',
          'echo "browserType.launch: Executable does not exist at /playwright/chrome"',
          "exit 1",
        ]
  );

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
      PATH: fakePackageManager.pathValue,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 2, output);
    assert.match(output, /^LIVE SMOKE: NOT RUN$/m);
    assert.match(output, /Playwright Chromium is unavailable/i);
    assert.doesNotMatch(output, /^LIVE SMOKE: PASS$/m);
  } finally {
    await fixture.dispose();
    rmSync(fakePackageManager.directory, { recursive: true, force: true });
  }
});

test("redacts a prompt-created Thread ID reported through the child result channel", async () => {
  const password = "owner-password-sentinel-channel-2e6d";
  const threadId = "loaded-thread-sentinel-channel-8f43";
  const createdThreadId = "created-thread-sentinel-5c09";
  const host = {
    id: "online-host-channel-check",
    name: "Channel check Host",
    status: "online",
    platform: "windows",
    agentVersion: "test",
    lastSeenAt: 1,
    capabilities: ["app-server.rpc", "event.stream"],
  };
  const fixture = await startGatewayFixture({
    host,
    handleRpc(message) {
      if (message.method === "thread/read") return { thread: { id: threadId } };
      if (message.method === "project/list") {
        return {
          data: [
            { id: "project-channel-check", name: "Channel check project" },
          ],
          nextCursor: null,
        };
      }
      if (message.method === "model/list") {
        return {
          data: [{ id: "model-channel-check", isDefault: true }],
          nextCursor: null,
        };
      }
      throw new Error(`Unexpected RPC: ${message.method}`);
    },
  });
  const fakePackageManager = createFakePackageManager(
    process.platform === "win32"
      ? [
          "@echo off",
          'if "%1"=="run" exit /b 0',
          `> "%GPT_REMOTE_LIVE_RESULT_PATH%" echo {"threadId":"${createdThreadId}"}`,
          `echo url=http://gateway.test/thread/${createdThreadId}?view=live`,
          `echo path=C:\\work\\thread\\${createdThreadId}\\index.html`,
          `echo html=id="${createdThreadId}"`,
          "exit /b 1",
        ]
      : [
          "#!/bin/sh",
          'if [ "$1" = "run" ]; then exit 0; fi',
          `printf '%s\\n' '{"threadId":"${createdThreadId}"}' > "$GPT_REMOTE_LIVE_RESULT_PATH"`,
          `echo "url=http://gateway.test/thread/${createdThreadId}?view=live"`,
          `echo "path=/work/thread/${createdThreadId}/index.html"`,
          `echo "html=<div id=\\"${createdThreadId}\\">"`,
          "exit 1",
        ]
  );

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: fixture.gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
      PATH: fakePackageManager.pathValue,
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 1, output);
    assert.match(output, /^LIVE SMOKE: FAIL$/m);
    assert.doesNotMatch(output, /^LIVE SMOKE: PASS$/m);
    assert.doesNotMatch(output, new RegExp(createdThreadId));
    assert.match(output, /url=.*\[REDACTED\]/);
    assert.match(output, /path=.*\[REDACTED\]/);
    assert.match(output, /html=.*\[REDACTED\]/);
  } finally {
    await fixture.dispose();
    rmSync(fakePackageManager.directory, { recursive: true, force: true });
  }
});
