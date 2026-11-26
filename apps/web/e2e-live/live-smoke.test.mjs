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

async function startGatewayFixture({ host, handleRpc }) {
  const server = createServer((request, response) => {
    if (request.url === "/api/health") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ ok: true, service: "gpt-remote-gateway" }));
      return;
    }
    if (request.url === "/api/login") {
      response.writeHead(200, {
        "content-type": "application/json",
        "set-cookie": "gpt_remote_session=fake-session; Path=/; HttpOnly",
      });
      response.end(JSON.stringify({ ok: true }));
      return;
    }
    if (request.url === "/api/hosts") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ hosts: [host] }));
      return;
    }
    response.writeHead(404).end();
  });
  const sockets = new WebSocketServer({ noServer: true });
  server.on("upgrade", (request, socket, head) => {
    sockets.handleUpgrade(request, socket, head, (websocket) => {
      sockets.emit("connection", websocket, request);
    });
  });
  sockets.on("connection", (socket) => {
    socket.send(
      JSON.stringify({ type: "ready", connectionId: "test", hosts: [host] })
    );
    socket.on("message", (raw) => {
      const message = JSON.parse(raw.toString());
      if (message.type !== "rpc") return;
      socket.send(
        JSON.stringify({
          type: "rpc.response",
          id: message.id,
          result: handleRpc(message),
        })
      );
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

function createFakePackageManager(lines) {
  const directory = mkdtempSync(path.join(tmpdir(), "gpt-remote-live-bin-"));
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
  const server = createServer((request, response) => {
    response.writeHead(request.url === "/api/health" ? 503 : 404, {
      "content-type": "application/json",
    });
    response.end(JSON.stringify({ error: `unavailable ${password}` }));
  });
  const gatewayUrl = await listen(server);
  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: gatewayUrl,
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
    await close(server);
  }
});

test("reports NOT RUN when Owner authentication is rejected without echoing the password", async () => {
  const password = "owner-password-sentinel-19adc7";
  const threadId = "loaded-thread-sentinel-a80b";
  const server = createServer((request, response) => {
    if (request.url === "/api/health") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ ok: true, service: "gpt-remote-gateway" }));
      return;
    }
    if (request.url === "/api/login") {
      response.writeHead(401, { "content-type": "application/json" });
      response.end(JSON.stringify({ error: `Invalid password ${password}` }));
      return;
    }
    response.writeHead(404).end();
  });
  const gatewayUrl = await listen(server);
  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: gatewayUrl,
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
    await close(server);
  }
});
test("reports NOT RUN when no Codex Host is online", async () => {
  const password = "owner-password-sentinel-53b217";
  const threadId = "loaded-thread-sentinel-ce41";
  const server = createServer((request, response) => {
    if (request.url === "/api/health") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ ok: true, service: "gpt-remote-gateway" }));
      return;
    }
    if (request.url === "/api/login") {
      response.writeHead(200, {
        "content-type": "application/json",
        "set-cookie": "gpt_remote_session=fake-session; Path=/; HttpOnly",
      });
      response.end(JSON.stringify({ ok: true }));
      return;
    }
    if (request.url === "/api/hosts") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(
        JSON.stringify({
          hosts: [
            {
              id: "offline-host-sentinel",
              name: "Offline Host sentinel",
              status: "offline",
              platform: "windows",
              agentVersion: "test",
              lastSeenAt: 1,
              capabilities: [],
            },
          ],
        })
      );
      return;
    }
    response.writeHead(404).end();
  });
  const gatewayUrl = await listen(server);
  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: gatewayUrl,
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
    await close(server);
  }
});
test("reports NOT RUN when the configured loaded Thread is not usable", async () => {
  const password = "owner-password-sentinel-c04529";
  const threadId = "loaded-thread-sentinel-71dc";
  const host = {
    id: "online-host-sentinel",
    name: "Online Host sentinel",
    status: "online",
    platform: "windows",
    agentVersion: "test",
    lastSeenAt: 1,
    capabilities: ["app-server.rpc", "event.stream"],
  };
  const server = createServer((request, response) => {
    if (request.url === "/api/health") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ ok: true, service: "gpt-remote-gateway" }));
      return;
    }
    if (request.url === "/api/login") {
      response.writeHead(200, {
        "content-type": "application/json",
        "set-cookie": "gpt_remote_session=fake-session; Path=/; HttpOnly",
      });
      response.end(JSON.stringify({ ok: true }));
      return;
    }
    if (request.url === "/api/hosts") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ hosts: [host] }));
      return;
    }
    response.writeHead(404).end();
  });
  const sockets = new WebSocketServer({ noServer: true });
  server.on("upgrade", (request, socket, head) => {
    sockets.handleUpgrade(request, socket, head, (websocket) => {
      sockets.emit("connection", websocket, request);
    });
  });
  sockets.on("connection", (socket) => {
    socket.send(
      JSON.stringify({ type: "ready", connectionId: "test", hosts: [host] })
    );
    socket.on("message", (raw) => {
      const message = JSON.parse(raw.toString());
      if (message.type !== "rpc") return;
      socket.send(
        JSON.stringify({
          type: "rpc.response",
          id: message.id,
          error: { code: -32004, message: `Thread not found: ${threadId}` },
        })
      );
    });
  });
  const gatewayUrl = await listen(server);
  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: gatewayUrl,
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
    for (const client of sockets.clients) client.terminate();
    await close(sockets);
    await close(server);
  }
});
test("reports NOT RUN when the online Host has no project for a prompt-created Thread", async () => {
  const password = "owner-password-sentinel-80f3ce";
  const threadId = "loaded-thread-sentinel-2c47";
  const host = {
    id: "online-host-project-check",
    name: "Project check Host",
    status: "online",
    platform: "windows",
    agentVersion: "test",
    lastSeenAt: 1,
    capabilities: ["app-server.rpc", "event.stream"],
  };
  const server = createServer((request, response) => {
    if (request.url === "/api/health") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ ok: true, service: "gpt-remote-gateway" }));
      return;
    }
    if (request.url === "/api/login") {
      response.writeHead(200, {
        "content-type": "application/json",
        "set-cookie": "gpt_remote_session=fake-session; Path=/; HttpOnly",
      });
      response.end(JSON.stringify({ ok: true }));
      return;
    }
    if (request.url === "/api/hosts") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ hosts: [host] }));
      return;
    }
    response.writeHead(404).end();
  });
  const sockets = new WebSocketServer({ noServer: true });
  server.on("upgrade", (request, socket, head) => {
    sockets.handleUpgrade(request, socket, head, (websocket) => {
      sockets.emit("connection", websocket, request);
    });
  });
  sockets.on("connection", (socket) => {
    socket.send(
      JSON.stringify({ type: "ready", connectionId: "test", hosts: [host] })
    );
    socket.on("message", (raw) => {
      const message = JSON.parse(raw.toString());
      if (message.type !== "rpc") return;
      let result;
      if (message.method === "thread/read")
        result = { thread: { id: threadId } };
      else if (message.method === "project/list")
        result = { data: [], nextCursor: null };
      else if (message.method === "model/list")
        result = { data: [{ id: "test-model" }], nextCursor: null };
      socket.send(
        JSON.stringify({ type: "rpc.response", id: message.id, result })
      );
    });
  });
  const gatewayUrl = await listen(server);
  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: gatewayUrl,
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
    for (const client of sockets.clients) client.terminate();
    await close(sockets);
    await close(server);
  }
});

test("redacts secrets from a failed Chromium child process at the command boundary", async () => {
  const password = "owner-password-sentinel-child-4b21";
  const threadId = "loaded-thread-sentinel-child-7e9a";
  const host = {
    id: "online-host-sentinel-child",
    name: "Child redaction Host",
    status: "online",
    platform: "windows",
    agentVersion: "test",
    lastSeenAt: 1,
    capabilities: ["app-server.rpc", "event.stream"],
  };
  const projectId = "project-sentinel-child";
  const modelId = "model-sentinel-child";
  const server = createServer((request, response) => {
    if (request.url === "/api/health") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ ok: true, service: "gpt-remote-gateway" }));
      return;
    }
    if (request.url === "/api/login") {
      response.writeHead(200, {
        "content-type": "application/json",
        "set-cookie": "gpt_remote_session=fake-session; Path=/; HttpOnly",
      });
      response.end(JSON.stringify({ ok: true }));
      return;
    }
    if (request.url === "/api/hosts") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ hosts: [host] }));
      return;
    }
    response.writeHead(404).end();
  });
  const sockets = new WebSocketServer({ noServer: true });
  server.on("upgrade", (request, socket, head) => {
    sockets.handleUpgrade(request, socket, head, (websocket) => {
      sockets.emit("connection", websocket, request);
    });
  });
  sockets.on("connection", (socket) => {
    socket.send(
      JSON.stringify({ type: "ready", connectionId: "test", hosts: [host] })
    );
    socket.on("message", (raw) => {
      const message = JSON.parse(raw.toString());
      if (message.type !== "rpc") return;
      let result;
      if (message.method === "thread/read")
        result = { thread: { id: threadId } };
      else if (message.method === "project/list") {
        result = {
          data: [{ id: projectId, name: "Redaction project" }],
          nextCursor: null,
        };
      } else if (message.method === "model/list") {
        result = { data: [{ id: modelId, isDefault: true }], nextCursor: null };
      }
      socket.send(
        JSON.stringify({ type: "rpc.response", id: message.id, result })
      );
    });
  });
  const gatewayUrl = await listen(server);
  const fakeBin = mkdtempSync(path.join(tmpdir(), "gpt-remote-live-bin-"));
  const fakeCommand = path.join(
    fakeBin,
    process.platform === "win32" ? "pnpm.cmd" : "pnpm"
  );
  const fakeScript =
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
        ].join("\r\n")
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
        ].join("\n");
  writeFileSync(fakeCommand, fakeScript);
  if (process.platform !== "win32") chmodSync(fakeCommand, 0o755);

  try {
    const result = await runLiveSmoke({
      GPT_REMOTE_LIVE_SMOKE: "1",
      GPT_REMOTE_LIVE_GATEWAY_URL: gatewayUrl,
      GPT_REMOTE_LIVE_OWNER_PASSWORD: password,
      GPT_REMOTE_LIVE_THREAD_ID: threadId,
      PATH: `${fakeBin}${path.delimiter}${process.env.PATH ?? ""}`,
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
    for (const client of sockets.clients) client.terminate();
    await close(sockets);
    await close(server);
    rmSync(fakeBin, { recursive: true, force: true });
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
