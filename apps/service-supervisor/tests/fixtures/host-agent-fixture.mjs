import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const port = Number.parseInt(process.env.GPT_REMOTE_MANAGEMENT_PORT ?? "", 10);
const token = process.env.GPT_REMOTE_MANAGEMENT_TOKEN;
if (!Number.isSafeInteger(port) || port <= 0) {
  throw new Error("GPT_REMOTE_MANAGEMENT_PORT is required");
}
if (!token) throw new Error("GPT_REMOTE_MANAGEMENT_TOKEN is required");
const instanceId = process.env.GPT_REMOTE_INSTANCE_ID;
if (!instanceId) throw new Error("GPT_REMOTE_INSTANCE_ID is required");
const advertisedInstanceId =
  process.env.GPT_REMOTE_FIXTURE_HOST_ADVERTISED_INSTANCE_ID ?? instanceId;

const controlFile = process.env.GPT_REMOTE_FIXTURE_HOST_CONTROL_FILE;
const launchFile = process.env.GPT_REMOTE_FIXTURE_HOST_LAUNCH_FILE;
let mode = process.env.GPT_REMOTE_FIXTURE_HOST_MODE ?? "connected-healthy";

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

function appServerObservation() {
  const activeMode = currentMode();
  const common = {
    protocolVersion: "1.0.0",
    protocolMajor: 1,
    instanceId: "app-server-fixture-instance",
    userAgent: "codex-fixture/1.0.0",
    serverCapabilities: { appServer: true, threadEvents: true },
    checkedAt: new Date().toISOString(),
  };
  if (activeMode === "connected-failed") {
    return {
      ...common,
      initializationState: "failed",
      lifecycleState: "failed",
      healthState: "unhealthy",
      failureCategory: "app_server_start_failed",
      instanceId: null,
      userAgent: null,
      serverCapabilities: null,
    };
  }
  if (activeMode === "connected-initializing") {
    return {
      ...common,
      initializationState: "initializing",
      lifecycleState: "starting",
      healthState: "unknown",
      failureCategory: null,
      instanceId: null,
      userAgent: null,
      serverCapabilities: null,
    };
  }
  return {
    ...common,
    initializationState: "initialized",
    lifecycleState: "running",
    healthState: "healthy",
    failureCategory: null,
  };
}

function authorized(request, response) {
  if (request.headers.origin) {
    response.writeHead(403, { "content-type": "application/json" });
    response.end(
      JSON.stringify({
        error: {
          code: "not_authorized",
          message: "Browser Origin requests are not authorized.",
        },
      })
    );
    return false;
  }
  if (request.headers.authorization !== `Bearer ${token}`) {
    response.writeHead(401, { "content-type": "application/json" });
    response.end(
      JSON.stringify({
        error: {
          code: "not_authorized",
          message: "A valid Supervisor management token is required.",
        },
      })
    );
    return false;
  }
  if (request.headers["x-operations-protocol-major"] !== "1") {
    response.writeHead(426, { "content-type": "application/json" });
    response.end(
      JSON.stringify({
        error: {
          code: "protocol_incompatible",
          message: "The Host Agent management protocol major is incompatible.",
        },
      })
    );
    return false;
  }
  return true;
}

const server = http.createServer((request, response) => {
  if (!authorized(request, response)) return;
  response.setHeader("content-type", "application/json");
  response.setHeader("cache-control", "no-store");
  if (request.url === "/v1/health") {
    const activeMode = currentMode();
    if (activeMode === "exit-once") {
      if (controlFile) fs.writeFileSync(controlFile, "connected-healthy");
      response.end(
        JSON.stringify({
          protocolVersion: "1.0.0",
          protocolMajor: 1,
          service: "gpt-remote-host-agent",
          instanceId: advertisedInstanceId,
          agentVersion: "fixture-1.0.0",
          gatewayConnectivity: "connected",
          checkedAt: new Date().toISOString(),
        })
      );
      setTimeout(() => process.exit(19), 10);
      return;
    }
    response.end(
      JSON.stringify({
        protocolVersion: "1.0.0",
        protocolMajor: 1,
        service: "gpt-remote-host-agent",
        instanceId: advertisedInstanceId,
        agentVersion: "fixture-1.0.0",
        gatewayConnectivity: activeMode.startsWith("disconnected")
          ? "disconnected"
          : "connected",
        checkedAt: new Date().toISOString(),
      })
    );
    return;
  }
  if (request.url === "/v1/app-server") {
    response.end(JSON.stringify(appServerObservation()));
    return;
  }
  response.writeHead(404, { "content-type": "application/json" });
  response.end(
    JSON.stringify({
      error: {
        code: "invalid_operation",
        message: "The requested Host Agent management endpoint does not exist.",
      },
    })
  );
});

server.listen(port, "127.0.0.1", () => {
  if (launchFile) {
    fs.mkdirSync(path.dirname(launchFile), { recursive: true });
    fs.writeFileSync(
      launchFile,
      JSON.stringify(
        {
          argv: process.argv.slice(1),
          pid: process.pid,
          instanceId,
          managementPort: port,
          tokenPresent: true,
          gatewayUrl: process.env.GPT_REMOTE_GATEWAY_URL ?? null,
          dataDir: process.env.GPT_REMOTE_AGENT_DATA_DIR ?? null,
          codexPath: process.env.GPT_REMOTE_CODEX_PATH ?? null,
        },
        null,
        2
      )
    );
  }

  const launchLog = process.env.GPT_REMOTE_FIXTURE_HOST_LAUNCH_LOG;
  if (launchLog) {
    fs.appendFileSync(
      launchLog,
      `${JSON.stringify({
        pid: process.pid,
        instanceId,
        managementPort: port,
        startedAt: Date.now(),
      })}
`
    );
  }
  process.stdout.write(`host-agent fixture listening on 127.0.0.1:${port}\n`);
});

process.on("SIGINT", () => server.close(() => process.exit(0)));
process.on("SIGTERM", () => server.close(() => process.exit(0)));
