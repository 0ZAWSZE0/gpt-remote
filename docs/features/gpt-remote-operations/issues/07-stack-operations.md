# 07: Stack Operations

**What to build:** The Owner can start or stop the complete service stack with dependency-aware ordering and explicit handling of stop timeouts.

**Blocked by:** 05 (Host Agent and App-server Control), 06 (Desired State, Recovery, and Unmanaged Detection)

**Type:** implementation

**Status:** resolved

- [x] Start all starts Gateway first and does not start Host Agent until Gateway becomes healthy.
- [x] Stop all stops Host Agent before Gateway and pauses on a stop timeout so the Owner can choose Force stop or continue.
- [x] Active operations, affected child nodes, and Turn interruption risk are visible in confirmation and progress UI.
- [x] Stack operations persist their per-service outcomes and cannot overlap with conflicting Service Operations.
- [x] Tests cover prerequisite failure, partial progress, timeout choice, and successful recovery.

## Answer

### Merge reconciliation

- Preserved the original ticket implementation commit `3dba3d2`; the merge did not replace it.
- Reconciled the OpenAPI additions from the stack, configuration, and durable-history branches with a three-way JSON merge, retaining:
  - `POST /v1/stack/operations`
  - `POST /v1/operations/{id}/choice`
  - `GET /v1/services/{id}/events`
  - `GET /v1/services/{id}/audit`
  - `GET|PUT /v1/services/{id}/configuration`
  - `GET|PUT /v1/settings`
  - the stack, configuration, and durable-history DTOs.
- Regenerated Rust and Dart protocol artifacts and ran the protocol contract tests.
- Combined Supervisor persistence migrations `1`, `2` (stack), `3` (configuration/settings), and `4` (durable journal), without renumbering or replacing any branch migration.
- Routed Stack Operation audit writes through the durable `StreamJournal`; they now share the persistent sequence/replay path used by Service Events and other Audit Entries instead of the pre-merge in-memory audit list.
- Combined the Operations App stack banner/controls with the configuration workspace, replay-gap handling, service history loaders, and the durable history panel.
- Regenerated the affected light/dark/narrow goldens and visually inspected the combined layouts.

### Behavior

- Start all is dependency ordered: Gateway must become healthy before Host Agent starts; app-server readiness is then observed without a direct Supervisor control path.
- Stop all is reverse ordered: Host Agent graceful stop runs first; the nested app-server is treated as part of the Host Agent outcome; Gateway is stopped only after that prerequisite succeeds.
- Host Agent stop timeout enters `waiting-for-user-choice` and exposes both:
  - confirmed Force Stop, followed by Gateway stop;
  - Continue without gateway, leaving Gateway running and ending truthfully as `stop-timed-out`.
- Confirmation and progress UI show affected services, nested app-server risk, active operations, step order, Turn interruption risk, timeout choice, and explicit Force Stop confirmation.
- Stack claims cannot overlap conflicting Service Operations. Idempotent replays return the existing operation, while a reused client operation ID with a different request is rejected.
- Stack steps and per-service outcomes are persisted in `stack_operation`; interrupted operations are truthfully failed/skipped on restart rather than silently resumed.
- Start all selects the Pending or Active complete configuration revision, records the configuration attempt, starts through the configured Service Definition, and promotes the revision only after health succeeds.
- Durable Audit history now works for both successful and failed Stack steps, including operation-scoped filtering and replay across Supervisor restart.

### Verification

Focused checks:

```powershell
cargo test --manifest-path apps/service-supervisor/Cargo.toml --test stack_operations
cargo test --manifest-path apps/service-supervisor/Cargo.toml --test durable_journal --test state_store
pnpm operations:protocol:check
pnpm operations:protocol:test
pnpm operations:analyze
```

All focused checks passed. `pnpm verify` full profile passed:

- Operations protocol: 15/15
- Gateway: 26/26
- Web: 8/8
- Host Agent: 13/13
- Service Supervisor: 69/69
- Flutter: 56/56, including goldens
- Flutter Windows release build: passed
- Chromium E2E: 7/7
- LAN tests: PowerShell 5.1 and 7 each 23/23
- Tracker: 8/8, verifier: 10/10, PowerShell syntax: 9 files, worktree consistency: passed

Ticket-specific evidence includes prerequisite failure, partial Gateway progress, Host Agent timeout choice, overlap rejection, force-stop completion, interrupted-operation recovery, and durable stack-audit queries before and after restart.

### Residual notes

- Force Stop remains an Owner-confirmed destructive action; the normal stop path never implicitly force-kills.
- App-server shutdown still depends on the Host Agent's documented stdin-EOF/process-tree behavior and may remain unresolved until the Host Agent timeout path is chosen.
- The end-to-end packaged installer and live authenticated Codex acceptance remain outside this ticket.

## Comments

- 2026-11-28 review fix: Stack Operations now participate in the shared pre-mutation cancellation boundary. Cancellation succeeds before the first process/control claim, returns `operation_too_late` afterward, persists the cancelled stack record, and never claims that in-flight work was stopped.
