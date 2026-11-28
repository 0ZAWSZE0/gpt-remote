# 03: Gateway Control

**What to build:** The Owner can safely inspect, start, stop, restart, and force-stop the Gateway from the Operations App and observe the complete operation result.

**Blocked by:** 02 (Gateway Observation)

**Type:** implementation

**Status:** resolved

- [x] Operations use operation IDs, per-service serialization, stable conflicts, and duplicate-submission protection.
- [x] Start and restart succeed only after Gateway health is reached within 60 seconds; timeout does not kill the process automatically.
- [x] Stop waits 15 seconds, reports `stop-timed-out` without implicit killing, and Force stop requires strong confirmation and an Audit Entry.
- [x] Confirmation dialogs identify the Gateway and the dependency impact on Host Agent Connectivity.
- [x] Flutter, API, process-fixture, and authorization tests cover success, conflict, timeout, failure, and idempotent retry paths.

## Answer

Gateway control is implemented end to end through the versioned operations contract.

- `packages/operations-protocol` now exposes `POST /v1/services/{id}/operations`, `GET /v1/operations/{id}`, `ServiceOperationRequest`, and high-severity `AuditEntry` events. Rust and Dart DTOs remain generated and contract-checked.
- The Supervisor serializes mutations per Gateway, returns stable `operation_in_progress`, `confirmation_required`, `force_stop_required`, and idempotency errors, and returns the original operation for a duplicate client operation ID.
- Start and Restart wait for three successful probes within the 60-second health window. A timeout marks the operation failed and leaves the Managed Instance running.
- Normal Stop writes only the fixed `{"type":"shutdown"}` command through the Supervisor-owned stdin pipe, waits 15 seconds, and reaches `stop-timed-out` without killing on timeout.
- Force Stop requires the exact `force-stop:gateway` phrase, terminates the Windows Job Object tree, and emits a high-severity Audit Entry with the operation context.
- The Operations App exposes Start, Stop, Restart, and strong Force Stop controls, ordered operation progress/result banners, stable error remediation, and dependency-impact dialogs naming Gateway, Host Agent, Gateway Connectivity, and active Turn risk.
- Transport retry reuses the same client operation ID. Operation/audit state is isolated behind the Supervisor observation-store journal seam so ticket 09 can replace its in-memory backing without changing the control state machine or API DTOs.

### Verification evidence

- `pnpm operations:protocol:check` and `pnpm operations:protocol:test`: PASS, 9 contract tests.
- `pnpm --dir apps/gateway test`: PASS, 25 Gateway tests including fixed control-channel parsing.
- `cargo fmt --manifest-path apps/service-supervisor/Cargo.toml -- --check`: PASS.
- `cargo clippy --manifest-path apps/service-supervisor/Cargo.toml --all-targets -- -D warnings`: PASS.
- `cargo test --manifest-path apps/service-supervisor/Cargo.toml`: PASS, 16 integration tests including six real process-fixture control tests.
- `pnpm operations:analyze`: PASS.
- `pnpm operations:app:test`: PASS, 25 Flutter tests including controls, confirmation dialogs, operation success/conflict/timeout/failure, retry idempotency, client HTTP behavior, and Goldens.
- `pnpm operations:build`: PASS for the Windows release runner.
- `pnpm verify`: full profile PASS after the final control-channel and ticket changes.

## Comments

- 2026-11-28 review fix: added `POST /v1/operations/{id}/cancel` for reversible pre-mutation Service Operations, with generated protocol DTOs, Flutter cancellation UI, and cancelled/terminal/too-late/unknown behavior tests. The existing control state machine and confirmation semantics were not changed.
