import { randomUUID } from "node:crypto";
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
const restartMode =
  process.env.GPT_REMOTE_FIXTURE_APP_SERVER_RESTART_MODE ?? "success";
let mode = process.env.GPT_REMOTE_FIXTURE_HOST_MODE ?? "connected-healthy";
let appServerState = {
  instanceId: `app-server-${randomUUID()}`,
  initializationState: "initialized",
  lifecycleState: "running",
  healthState: "healthy",
  failureCategory: null,
};
let restartInProgress = false;
const operations = new Map();
const clientOperations = new Map();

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
    ...appServerState,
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

function timestamp() {
  return new Date().toISOString();
}

function errorResponse(response, status, code, message, remediation) {
  response.writeHead(status, { "content-type": "application/json" });
  response.end(JSON.stringify({ error: { code, message, remediation } }));
}

function newOperation(clientOperationId, action) {
  const now = timestamp();
  return {
    id: randomUUID(),
    clientOperationId,
    serviceId: "codex-app-server",
    action,
    status: "running",
    progress: 0.1,
    message: "Nested app-server operation accepted.",
    createdAt: now,
    updatedAt: now,
  };
}

function finishOperation(operation, status, message) {
  operation.status = status;
  operation.progress = 1;
  operation.message = message;
  operation.updatedAt = timestamp();
}

function completeRestart(operation) {
  if (restartMode === "failure") {
    appServerState = {
      instanceId: null,
      initializationState: "failed",
      lifecycleState: "failed",
      healthState: "unhealthy",
      failureCategory: "app_server_start_failed",
    };
    finishOperation(
      operation,
      "failed",
      "Codex app-server replacement failed to initialize."
    );
  } else if (restartMode === "timeout") {
    appServerState = {
      ...appServerState,
      initializationState: "initialized",
      lifecycleState: "stop-timed-out",
      healthState: "unknown",
      failureCategory: null,
    };
    finishOperation(
      operation,
      "stop-timed-out",
      "App-server did not exit after stdin closed. The old generation remains observable; Restart or Force Stop Host Agent."
    );
  } else {
    appServerState = {
      instanceId: `app-server-${randomUUID()}`,
      initializationState: "initialized",
      lifecycleState: "running",
      healthState: "healthy",
      failureCategory: null,
    };
    finishOperation(
      operation,
      "succeeded",
      "Codex app-server restarted and initialized."
    );
  }
  restartInProgress = false;
}

function readBody(request) {
  return new Promise((resolve, reject) => {
    let body = "";
    request.setEncoding("utf8");
    request.on("data", (chunk) => {
      body += chunk;
      if (body.length > 16 * 1024) {
        reject(new Error("request body too large"));
        request.destroy();
      }
    });
    request.on("end", () => resolve(body));
    request.on("error", reject);
  });
}

const server = http.createServer(async (request, response) => {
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
  if (request.url === "/v1/app-server" && request.method === "GET") {
    response.end(JSON.stringify(appServerObservation()));
    return;
  }
  if (
    request.url === "/v1/app-server/operations" &&
    request.method === "POST"
  ) {
    let body;
    try {
      body = JSON.parse(await readBody(request));
    } catch {
      errorResponse(
        response,
        400,
        "invalid_operation",
        "The nested app-server operation request body is invalid.",
        "Use the ServiceOperationRequest schema without PID or process selectors."
      );
      return;
    }
    if (
      typeof body.clientOperationId !== "string" ||
      !/^[A-Za-z0-9._:-]{1,128}$/.test(body.clientOperationId) ||
      Object.keys(body).some(
        (key) => !["clientOperationId", "action", "confirmation"].includes(key)
      )
    ) {
      errorResponse(
        response,
        400,
        "invalid_operation",
        "The nested app-server operation request body is invalid.",
        "Use the ServiceOperationRequest schema without PID or process selectors."
      );
      return;
    }
    const existing = clientOperations.get(body.clientOperationId);
    if (existing) {
      response.end(JSON.stringify(operations.get(existing)));
      return;
    }
    if (!["inspect", "restart"].includes(body.action)) {
      errorResponse(
        response,
        400,
        "operation_not_supported",
        "The Host Agent supports only inspect and restart for Codex app-server.",
        "Restart or Force Stop Host Agent for unsupported nested lifecycle actions."
      );
      return;
    }
    if (body.action === "restart" && body.confirmation !== "codex-app-server") {
      errorResponse(
        response,
        400,
        "confirmation_required",
        "The nested app-server operation requires the exact confirmation value.",
        "Confirm app-server restart in the Operations App and retry."
      );
      return;
    }
    if (body.action === "inspect") {
      const operation = newOperation(body.clientOperationId, body.action);
      finishOperation(
        operation,
        "succeeded",
        "Nested app-server observation is available from GET /v1/app-server."
      );
      operations.set(operation.id, operation);
      clientOperations.set(body.clientOperationId, operation.id);
      response.writeHead(202);
      response.end(JSON.stringify(operation));
      return;
    }
    if (restartInProgress) {
      errorResponse(
        response,
        409,
        "operation_in_progress",
        "A conflicting nested app-server operation is already in progress.",
        "Wait for the current operation to finish before retrying."
      );
      return;
    }
    const operation = newOperation(body.clientOperationId, body.action);
    operations.set(operation.id, operation);
    clientOperations.set(body.clientOperationId, operation.id);
    restartInProgress = true;
    response.writeHead(202);
    response.end(JSON.stringify(operation));
    setTimeout(() => completeRestart(operation), 250);
    return;
  }
  const operationMatch = request.url.match(
    /^\/v1\/app-server\/operations\/([^/]+)$/
  );
  if (operationMatch && request.method === "GET") {
    const operation = operations.get(decodeURIComponent(operationMatch[1]));
    if (operation) {
      response.end(JSON.stringify(operation));
    } else {
      errorResponse(
        response,
        404,
        "stale_operation",
        "The requested nested app-server operation is not available.",
        "Inspect app-server state and submit a new operation if needed."
      );
    }
    return;
  }
  errorResponse(
    response,
    404,
    "invalid_operation",
    "The requested Host Agent management endpoint does not exist.",
    "Only health, app-server observation, and app-server inspect/restart are available."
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
      entries.length === 1 &&
      entries[0][0] === "type" &&
      entries[0][1] === "shutdown" &&
      currentMode() !== "ignore-shutdown"
    ) {
      shutdown();
    }
  }
  if (controlBuffer.length > 2048) {
    controlBuffer = "";
    process.exit(2);
  }
});
process.stdin.resume();
