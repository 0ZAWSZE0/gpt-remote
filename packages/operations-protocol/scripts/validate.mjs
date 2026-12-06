#!/usr/bin/env node

import { readFileSync } from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const openapi = JSON.parse(
  readFileSync(path.join(root, "openapi.json"), "utf8")
);
const websocket = JSON.parse(
  readFileSync(path.join(root, "websocket.schema.json"), "utf8")
);

function fail(message) {
  throw new Error(message);
}

function assert(condition, message) {
  if (!condition) fail(message);
}

assert(/^3\.1\./.test(openapi.openapi), "OpenAPI document must use 3.1");
assert(openapi.info?.version === "1.0.0", "Protocol version must be 1.0.0");
assert(
  openapi.components?.securitySchemes?.bearerAuth?.scheme === "bearer",
  "Session API must require bearer authentication"
);

for (const route of Object.keys(openapi.paths)) {
  assert(route.startsWith("/v1/"), `route ${route} is outside /v1`);
}

const requiredServicePaths = [
  "/v1/services",
  "/v1/services/{id}",
  "/v1/events",
  "/v1/health",
  "/v1/app-server",
];
for (const route of requiredServicePaths) {
  assert(openapi.paths[route]?.get, `${route} GET operation is required`);
}

const session = openapi.paths["/v1/session"]?.get;
assert(session, "GET /v1/session is required");
assert(
  session.security?.some((entry) => Array.isArray(entry.bearerAuth)),
  "GET /v1/session must require bearerAuth"
);
assert(
  session.parameters?.some(
    (parameter) =>
      parameter.name === "X-Operations-Protocol-Major" &&
      parameter.schema?.const === 1
  ),
  "Session handshake must declare protocol major 1"
);
assert(
  session.responses?.["426"]?.description ===
    "Unsupported operations protocol major",
  "Protocol mismatch must have a stable 426 response"
);

for (const name of ["SessionDescriptor", "SessionHandshake", "ErrorEnvelope"]) {
  const schema = openapi.components?.schemas?.[name];
  assert(schema?.type === "object", `${name} must be an object schema`);
  assert(
    schema.additionalProperties === false,
    `${name} must reject unknown fields`
  );
}

const descriptorRequired =
  openapi.components.schemas.SessionDescriptor.required ?? [];
for (const field of [
  "protocolVersion",
  "protocolMajor",
  "instanceId",
  "pid",
  "port",
  "token",
  "startedAt",
]) {
  assert(
    descriptorRequired.includes(field),
    `SessionDescriptor missing ${field}`
  );
}

const expectedEnums = {
  ServiceId: ["gateway", "host-agent", "codex-app-server"],
  LifecycleState: [
    "stopped",
    "starting",
    "running",
    "stopping",
    "stop-timed-out",
    "failed",
    "unknown",
  ],
  HealthState: ["healthy", "unhealthy", "unknown"],
  DesiredState: ["running", "stopped"],
  GatewayConnectivity: ["connected", "disconnected", "unknown"],
  AppServerInitializationState: [
    "not-started",
    "initializing",
    "initialized",
    "failed",
  ],
  StackSummary: ["healthy", "degraded", "unhealthy", "stopped", "unknown"],
  FailureCategory: [
    "gateway_unreachable",
    "gateway_invalid_response",
    "host_agent_invalid_response",
    "host_agent_unreachable",
    "host_agent_gateway_disconnected",
    "codex_cli_missing",
    "codex_not_authenticated",
    "app_server_start_failed",
    "app_server_crashed",
    "app_server_incompatible",
    "configuration_invalid",
    "insufficient_privileges",
    "unknown_failure",
  ],
  InstanceKind: ["managed", "unmanaged"],
  ServiceEventKind: ["lifecycle", "health", "process"],
  EventSeverity: ["info", "warning", "error"],
  HealthProbeResult: ["healthy", "unhealthy"],
  OperationAction: [
    "inspect",
    "start",
    "stop",
    "restart",
    "force-stop",
    "rollback",
    "start-all",
    "stop-all",
  ],
  ConfigurationAttemptStatus: [
    "awaiting-health",
    "succeeded",
    "failed",
    "interrupted",
  ],
  OperationStatus: [
    "queued",
    "running",
    "waiting-for-user-choice",
    "succeeded",
    "failed",
    "cancelled",
    "stop-timed-out",
  ],
  StackStepStatus: [
    "pending",
    "running",
    "succeeded",
    "failed",
    "skipped",
    "stop-timed-out",
    "cancelled",
  ],
  StackChoice: ["force-stop", "continue-without-gateway"],
};
for (const [name, expected] of Object.entries(expectedEnums)) {
  assert(
    JSON.stringify(openapi.components.schemas[name]?.enum) ===
      JSON.stringify(expected),
    `${name} enum does not match the frozen operations vocabulary`
  );
}

const observationRequired =
  openapi.components.schemas.ServiceObservation?.required ?? [];
for (const field of [
  "serviceId",
  "parentServiceId",
  "lifecycleState",
  "healthState",
  "desiredState",
  "gatewayConnectivity",
  "failureCategory",
  "initializationState",
  "instanceKind",
  "healthEvidence",
  "instanceId",
  "restartPolicy",
  "lastTransitionAt",
  "currentOperationId",
]) {
  assert(
    observationRequired.includes(field),
    `ServiceObservation missing ${field}`
  );
}

for (const route of [
  "/v1/services/{id}/configuration",
  "/v1/settings",
  "/v1/gateway/password",
]) {
  const pathItem = openapi.paths?.[route];
  assert(pathItem?.get, route + " GET operation is required");
  assert(pathItem?.put, route + " PUT operation is required");
  for (const operation of [pathItem.get, pathItem.put]) {
    assert(
      operation.security?.some((entry) => Array.isArray(entry.bearerAuth)),
      route + " must require bearerAuth"
    );
  }
}

for (const name of [
  "GatewayConfiguration",
  "HostAgentConfiguration",
  "ConfigurationRevision",
  "ConfigurationAttempt",
  "ServiceConfigurationState",
  "GlobalSettings",
  "GlobalSettingsState",
  "GatewayPasswordStatus",
  "GatewayPasswordUpdateRequest",
]) {
  const schema = openapi.components?.schemas?.[name];
  assert(schema?.type === "object", name + " must be an object schema");
  assert(
    schema.additionalProperties === false,
    name + " must reject unknown fields"
  );
}
assert(
  JSON.stringify(openapi.components.schemas.GatewayConfiguration.required) ===
    JSON.stringify(["port", "dataDirectory"]),
  "Gateway Configuration fields are not frozen"
);
assert(
  JSON.stringify(openapi.components.schemas.HostAgentConfiguration.required) ===
    JSON.stringify(["displayName", "codexCliPath"]),
  "Host Agent Configuration fields are not frozen"
);
assert(
  JSON.stringify(openapi.components.schemas.GlobalSettings.required) ===
    JSON.stringify([
      "healthIntervalSeconds",
      "logRetentionDays",
      "lanAddress",
      "supervisorLoginStart",
      "operationsAppLoginStart",
    ]),
  "Global Settings fields are not frozen"
);
assert(
  JSON.stringify(openapi.components.schemas.GlobalSettingsState.required) ===
    JSON.stringify(["revision", "updatedAt", "settings", "effects"]),
  "Global Settings effect state is not frozen"
);
for (const route of [
  "/v1/network-readiness/check",
  "/v1/network-readiness/latest",
]) {
  assert(openapi.paths[route], `${route} must be present`);
}
for (const name of [
  "GlobalSettingsEffects",
  "NetworkReadinessReport",
  "NetworkReadinessCheck",
  "NetworkReadinessAction",
  "NetworkReadinessState",
]) {
  const schema = openapi.components?.schemas?.[name];
  assert(schema?.type === "object", name + " must be an object schema");
  assert(
    schema.additionalProperties === false,
    name + " must reject unknown fields"
  );
}
assert(
  JSON.stringify(openapi.components?.schemas?.SettingEffectStatus?.enum) ===
    JSON.stringify(["applied", "failed", "unsupported"]),
  "Setting effect states are not frozen"
);
assert(
  JSON.stringify(openapi.components.schemas.NetworkReadinessOverall.enum) ===
    JSON.stringify(["pass", "partial", "insufficient_privileges", "fail"]),
  "Network Readiness overall states are not frozen"
);
assert(
  openapi.components.schemas.OperationAction.enum.includes("rollback"),
  "Rollback must be an explicit bounded operation"
);

for (const route of ["/v1/health", "/v1/app-server"]) {
  const operation = openapi.paths[route]?.get;
  assert(operation, `${route} GET operation is required`);
  assert(
    operation.security?.some((entry) => Array.isArray(entry.bearerAuth)),
    `${route} must require bearerAuth`
  );
}

for (const name of ["HostAgentHealth", "AppServerObservation"]) {
  const schema = openapi.components?.schemas?.[name];
  assert(schema?.type === "object", `${name} must be an object schema`);
  assert(
    schema.additionalProperties === false,
    `${name} must reject unknown fields`
  );
}
assert(
  openapi.components.schemas.HostAgentHealth.properties.service.const ===
    "gpt-remote-host-agent",
  "Host Agent management identity is not frozen"
);
assert(
  openapi.components.schemas.AppServerObservation.required.includes(
    "initializationState"
  ),
  "App-server observations must report initialization state"
);

assert(
  JSON.stringify(websocket.properties?.type?.enum) ===
    JSON.stringify(openapi.components.schemas.EventType.enum),
  "WebSocket event types must match the OpenAPI EventType enum"
);
assert(
  websocket.properties?.payload?.["x-contract-schemas"]?.snapshot ===
    "ServiceTreeSnapshot",
  "WebSocket snapshots must reference ServiceTreeSnapshot"
);

assert(
  websocket.$schema,
  "WebSocket envelope must declare a JSON Schema dialect"
);
assert(
  websocket.properties?.protocolVersion?.const === "1.0.0",
  "WebSocket envelope protocol version mismatch"
);
assert(
  websocket.properties?.sequence?.minimum === 0,
  "WebSocket envelope sequence must be non-negative"
);

console.log(
  "Operations protocol contract valid: OpenAPI 3.1 and WebSocket schema."
);
