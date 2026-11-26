# 05: Host Agent and App-server Control

**What to build:** The Owner can control the Host Agent lifecycle and request an explicit restart of its nested Codex app-server when that service is unhealthy.

**Blocked by:** 03 (Gateway Control), 04 (Host Agent and App-server Observation)

**Type:** implementation

**Status:** resolved

- [x] Host Agent supports the same safe inspect/start/stop/restart/force-stop semantics as Gateway through the Supervisor API.
- [x] Host Agent management supports app-server inspect and restart only; the Supervisor cannot signal app-server by PID.
- [x] App-server restart requires confirmation, respects operation concurrency, and records its outcome in Service Events and Audit Entries.
- [x] The UI enables only supported nested-service actions and explains why direct start, stop, or force-stop is unavailable.
- [x] Tests cover unsupported actions, restart failure, timeout, and confirmation behavior.

## Answer

Implemented Host Agent lifecycle control and Host-Agent-owned Codex app-server restart.

**Protocol and supervisor control**

- `packages/operations-protocol/openapi.json`, generator, and contract tests define authenticated `POST /v1/app-server/operations` plus `GET /v1/app-server/operations/{id}`. The request reuses `ServiceOperationRequest`, rejects PID/process selectors through `additionalProperties: false`, and exposes no direct app-server start, stop, or Force Stop route.
- `apps/service-supervisor/src/runtime.rs`, `coordinator.rs`: Gateway and Host Agent now share one `RootServiceRuntime` for inspect/start/stop/restart/force-stop, start-health waiting, graceful stop, Force Stop, Job Object ownership, and timeout states. The coordinator owns one idempotency namespace and per-family operation gate.
- Host Agent root operations and nested app-server restarts share the Host Agent gate, so a Host Agent restart/Force Stop cannot race an app-server restart. Unrelated Gateway operations remain independent. Operation guards are released before a terminal operation becomes observable, preventing a false `operation_in_progress` after completion.
- Supervisor nested restart calls Host Agent management only. It never receives or uses an app-server PID. Successful, failed, cancelled, and `stop-timed-out` nested outcomes are mapped into the Supervisor operation, Service Events, and high-severity Audit Entries with the existing monotonic event sequence.

**Host Agent ownership and timeout semantics**

- `apps/host-agent/src/control.rs`, `main.rs`, `management.rs`: Host Agent accepts only the exact fixed stdin control envelope `{"type":"shutdown"}` and gracefully closes its management server. Malformed, extra-field, unknown, and oversized commands are ignored or rejected.
- `apps/host-agent/src/app_server_manager.rs`, `app_server.rs`: app-server operations are idempotent and serialized. Only `inspect` and confirmed `restart` are supported; unsupported start/stop/Force Stop actions return `operation_not_supported` with Host Agent remediation.
- Restart closes app-server stdin to request graceful termination and waits 15 seconds by default. It never force-stops implicitly. On timeout, the operation becomes `stop-timed-out`, the old generation remains observable with its original instance ID, and the remediation is Restart or Force Stop Host Agent.
- App-server generation checks prevent an old process-exit event from overwriting a replacement generation. Unexpected exit still reports `app_server_crashed`; an expected restart exit is distinguished from failure.

**Flutter**

- `apps/operations-app/lib/features/services/operations_overview.dart`: Gateway and Host Agent use the same supported root action matrix. Host Agent Stop/Restart confirmations explain Codex app-server and active Turn interruption.
- Codex app-server exposes only confirmed Restart. The UI states that direct start, stop, and Force Stop are unavailable because Host Agent owns the process tree. A `stop-timed-out` app-server disables another nested restart and displays Host Agent restart/Force Stop remediation.
- Widget tests cover Host Agent confirmations, nested supported/unsupported action presentation, Turn warnings, confirmation payloads, and timeout remediation. A new `app-server-controls-failed-light-1440x900.png` golden was visually inspected.

**Evidence**

| Gate                                 | Result                                |
| ------------------------------------ | ------------------------------------- |
| Host Agent Rust tests                | 13/13 passed                          |
| Service Supervisor integration tests | 23/23 passed                          |
| Operations protocol tests            | 11/11 passed                          |
| Flutter analyze/tests                | Passed, 34/34 tests including goldens |
| Flutter Windows release build        | Passed                                |
| `pnpm verify` full profile           | Passed                                |

The full profile also passed Gateway 26/26, Web 8/8, Chromium E2E 7/7, PowerShell syntax, LAN tests 23/23 under PowerShell 5.1 and 7, tracker 8/8, verifier 10/10, and worktree consistency.

**Residual risk**

- Automated app-server restart evidence uses a real Host Agent process and deterministic stdio app-server fixtures, not the Owner's authenticated live Codex CLI. Live Codex acceptance remains a Windows release smoke.
- Operation and Audit records remain in the in-memory journal until ticket 09. Supervisor restart still loses operation idempotency and audit history.
- App-server graceful termination has no official Codex shutdown RPC; stdin closure is the bounded request. A timeout intentionally requires Owner-driven Host Agent recovery rather than implicit PID or process-tree termination.
