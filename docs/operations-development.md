# Operations Development

Ticket 01 establishes the local Operations runtime contract and toolchain. The Operations App connects only to the current Owner's loopback Service Supervisor; it does not proxy through the Gateway or use the LAN.

## Toolchain

- Flutter `3.50.0`
- Dart `3.14.0`
- Rust `1.100+`
- Windows desktop build support in Visual Studio 2022

Use `scripts/flutter.ps1`, not an ambient Flutter installation. The wrapper resolves `FLUTTER_ROOT` first and otherwise uses `D:\tools\flutter`. It refuses any Flutter/Dart version other than the pinned versions above.

```powershell
pnpm operations:pub-get
pnpm operations:format
pnpm operations:analyze
pnpm operations:app:test
pnpm operations:build
```

The full repository gate runs those checks plus the Supervisor and protocol checks:

```powershell
pnpm verify
```

## Packaging

The per-user release is built with Inno Setup and the pinned toolchain. Inno Setup is a build-time dependency only; use the user-local compiler if it is not already available:

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/package-windows.ps1 -ProvisionInno
```

The wrapper builds the Gateway and Web Control Plane, the Rust Supervisor and recovery helper, Host Agent, and the Flutter Operations App. It stages the complete immutable payload under `output/windows/stage/versions/<version>/` and bundles the pinned Node `v22.23.5` runtime at `node/node.exe`. The Gateway production tree is deployed with the hoisted node linker so it has no links back to the developer workspace. Codex remains an external Owner-managed executable; it is never copied into the payload.

The installer target is `%LOCALAPPDATA%\Programs\GPT Remote Operations`. It uses only HKCU and writes no Program Files data, requests no elevation, and never changes Windows Firewall rules. The stable identities are:

- Start Menu shortcut and runtime AUMID: `GPTRemote.Operations`.
- Recovery URI: `gptremote-recovery://start` and `gptremote-recovery://restart`; other URI verbs are rejected.
- Current-user Task Scheduler tasks: `Service Supervisor` and `Operations App` under `GPT Remote Operations\<SID>`.
- Single-instance mutex: `Local\GPTRemote.Operations`.

The active version is selected by `active-version.json` at the install root. Mutable data remains under `%LOCALAPPDATA%\GPT Remote Operations`, outside the versioned install payload. The installer registers the login task and both current-user task definitions through the recovery helper, creates the Start Menu shortcuts, and registers the fixed URI handler and AUMID identity. The Operations App is launched by the shortcut; the Supervisor is launched by its current-user task or the recovery `start`/restart verbs.

Normal upgrade preflight reads the package manifests and Supervisor database schema compatibility only. It never opens, hashes, validates, backs up, restores, or modifies the Gateway SQLite database or its data directory. The only Gateway database access is the separate, explicitly confirmed one-time legacy migration path.

Useful release commands:

```powershell
# Build and print the artifact hash
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/package-windows.ps1

# Install a built artifact for the current user
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/install-windows.ps1 -InstallerPath output\installer\GPT-Remote-Operations-0.1.0-x64.exe

# Remove the application while preserving operational data
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/uninstall-windows.ps1
```

The fresh-install acceptance harness uses a disposable test root and an empty Node/Rust PATH, starts the installed Supervisor with a fixture Codex app-server, approves a real fresh Host enrollment through the Gateway setup APIs, checks the Service Tree and single-instance behavior, captures the Flutter-rendered page, compares firewall snapshots, and removes its tasks, shortcuts, registry identities, and install tree:

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/smoke-install-windows.ps1 -KeepArtifacts
```

The screenshot hook is opt-in through `GPT_REMOTE_OPERATIONS_SMOKE_SCREENSHOT`; normal application launches do not write screenshots.

## Protocol

`packages/operations-protocol` is the single source of truth:

- `openapi.json`: OpenAPI 3.1 REST contract.
- `websocket.schema.json`: ordered WebSocket envelope schema.
- `generated/rust/operations_contract.rs`: generated Rust DTOs and enums.
- `dart/lib/operations_protocol.dart`: generated Dart DTOs and enums.

Regenerate after contract changes and commit the generated files:

```powershell
pnpm operations:protocol:generate
pnpm operations:protocol:check
pnpm operations:protocol:test
```

Unknown protocol majors are rejected. Generated DTOs reject unknown fields.

## Root Service Control

The Supervisor accepts bounded Service Operations through:

```text
POST /v1/services/{gateway|host-agent}/operations
GET  /v1/operations/{id}
POST /v1/operations/{id}/cancel
```

Every request includes a client-generated `clientOperationId`. Reusing that ID for the same service and action returns the original server operation; reusing it for a different request is rejected. Per-service mutation requests conflict with `operation_in_progress` rather than racing.

The Gateway and Host Agent share the same root-service state machine. Stop and Restart require the exact service ID as confirmation. Force Stop requires the stronger `force-stop:<service-id>` phrase in the app and records a high-severity Audit Entry. Start and Restart report success only after the replacement instance reaches the healthy threshold. A health timeout leaves the process running for inspection. Normal Stop waits 15 seconds and reports `stop-timed-out` without killing; Force Stop is the only path that terminates the Job Object process tree.

Normal shutdown uses the Supervisor-owned stdin pipe and the fixed command:

```json
{ "type": "shutdown" }
```

The Gateway and Host Agent reject malformed, unknown, oversized, or extra-field control lines. There is no API, PID, process-name, shell, or arbitrary-command control path.

For fast Windows fixture tests, `GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS` and `GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS` override Gateway windows; the `GPT_REMOTE_OPERATIONS_HOST_AGENT_START_TIMEOUT_MS` and `GPT_REMOTE_OPERATIONS_HOST_AGENT_STOP_TIMEOUT_MS` equivalents cover Host Agent windows. `GPT_REMOTE_OPERATIONS_APP_SERVER_RESTART_TIMEOUT_MS` overrides the nested app-server graceful-stop window while preserving the same timeout behavior.

Service Operation records are durable in `service_operation` (migration `8`), while Stack Operation records remain in `stack_operation` (migration `2`). Each record keeps its `clientOperationId` idempotency key. On startup, queued or running Service Operations and unfinished Stack Operations are marked failed rather than resumed or executed again; replaying the same client operation ID returns that terminal record. Service Events, Audit Entries, and Log Excerpts remain durable and consume the same persisted sequence counter.

Cancellation is a best-effort, pre-mutation request. `POST /v1/operations/{id}/cancel` succeeds only while the Supervisor still owns the operation in its reversible pre-mutation phase. Once a process/control request has been claimed, the endpoint returns `409 operation_too_late`; terminal operations return `409 operation_terminal`; unknown IDs return `404 operation_not_found`. A successful cancellation records no process mutation and never claims that an in-flight or completed mutation was stopped. The cancellation claim registry is session-local because interrupted work is failed during startup recovery.

## Service Configuration

The only editable startup fields are:

- Gateway: `port` and `dataDirectory`.
- Host Agent: `displayName` and `codexCliPath`.
- Codex app-server: no independent fields; it inherits the Host Agent Codex CLI path.
- Global hot settings: `healthIntervalSeconds`, `logRetentionDays`, `lanAddress`, `supervisorLoginStart`, and `operationsAppLoginStart`.

Requests reject unknown fields, arbitrary arguments, environment maps, command snippets, relative paths, and unsupported service IDs. The Codex CLI path must be an existing absolute file. Gateway data directories must be absolute, non-root directories without `.` or `..` components. LAN addresses are accepted only when they are explicit RFC1918 IPv4 literals.

```text
GET /v1/services/{gateway|host-agent}/configuration
PUT /v1/services/{gateway|host-agent}/configuration
GET /v1/settings
PUT /v1/settings
POST /v1/services/{gateway|host-agent}/operations  # action = rollback
```

Configuration revisions are immutable. Saving a complete revision updates only `pending`. The pointers have distinct meanings:

- `pending`: validated configuration awaiting a restart.
- `active`: the revision handed to the latest process generation, including a failed health candidate.
- `applied`: the last revision that completed a healthy restart.
- `lastKnownGood`: the revision selected by explicit rollback. Initially it equals `applied`.

`restartRequired` is computed as true only when Pending differs from Active and the service has a live process. A successful Start or Restart that carries Pending atomically records the attempt, promotes Applied and Last Known Good, and clears Pending. A failed health attempt leaves Active and Pending on the candidate, preserves Applied and Last Known Good, and exposes a failed-attempt banner with `gateway_invalid_response`, `host_agent_unreachable`, or the applicable category.

Rollback never happens automatically. The Owner confirms `rollback`, the Supervisor selects Last Known Good as Pending, stops the failed generation gracefully, starts the complete LKG revision, and promotes it only after health succeeds. The operation emits a high-severity Audit Entry.

Supervisor schema migrations `1` through `4` remain stable: they own Desired State/recovery, Stack Operations, configuration/settings, and the durable journal. Migration `5` owns the redacted log-retention ledger; migration `6` owns notification suppression. The migration runner applies any missing numbered entry rather than assuming contiguous versions.

## Global Settings and Network Readiness

Migration `7` owns the ticket 13 additions: `app_settings.operations_app_login_start`, `network_readiness_result`, and `network_readiness_latest`. It does not renumber versions `1` through `6`; migrations `5` and `6` remain the log-retention and notification-suppression migrations. The migration runner applies missing numbered entries, so a database that has the ticket 09 journal can upgrade without losing its stream cursor or Desired State.

Global settings remain hot settings rather than restartable Service Configuration revisions. `GET /v1/settings` and `PUT /v1/settings` return the persisted settings plus explicit effect evidence:

- `healthIntervalSeconds`: validated to 5-60 seconds and applied immediately to steady probes. The stale threshold is raised when necessary so it cannot be shorter than the probe interval plus timeout and grace.
- `logRetentionDays`: validated to 1-7 days and persisted. The saved value drives both prune-on-append and the hourly redacted Log Excerpt retention sweep; the settings response reports `applied` only because that enforcement is active.
- `lanAddress`: null or an explicit RFC1918 IPv4 literal. Public, wildcard, loopback, and malformed addresses are rejected; no adapter is guessed.
- `supervisorLoginStart`: toggles the fixed current-user `Service Supervisor` task's AtLogOn trigger. It never stores a password, changes the principal away from `InteractiveToken`, requests elevation, removes the task, or changes its manual `Run` capability.
- `operationsAppLoginStart`: defaults to false and toggles the fixed current-user `Operations App` task's AtLogOn trigger with the same restrictions.

If an explicit `GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS` runtime override is present, that schedule remains authoritative for the process. The persisted health interval is still validated and stored, but its effect reports `unsupported` for that process instead of silently overriding the explicit schedule. Without the override, saved health settings apply immediately to new and existing probe loops.

Network Readiness is manual and read-only:

```text
POST /v1/network-readiness/check
GET  /v1/network-readiness/latest
```

The Supervisor invokes the packaged `scripts/Test-LanReadiness.ps1 -OutputFormat Json` with the saved LAN address, Gateway port, and fixed timeout. It uses `powershell.exe` with fixed arguments and no shell, hidden-window creation, a 30-second process timeout, and bounded stdout/stderr reads. Oversized output terminates the process; it is not buffered without limit.

The PowerShell preflight uses the configured address to inspect the intended interface and returns only structured evidence. The Supervisor validates schema version, input echo, timestamp, check IDs, duplicate checks, failure-category/remediation consistency, overall aggregation, and bounded redacted summaries before persisting. The report maps to `pass`, `partial`, `insufficient_privileges`, or `fail`; non-pass checks must include a failure category and a `Next:` remediation action. Standard users receive `insufficient_privileges` where firewall evidence cannot be trusted and are told to rerun from a separate elevated PowerShell.

The check does not call `configure-firewall.ps1`, create/remove/modify firewall rules, change network profiles, start the Gateway, guess an adapter, or request UAC. The latest result is persisted with a stable hash of the preflight schema version, LAN address, and Gateway port; changing either input marks the latest result `stale`. The Operations App renders overall and per-check PASS, partial, insufficient-privilege, and failure states separately, including remediation commands and the no-auto-elevation warning.

## Desired State, Recovery, and Unmanaged Instances

The Supervisor owns `%LOCALAPPDATA%\GPT Remote Operations\data\supervisor.db`. It opens and migrates this SQLite database before publishing the session descriptor. The database is separate from Gateway data and persists Desired State, recovery-attempt timestamps, the recovery-exhausted marker, stable-health evidence, immutable Service Configuration revisions and pointers, configuration attempts, hot global settings, the global stream sequence, durable Service Events, durable Audit Entries, and Windows notification suppression/delivery state.

`GPT_REMOTE_OPERATIONS_DATA_DIR` overrides the database directory. When `GPT_REMOTE_OPERATIONS_RUNTIME_DIR` is set without a data-directory override, the isolated `<runtime-dir>\data` directory is used for tests.

At startup the Supervisor reconciles Gateway first. Host Agent starts only after Gateway is healthy, and both roots auto-start only when their persisted Desired State is `running`. Owner Stop persists `stopped` before sending the graceful shutdown command, so a Supervisor restart does not restart an owner-stopped service.

Unexpected Gateway and Host Agent exits use the fixed 5, 15, and 30 second retry delays, with at most three attempts in a rolling ten-minute window. Ten continuous healthy minutes clear the window. Automatic recovery never changes Desired State and never applies to the nested Codex app-server. Fixture tests may override recovery timing with:

```text
GPT_REMOTE_OPERATIONS_RECOVERY_DELAYS_MS=5000,15000,30000
GPT_REMOTE_OPERATIONS_RECOVERY_WINDOW_MS=600000
GPT_REMOTE_OPERATIONS_RECOVERY_HEALTHY_RESET_MS=600000
```

A matching Gateway or Host Agent process that is already listening on the configured endpoint is marked `unmanaged`. The Supervisor observes it but does not adopt, stop, or duplicate it. Mutating controls are rejected with `unmanaged_instance_present`.

## Login Startup and Supervisor Recovery

The Service Supervisor and fixed recovery helper are Windows GUI-subsystem release binaries. The current-user Task Scheduler adapter registers `Service Supervisor` under the current SID's `GPT Remote Operations` folder with an AtLogOn trigger, a ten-second delay, `IgnoreNew`, unlimited runtime, and `InteractiveToken` logon. It never stores a Windows password and never requests elevation. The task action is the absolute installed Supervisor executable with no arguments; ticket 13 toggles the trigger while leaving the task registered and manually runnable. A second fixed `Operations App` current-user task uses the same InteractiveToken, no-credential, least-privilege boundary and defaults to a disabled AtLogOn trigger.

The fixed control endpoint is a current-user-only named pipe:

```text
\\.\pipe\GPTRemoteOperations.<current-user-SID>.supervisor-control
```

It accepts only the fixed JSON verbs `status`, `shutdown`, and `restart`; restart and shutdown must include the exact current instance ID. Unknown fields, unknown verbs, oversized frames, stale instance IDs, and invalid identities fail closed. The pipe is independent of the loopback HTTP API, so confirmed recovery can proceed while the API is unresponsive. It never exposes PID, process name, shell, or arbitrary command control. A control-pipe timeout or Supervisor shutdown timeout is returned without force-terminating the process.

`gpt-remote-operations-recovery.exe` provides the fixed `register`, `remove`, `start`, `restart`, and `status` verbs. The release installer will register the stable `gptremote-recovery://` URI to this helper; the Operations App only launches that fixed URI and never starts a process directly. Test adapters use a unique task name and temporary runtime directory. The `GPT_REMOTE_OPERATIONS_RUNTIME_DIR` test override also isolates named pipes and named mutexes between process-fixture tests; production uses fixed current-user names.

After a controlled restart, Supervisor startup opens and migrates SQLite, acquires the current-user mutex, publishes a fresh descriptor, reconciles Gateway first, waits for Gateway health, and only then starts Host Agent. The previous Supervisor's Job Objects close with the process, so managed descendants do not survive the restart. The Operations App shows a confirmed Restart Supervisor action for stale or unavailable sessions, a Start Supervisor action when no session exists, and polls the fixed recovery status file for actionable task failures.

## Durable Events and Audit History

Migration version 4 adds the Supervisor journal without renumbering the earlier migration slots. `stream_sequence` is the single persisted cursor authority shared by live observation, operation, Service Event, Audit Entry, and future journal domains. A retained deletion never rewinds that counter.

Only Service Events and Audit Entries are replayable in ticket 09. The snapshot is always current; an observation or operation missed while disconnected is represented by that snapshot rather than replayed as stale state. The WebSocket snapshot has envelope sequence 0, is cursor-neutral in Flutter, and carries:

- `asOfSequence`: highest sequence assigned when the snapshot was captured.
- `replayFloorSequence`: highest sequence removed by retention.
- `replayGap`: whether the requested cursor predates retained durable history.

After the snapshot, the Supervisor replays retained Service Events and Audit Entries with `after < sequence <= asOfSequence` in ascending order. A lagged live broadcast closes the socket so the client reconnects with its last cursor instead of silently skipping data. Flutter ignores non-snapshot envelopes whose sequence is not greater than the last accepted sequence.

Durable history APIs are:

```text
GET /v1/services/{id}/events?after=<cursor>&limit=50
GET /v1/services/{id}/audit?after=<cursor>&limit=50
```

Event filters are `severity`, `failureCategory`, `kind`, and `operationId`. Audit filters are `severity`, `outcome`, `action`, and `operationId`. Page size is limited to 1-200; `nextCursor` is null on the final page. The service detail panel provides event/audit tabs, filters, pagination, and an explicit retention-gap notice.

Messages and structured payload fields are redacted before the SQLite insert and therefore before WebSocket publication. The journal records `redaction_version = 1`. Service Events retain for seven days or 10,000 rows, whichever limit is reached first. Audit Entries retain for 90 days or 20,000 rows. Pruning updates `replay_floor_sequence` in the same transaction.

## Windows Failure Notifications

The Service Supervisor owns the Windows failure-notification policy. It emits at most one candidate when a Managed Service lifecycle enters `failed`, or when health transitions to `unhealthy` after three consecutive failed probes. A combined `failed` plus `unhealthy` update is coalesced, and `unknown`, `stale`, `stopped`, `stop-timed-out`, owner-stop, and Gateway Connectivity changes never trigger a toast.

Suppression is keyed by `(service_id, failure_category)` and lasts 15 minutes. Different services or Failure Categories remain independent. A transition to `healthy` deletes every suppression row for that service. A missing Failure Category uses `unknown_failure`. The suppression reservation is written before dispatch so concurrent transitions cannot duplicate a toast; a pending reservation becomes `delivery_unknown` after Supervisor restart and is not automatically resent.

Migration version `5` owns `service_log_retention`; migration version `6` owns `notification_suppression`. Delivery outcomes are also appended as Service Events, so a missing shortcut, disabled notification setting, WinRT failure, queue saturation, or other worker failure leaves durable evidence without propagating an error into service recovery.

The stable toast identity is `GPTRemote.Operations` (`TOAST_APP_USER_MODEL_ID`). The per-user installer must create the Start Menu shortcut with `System.AppUserModel.ID` set to that value and register the matching current-user `Software\Classes\AppUserModelId` display identity. The production Supervisor never creates or removes that identity. Toast delivery runs on a dedicated bounded OS worker with COM/WinRT initialized on that thread, so it remains available when the Flutter Operations App is closed and cannot block the Supervisor state machine.

Notification policy coverage runs with:

```powershell
cargo test --manifest-path apps/service-supervisor/Cargo.toml --test notifications
```

The real Windows smoke uses a unique temporary AUMID, a temporary Start Menu shortcut, and temporary current-user registration keys, then asserts that the toast appears in Windows notification history. It requires an interactive Owner session:

```powershell
$env:GPT_REMOTE_TOAST_SMOKE_HOLD_SECS = "8"
cargo test --manifest-path apps/service-supervisor/Cargo.toml --lib notifications::windows_tests::real_windows_toast_smoke_with_temporary_identity -- --ignored --nocapture
```

## Session Descriptor

The Supervisor publishes:

```text
%LOCALAPPDATA%\GPT Remote Operations\run\supervisor-session.json
```

The descriptor contains the protocol version, instance ID, PID, random loopback port, per-session bearer token, and start time. Its DACL is protected and grants only the current Owner and `SYSTEM`. The token must never be displayed or logged.

The Supervisor appends redacted process logs to `%LOCALAPPDATA%\GPT Remote Operations\logs\supervisor.log`. The Operations App opens only this fixed path through its Windows runner; when the Supervisor is unavailable, the connection view offers `打开 Supervisor 日志` and does not accept an arbitrary path from the renderer.

The Operations App validates the descriptor before connecting, uses `127.0.0.1` directly with proxy resolution disabled, requires the bearer token, and verifies that the handshake instance, PID, and start time match the descriptor. A stale descriptor is therefore never followed blindly.

## Host Agent Management Observation

The Supervisor creates a fresh loopback management port and bearer token for each Host Agent Managed Instance. It injects them only into that child process:

- `GPT_REMOTE_MANAGEMENT_PORT`
- `GPT_REMOTE_MANAGEMENT_TOKEN`
- `GPT_REMOTE_INSTANCE_ID`

The Host Agent binds only `127.0.0.1`. Its authenticated management surface exposes `GET /v1/health`, `GET /v1/app-server`, `GET /v1/app-server/logs`, `POST /v1/app-server/operations`, and `GET /v1/app-server/operations/{id}`. All require the injected bearer token and operations protocol major; Browser `Origin` requests fail closed. These routes are not Gateway capabilities and must never be added to the Gateway relay allowlist.

Host Agent health is based on the loopback management endpoint. `gatewayConnectivity` is independent: a disconnected Gateway does not make a reachable Host Agent unhealthy. The nested Codex app-server is observed and controlled through Host Agent only, has an opaque Host-Agent-owned instance ID, and is never controlled by the Supervisor through a PID. Host Agent management accepts only `inspect` and confirmed `restart` for the nested service; direct start, stop, and Force Stop return `operation_not_supported`.

An app-server restart closes the child's stdin to request graceful termination and waits 15 seconds by default. It never force-stops implicitly. On timeout the operation becomes `stop-timed-out`, the old generation remains observable with its original instance ID, and the UI directs the Owner to Restart or Force Stop Host Agent. Host Agent root operations and nested app-server restarts share one concurrency gate, so they cannot race; unrelated Gateway operations remain independent. A Host Agent Job Object owns each app-server process tree so closing the Host Agent generation cleans up the nested process and descendants.

## Windows Plugin Symlinks And Sandbox State

The current Operations App has no native plugins. If a future dependency adds Windows plugin symlinks and `flutter pub get` reports symlink support is unavailable:

1. Enable Windows **Settings > System > For developers > Developer Mode** for the interactive development account.
2. Run `pnpm operations:pub-get` again from a non-elevated shell.
3. Do not run the app elevated just to obtain symlink support.

When a disposable sandbox must not read or write the real user profile, redirect both app-data roots before invoking Flutter or tests:

```powershell
$env:APPDATA = Join-Path $PWD '.scratch\appdata\roaming'
$env:LOCALAPPDATA = Join-Path $PWD '.scratch\appdata\local'
New-Item -ItemType Directory -Force $env:APPDATA, $env:LOCALAPPDATA
pnpm operations:app:test
```

Do not use redirected `LOCALAPPDATA` when testing against the real Service Supervisor, because that changes where `supervisor-session.json` is discovered.

## Failure-Closed Coverage

The ticket 01 tests cover:

- Single-instance enforcement.
- Random loopback binding and rejection on non-loopback interface addresses.
- Missing, invalid, and wrong bearer tokens.
- Browser `Origin` rejection.
- Protocol-major mismatch.
- Protected current-Owner descriptor ACL.
- Stale descriptor identity and stale-token rejection.
- Descriptor fields that try to introduce a network host.
- Connected, disconnected, retry, and remediation UI behavior.
- Committed light/dark golden images at `1440x900` and `1024x720`.

Goldens compare against committed images. Update them only for an intentional visual change:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/flutter.ps1 -Tool flutter test --no-pub --update-goldens test/golden/connection_page_golden_test.dart
```

## Stack Operations

The Owner can submit dependency-ordered group operations through:

```text
POST /v1/stack/operations
POST /v1/operations/{id}/choice
GET  /v1/operations/{id}
POST /v1/operations/{id}/cancel
```

Start all runs `Gateway -> Host Agent -> Codex app-server readiness`. Host Agent is not started until Gateway has three successful health probes and is observed healthy. Stop all runs `Host Agent -> Codex app-server outcome -> Gateway`; the app-server outcome is derived from Host Agent Job Object ownership, never from a PID selected by the Supervisor.

A Host Agent graceful stop timeout moves the parent operation to `waiting-for-user-choice`. The operation retains all service claims and stays visible after the Operations App disconnects. The Owner must choose one of:

- `force-stop` with `force-stop:host-agent`, then Stop all continues to Gateway;
- `continue-without-gateway` with `continue-without-gateway`, which leaves Gateway running and ends the operation as `stop-timed-out`.

Stack Operator/step outcomes, timestamps, and the waiting prompt are persisted in the Supervisor SQLite database. Migration `2` adds the additive `stack_operation` record; operation JSON is written through one `StateStore` transaction update so per-service outcomes survive restart. Unfinished Stack Operations are failed with `supervisor_restarted` before startup reconciliation. They are never resumed automatically, and a saved timeout choice is never applied after restart. Recovery requires a new client operation ID.

The protocol extends `ServiceOperation` additively with a nullable `stack` view containing ordered steps, `currentStepId`, and the timeout-choice prompt. Gateway and Host Agent mutation claims are acquired non-blockingly as one group, so Stack Operations conflict with single-service operations, recovery, or another Stack Operation. A Stack Operation can be cancelled only before that claim reaches its first process mutation; after the mutation boundary, cancellation returns `operation_too_late` and the task continues truthfully.
