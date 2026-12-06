import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  cpSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";

const root = path.resolve(import.meta.dirname, "..");
const readJson = (relativePath) =>
  JSON.parse(readFileSync(path.join(root, relativePath), "utf8"));
const readText = (relativePath) =>
  readFileSync(path.join(root, relativePath), "utf8");

test("contract defines the authenticated v1 session handshake", () => {
  const openapi = readJson("openapi.json");
  const session = openapi.paths["/v1/session"].get;

  assert.match(openapi.openapi, /^3\.1\./);
  assert.equal(openapi.info.version, "1.0.0");
  assert.deepEqual(session.security, [{ bearerAuth: [] }]);
  assert.equal(session.parameters[0].name, "X-Operations-Protocol-Major");
  assert.equal(session.parameters[0].schema.const, 1);
  assert.equal(
    openapi.components.schemas.SessionHandshake.properties.protocolMajor.const,
    1
  );
});

test("contract rejects unknown protocol majors and exposes stable errors", () => {
  const openapi = readJson("openapi.json");
  const errors = openapi.components.schemas.ErrorCode.enum;

  assert.ok(errors.includes("not_authorized"));
  assert.ok(errors.includes("protocol_incompatible"));
  assert.ok(errors.includes("supervisor_unavailable"));
  assert.deepEqual(
    openapi.paths["/v1/session"].get.responses["426"].description,
    "Unsupported operations protocol major"
  );
});

test("contract exposes the Gateway observation and ordered event stream seams", () => {
  const openapi = readJson("openapi.json");
  const schemas = openapi.components.schemas;

  assert.ok(openapi.paths["/v1/services"].get);
  assert.ok(openapi.paths["/v1/services/{id}"].get);
  assert.ok(openapi.paths["/v1/events"].get);
  assert.ok(schemas.ServiceTreeSnapshot);
  assert.ok(schemas.HealthEvidence);
  assert.ok(schemas.ServiceEvent);
  assert.ok(
    schemas.ServiceObservation.required.includes("healthEvidence"),
    "Gateway health evidence must be part of every observation"
  );
  assert.deepEqual(schemas.ServiceEventKind.enum, [
    "lifecycle",
    "health",
    "process",
  ]);
  assert.equal(schemas.HealthEvidence.additionalProperties, false);
  assert.equal(schemas.ServiceTreeSnapshot.additionalProperties, false);
  assert.equal(schemas.ServiceEvent.additionalProperties, false);
});

test("contract exposes confirmed, idempotent service operations and audit evidence", () => {
  const openapi = readJson("openapi.json");
  const schemas = openapi.components.schemas;
  const operations = openapi.paths["/v1/services/{id}/operations"];

  assert.ok(operations.post);
  assert.deepEqual(operations.post.security, [{ bearerAuth: [] }]);
  assert.equal(
    operations.post.requestBody.content["application/json"].schema.$ref,
    "#/components/schemas/ServiceOperationRequest"
  );
  assert.equal(
    operations.post.responses["202"].content["application/json"].schema.$ref,
    "#/components/schemas/ServiceOperation"
  );
  assert.ok(openapi.paths["/v1/operations/{id}"].get);
  assert.deepEqual(schemas.ServiceOperationRequest.required, [
    "clientOperationId",
    "action",
    "confirmation",
  ]);
  assert.equal(schemas.ServiceOperationRequest.additionalProperties, false);
  assert.equal(schemas.AuditEntry.additionalProperties, false);
  assert.deepEqual(schemas.AuditSeverity.enum, ["high"]);
  assert.ok(schemas.EventType.enum.includes("audit.entry"));

  const websocket = readJson("websocket.schema.json");
  assert.equal(
    websocket.properties.payload["x-contract-schemas"]["operation"],
    "ServiceOperation"
  );
  assert.equal(
    websocket.properties.payload["x-contract-schemas"]["audit.entry"],
    "AuditEntry"
  );

  assert.equal(
    websocket.properties.payload["x-contract-schemas"]["network.readiness"],
    "NetworkReadinessReport"
  );
});
test("contract exposes paginated durable Service Event and Audit history", () => {
  const openapi = readJson("openapi.json");
  const schemas = openapi.components.schemas;
  const events = openapi.paths["/v1/services/{id}/events"].get;
  const audit = openapi.paths["/v1/services/{id}/audit"].get;

  assert.deepEqual(events.security, [{ bearerAuth: [] }]);
  assert.deepEqual(audit.security, [{ bearerAuth: [] }]);
  assert.equal(
    events.responses["200"].content["application/json"].schema.$ref,
    "#/components/schemas/ServiceEventPage"
  );
  assert.equal(
    audit.responses["200"].content["application/json"].schema.$ref,
    "#/components/schemas/AuditEntryPage"
  );
  assert.deepEqual(schemas.ServiceEventPage.required, [
    "items",
    "nextCursor",
    "asOfSequence",
    "replayFloorSequence",
    "replayGap",
  ]);
  assert.deepEqual(schemas.AuditEntryPage.required, [
    "items",
    "nextCursor",
    "asOfSequence",
    "replayFloorSequence",
    "replayGap",
  ]);
  assert.ok(schemas.ServiceEvent.required.includes("operationId"));
  assert.ok(schemas.ServiceEvent.required.includes("clientOperationId"));
  assert.equal(schemas.ServiceEvent.additionalProperties, false);
  assert.equal(schemas.AuditEntry.additionalProperties, false);
});

test("snapshot control frames carry an explicit durable replay boundary", () => {
  const snapshot =
    readJson("openapi.json").components.schemas.ServiceTreeSnapshot;

  assert.ok(snapshot.required.includes("asOfSequence"));
  assert.ok(snapshot.required.includes("replayFloorSequence"));
  assert.ok(snapshot.required.includes("replayGap"));
  assert.equal(snapshot.properties.asOfSequence.type, "integer");
  assert.equal(snapshot.properties.replayFloorSequence.type, "integer");
  assert.equal(snapshot.properties.replayGap.type, "boolean");
});
test("contract exposes the Supervisor-only Host Agent management seams", () => {
  const openapi = readJson("openapi.json");
  const schemas = openapi.components.schemas;
  const health = openapi.paths["/v1/health"].get;
  const appServer = openapi.paths["/v1/app-server"].get;

  assert.deepEqual(health.security, [{ bearerAuth: [] }]);
  assert.deepEqual(appServer.security, [{ bearerAuth: [] }]);
  assert.equal(
    schemas.HostAgentHealth.properties.service.const,
    "gpt-remote-host-agent"
  );
  assert.ok(schemas.HostAgentHealth.required.includes("gatewayConnectivity"));
  assert.deepEqual(schemas.AppServerInitializationState.enum, [
    "not-started",
    "initializing",
    "initialized",
    "failed",
  ]);
  assert.ok(
    schemas.AppServerObservation.required.includes("initializationState")
  );
  assert.ok(
    schemas.ServiceObservation.required.includes("initializationState")
  );
  assert.equal(schemas.HostAgentHealth.additionalProperties, false);
  assert.equal(schemas.AppServerObservation.additionalProperties, false);
});

test("contract exposes Host Agent-owned app-server inspect and restart operations", () => {
  const openapi = readJson("openapi.json");
  const submit = openapi.paths["/v1/app-server/operations"].post;
  const inspect = openapi.paths["/v1/app-server/operations/{id}"].get;

  assert.deepEqual(submit.security, [{ bearerAuth: [] }]);
  assert.equal(
    submit.requestBody.content["application/json"].schema.$ref,
    "#/components/schemas/ServiceOperationRequest"
  );
  assert.equal(
    submit.responses["202"].content["application/json"].schema.$ref,
    "#/components/schemas/ServiceOperation"
  );
  assert.deepEqual(inspect.security, [{ bearerAuth: [] }]);
  assert.doesNotMatch(JSON.stringify(submit), /"pid"/i);
});
test("websocket envelope is versioned and sequence ordered", () => {
  const schema = readJson("websocket.schema.json");

  assert.equal(schema.properties.protocolVersion.const, "1.0.0");
  assert.equal(schema.properties.protocolMajor.const, 1);
  assert.equal(schema.properties.sequence.minimum, 0);
  assert.ok(schema.required.includes("sequence"));
});

test("contract freezes shared service, state, and operation vocabulary", () => {
  const schemas = readJson("openapi.json").components.schemas;

  assert.deepEqual(schemas.ServiceId.enum, [
    "gateway",
    "host-agent",
    "codex-app-server",
  ]);
  assert.deepEqual(schemas.LifecycleState.enum, [
    "stopped",
    "starting",
    "running",
    "stopping",
    "stop-timed-out",
    "failed",
    "unknown",
  ]);
  assert.deepEqual(schemas.HealthState.enum, [
    "healthy",
    "unhealthy",
    "unknown",
  ]);
  assert.deepEqual(schemas.DesiredState.enum, ["running", "stopped"]);
  assert.deepEqual(schemas.GatewayConnectivity.enum, [
    "connected",
    "disconnected",
    "unknown",
  ]);
  assert.ok(schemas.FailureCategory.enum.includes("codex_not_authenticated"));
  assert.ok(schemas.FailureCategory.enum.includes("insufficient_privileges"));
  assert.ok(
    schemas.FailureCategory.enum.includes("host_agent_invalid_response")
  );
  assert.ok(schemas.OperationAction.enum.includes("force-stop"));
  assert.ok(schemas.OperationStatus.enum.includes("waiting-for-user-choice"));
  assert.ok(schemas.ServiceObservation.required.includes("lifecycleState"));
  assert.ok(schemas.ServiceObservation.required.includes("healthState"));
  assert.ok(schemas.ServiceObservation.required.includes("desiredState"));
});

test("generated language artifacts include the frozen service vocabulary", () => {
  const rust = readText("generated/rust/operations_contract.rs");
  const dart = readText("dart/lib/operations_protocol.dart");

  for (const enumName of [
    "ServiceId",
    "LifecycleState",
    "HealthState",
    "DesiredState",
    "GatewayConnectivity",
    "FailureCategory",
    "OperationAction",
    "OperationStatus",
    "ConfigurationAttemptStatus",
  ]) {
    assert.match(rust, new RegExp(`pub enum ${enumName}`));
    assert.match(dart, new RegExp(`enum ${enumName}`));
  }
  assert.match(rust, /token", &"<redacted>"/);
  assert.match(rust, /pub struct ServiceObservation/);
  assert.match(dart, /class ServiceObservation/);
  assert.match(rust, /pub struct ServiceOperation/);
  assert.match(dart, /class ServiceOperation/);
  assert.match(rust, /pub struct ServiceOperationRequest/);
  assert.match(dart, /class ServiceOperationRequest/);
  assert.match(rust, /pub struct ServiceConfigurationState/);
  assert.match(dart, /class ServiceConfigurationState/);
  assert.match(rust, /pub struct GlobalSettingsState/);
  assert.match(dart, /class GlobalSettingsState/);
  assert.match(rust, /pub struct AuditEntry/);
  assert.match(dart, /class AuditEntry/);
  assert.match(rust, /pub struct ServiceEventPage/);
  assert.match(dart, /class ServiceEventPage/);
  assert.match(rust, /pub struct AuditEntryPage/);
  assert.match(dart, /class AuditEntryPage/);
  assert.match(rust, /pub struct HostAgentHealth/);
  assert.match(dart, /class HostAgentHealth/);
  assert.match(rust, /pub struct AppServerObservation/);
  assert.match(dart, /class AppServerObservation/);
});

test("generated Rust and Dart DTOs track the contract", () => {
  const rust = readText("generated/rust/operations_contract.rs");
  const dart = readText("dart/lib/operations_protocol.dart");

  for (const source of [rust, dart]) {
    assert.match(source, /1\.0\.0/);
    assert.match(source, /protocol_?[Mm]ajor/);
    assert.match(source, /instance_?[Ii]d/);
    assert.match(source, /started_?[Aa]t/);
  }
});

test("generator check accepts Windows checkout line endings", () => {
  const fixture = mkdtempSync(path.join(tmpdir(), "operations-protocol-"));
  try {
    const fixtureFiles = [
      "scripts/generate.mjs",
      "openapi.json",
      "websocket.schema.json",
      "generated/rust/operations_contract.rs",
      "dart/lib/operations_protocol.dart",
    ];
    for (const relativePath of fixtureFiles) {
      const destination = path.join(fixture, relativePath);
      mkdirSync(path.dirname(destination), { recursive: true });
      cpSync(path.join(root, relativePath), destination);
    }

    for (const relativePath of [
      "generated/rust/operations_contract.rs",
      "dart/lib/operations_protocol.dart",
    ]) {
      const fixturePath = path.join(fixture, relativePath);
      const crlf = readFileSync(fixturePath, "utf8").replace(/\r?\n/g, "\r\n");
      writeFileSync(fixturePath, crlf, "utf8");
    }

    const result = spawnSync(
      process.execPath,
      ["scripts/generate.mjs", "--check"],
      { cwd: fixture, encoding: "utf8", windowsHide: true }
    );
    assert.equal(result.status, 0, result.stderr);
  } finally {
    rmSync(fixture, { recursive: true, force: true });
  }
});

test("stack operations expose ordered steps and an explicit timeout choice", () => {
  const contract = readJson("openapi.json");
  const schemas = contract.components.schemas;

  assert.deepEqual(schemas.StackStepStatus.enum, [
    "pending",
    "running",
    "succeeded",
    "failed",
    "skipped",
    "stop-timed-out",
    "cancelled",
  ]);
  assert.ok(schemas.ServiceOperation.required.includes("stack"));
  assert.equal(
    schemas.ServiceOperation.properties.stack.anyOf[0].$ref,
    "#/components/schemas/StackOperationView"
  );
  assert.equal(
    schemas.StackChoicePrompt.properties.options.items.$ref,
    "#/components/schemas/StackChoice"
  );
  assert.equal(
    schemas.StackChoiceRequest.properties.choice.$ref,
    "#/components/schemas/StackChoice"
  );
  assert.ok(schemas.ErrorCode.enum.includes("unmanaged_instance_present"));
  assert.ok(schemas.ErrorCode.enum.includes("operation_not_found"));
  assert.ok(schemas.ErrorCode.enum.includes("operation_terminal"));
  assert.ok(schemas.ErrorCode.enum.includes("operation_too_late"));
  assert.ok(contract.paths["/v1/stack/operations"].post);
  assert.ok(contract.paths["/v1/operations/{id}/choice"].post);
  assert.ok(contract.paths["/v1/operations/{id}/cancel"].post);
  assert.ok(schemas.OperationCancelRequest);
  assert.equal(
    contract.paths["/v1/operations/{id}/cancel"].post.requestBody.content[
      "application/json"
    ].schema.$ref,
    "#/components/schemas/OperationCancelRequest"
  );

  const rust = readText("generated/rust/operations_contract.rs");
  const dart = readText("dart/lib/operations_protocol.dart");
  for (const source of [rust, dart]) {
    assert.match(source, /StackStepStatus/);
    assert.match(source, /StackOperationView/);
    assert.match(source, /StackChoiceRequest/);
    assert.match(source, /OperationCancelRequest/);
  }
});

test("contract exposes strict service configuration and hot global settings", () => {
  const openapi = readJson("openapi.json");
  const schemas = openapi.components.schemas;
  const serviceConfiguration = openapi.paths["/v1/services/{id}/configuration"];
  const settings = openapi.paths["/v1/settings"];

  assert.ok(serviceConfiguration.get);
  assert.ok(serviceConfiguration.put);
  assert.equal(
    serviceConfiguration.put.requestBody.content["application/json"].schema
      .oneOf.length,
    2
  );
  assert.ok(schemas.GatewayConfiguration);
  assert.ok(schemas.HostAgentConfiguration);
  assert.ok(schemas.ServiceConfigurationState);
  assert.ok(schemas.GlobalSettings);
  assert.ok(schemas.GlobalSettingsState);
  assert.equal(schemas.GatewayConfiguration.additionalProperties, false);
  assert.equal(schemas.HostAgentConfiguration.additionalProperties, false);
  assert.equal(schemas.ServiceConfigurationState.additionalProperties, false);
  assert.equal(schemas.GlobalSettings.additionalProperties, false);
  assert.ok(schemas.OperationAction.enum.includes("rollback"));
  assert.deepEqual(schemas.GatewayConfiguration.required, [
    "port",
    "dataDirectory",
  ]);
  assert.deepEqual(schemas.HostAgentConfiguration.required, [
    "displayName",
    "codexCliPath",
  ]);
  assert.deepEqual(schemas.GlobalSettings.required, [
    "healthIntervalSeconds",
    "logRetentionDays",
    "lanAddress",
    "supervisorLoginStart",
    "operationsAppLoginStart",
  ]);
  assert.deepEqual(schemas.GlobalSettingsState.required, [
    "revision",
    "updatedAt",
    "settings",
    "effects",
  ]);
  assert.deepEqual(schemas.SettingEffectStatus.enum, [
    "applied",
    "failed",
    "unsupported",
  ]);
  assert.ok(schemas.GlobalSettingsEffects);
  assert.ok(settings.get);
  assert.ok(settings.put);
});

test("contract exposes read-only Network Readiness results and remediation", () => {
  const openapi = readJson("openapi.json");
  const schemas = openapi.components.schemas;
  const check = openapi.paths["/v1/network-readiness/check"];
  const latest = openapi.paths["/v1/network-readiness/latest"];

  assert.ok(check.post);
  assert.ok(latest.get);
  assert.equal(
    check.post.responses["200"].content["application/json"].schema.$ref,
    "#/components/schemas/NetworkReadinessState"
  );
  assert.equal(
    latest.get.responses["200"].content["application/json"].schema.$ref,
    "#/components/schemas/NetworkReadinessState"
  );
  assert.deepEqual(schemas.NetworkReadinessOverall.enum, [
    "pass",
    "partial",
    "insufficient_privileges",
    "fail",
  ]);
  assert.deepEqual(schemas.NetworkReadinessCheckStatus.enum, [
    "pass",
    "partial",
    "insufficient_privileges",
    "fail",
  ]);
  assert.deepEqual(schemas.NetworkReadinessAction.required, [
    "actionId",
    "kind",
    "text",
    "command",
    "requiresElevation",
  ]);
  assert.deepEqual(schemas.NetworkReadinessReport.required, [
    "schemaVersion",
    "checkedAt",
    "input",
    "overall",
    "privilege",
    "checks",
  ]);
});

test("contract exposes bounded redacted log excerpts with reconnect metadata", () => {
  const openapi = readJson("openapi.json");
  const schemas = openapi.components.schemas;
  const logs = openapi.paths["/v1/services/{id}/logs"].get;

  assert.deepEqual(logs.security, [{ bearerAuth: [] }]);
  assert.equal(
    logs.responses["200"].content["application/json"].schema.$ref,
    "#/components/schemas/LogPage"
  );
  assert.deepEqual(schemas.LogStream.enum, ["stdout", "stderr"]);
  assert.deepEqual(schemas.LogGapReason.enum, [
    "process-restart",
    "relay-overflow",
    "supervisor-restart",
    "retention",
    "collector-lag",
  ]);
  assert.deepEqual(schemas.LogExcerpt.required, [
    "sequence",
    "serviceId",
    "stream",
    "occurredAt",
    "sourceGeneration",
    "sourceSequenceStart",
    "sourceSequenceEnd",
    "text",
    "truncated",
    "hadInvalidUtf8",
    "redactionVersion",
    "gap",
    "gapReason",
    "droppedBytes",
  ]);
  assert.deepEqual(schemas.LogPage.required, [
    "items",
    "highWaterSequence",
    "oldestRetainedSequence",
    "prunedThroughSequence",
    "gap",
    "hasMore",
    "retentionDays",
    "retentionBytes",
  ]);
  const websocket = readJson("websocket.schema.json");
  assert.equal(
    websocket.properties.payload["x-contract-schemas"]["log.excerpt"],
    "LogExcerpt"
  );

  const rust = readText("generated/rust/operations_contract.rs");
  const dart = readText("dart/lib/operations_protocol.dart");
  for (const source of [rust, dart]) {
    assert.match(source, /SettingEffectStatus/);
    assert.match(source, /NetworkReadinessReport/);
    assert.match(source, /NetworkReadinessState/);
    assert.match(source, /NetworkReadinessAction/);
    assert.match(source, /LogExcerpt/);
    assert.match(source, /LogPage/);
  }
});

test("contract exposes a Supervisor-only WebUI password operation", () => {
  const openapi = readJson("openapi.json");
  const schemas = openapi.components.schemas;
  const password = openapi.paths["/v1/gateway/password"];

  assert.ok(password.get);
  assert.ok(password.put);
  assert.deepEqual(password.get.security, [{ bearerAuth: [] }]);
  assert.deepEqual(password.put.security, [{ bearerAuth: [] }]);
  assert.equal(
    password.get.responses["200"].content["application/json"].schema.$ref,
    "#/components/schemas/GatewayPasswordStatus"
  );
  assert.equal(
    password.put.requestBody.content["application/json"].schema.$ref,
    "#/components/schemas/GatewayPasswordUpdateRequest"
  );
  assert.deepEqual(schemas.GatewayPasswordStatus.required, [
    "configured",
    "password",
  ]);
  assert.deepEqual(schemas.GatewayPasswordUpdateRequest.required, [
    "newPassword",
  ]);
  assert.equal(
    schemas.GatewayPasswordUpdateRequest.properties.currentPassword.deprecated,
    true
  );
  assert.equal(
    schemas.GatewayPasswordUpdateRequest.additionalProperties,
    false
  );
  for (const code of [
    "invalid_current_password",
    "invalid_password_payload",
    "password_too_short",
    "gateway_password_unavailable",
    "gateway_password_update_failed",
  ]) {
    assert.ok(schemas.ErrorCode.enum.includes(code));
  }

  const rust = readText("generated/rust/operations_contract.rs");
  const dart = readText("dart/lib/operations_protocol.dart");
  for (const source of [rust, dart]) {
    assert.match(source, /GatewayPasswordStatus/);
    assert.match(source, /GatewayPasswordUpdateRequest/);
    assert.match(source, /gateway-password|GATEWAY_PASSWORD|gatewayPassword/);
  }
});
