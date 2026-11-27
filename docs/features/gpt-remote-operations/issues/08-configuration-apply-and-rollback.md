# 08: Configuration Apply and Rollback

**What to build:** The Owner can edit allowlisted service settings, review pending changes, restart to apply them, and explicitly roll back to the last healthy configuration when an applied change fails.

**Blocked by:** 05 (Host Agent and App-server Control), 06 (Desired State, Recovery, and Unmanaged Detection)

**Type:** implementation

**Status:** resolved

- [x] Only the agreed Gateway, Host Agent, and global fields are accepted; unknown fields and arbitrary arguments or environment maps fail validation.
- [x] Running-service changes become Pending Configuration with `restartRequired` guidance and no partial application.
- [x] Successful restart promotes the applied configuration and updates Last Known Good Configuration.
- [x] Failed health retains the failed attempt and offers an explicit Rollback and restart using Last Known Good Configuration.
- [x] API, persistence, Flutter, and real process-fixture tests cover validation, apply, failure, and rollback.

## Answer

Implemented on `codex/gpt-remote-operations-08` and merged into
`codex/gpt-remote-operations`.

### Closed-field configuration and API

- `packages/operations-protocol` now exposes strict `GatewayConfiguration`, `HostAgentConfiguration`, `ServiceConfigurationState`, `ConfigurationAttempt`, `GlobalSettings`, and `GlobalSettingsState` DTOs plus the configuration/settings REST paths and confirmed `rollback` operation action.
- `GET/PUT /v1/services/{gateway|host-agent}/configuration` accepts only complete revisions. Unknown fields, partial bodies, arbitrary arguments, environment maps, relative/root paths, non-file Codex paths, non-RFC1918 LAN addresses, and out-of-range global values are rejected with `invalid_configuration`.
- `GET/PUT /v1/settings` persists the four agreed hot fields separately from restartable service revisions.

### Persistent revision state machine

- Supervisor schema migration `3` adds immutable `service_configuration_revision`, pointer, attempt, and `app_settings` tables. Migration `2` remains reserved; the runner now applies any missing numbered migration rather than treating the highest version as contiguous.
- `pending`, `active`, `applied`, and `lastKnownGood` are distinct. Save only changes `pending`. Spawn failure restores the prior `active`. Health failure retains the candidate as `active` and `pending`, preserves Applied/LKG, and keeps the failed attempt and category.
- `failedAttempt` is exposed only for the latest failed or interrupted attempt. In-flight and successful attempts do not render as failures, and rollback is available only after a failed active candidate differs from Last Known Good.
- A healthy Start/Restart transaction marks the attempt succeeded, promotes Applied/LKG, and clears Pending. `restartRequired` is computed only when Pending differs from Active and the service is live.
- Confirmed `rollback` selects LKG as Pending, gracefully stops the failed generation, restarts the complete LKG revision, promotes only after health, and records a high-severity Audit Entry.
- Supervisor startup marks unfinished attempts `interrupted` and recovery launches the persisted `active` revision rather than silently applying Pending.

### Operations App

- Added the authenticated loopback configuration client and controller state for Gateway, Host Agent, and global settings.
- Added a configuration workspace showing Applied, Pending, Last Known Good, `restartRequired`, failed-attempt category, and an explicit confirmed “回滚并重启” action.
- Added local range/path guidance and committed golden coverage for the failed-attempt/rollback state.

### Verification

- `pnpm verify` full profile: **PASS**.
- Operations protocol: 14/14.
- Gateway: 26/26.
- Web: 8/8.
- Host Agent Rust: 13/13.
- Service Supervisor: 57/57, including migration/persistence and five configuration API/process tests.
- Flutter analyze: PASS.
- Flutter tests: 47/47, including new client, controller, panel, and goldens.
- Flutter Windows release build: PASS.
- Chromium E2E: 7/7.
- LAN: 23/23 under PowerShell 5.1 and 7.
- Tracker: 8/8; verifier: 10/10; worktree consistency: PASS.

Real Gateway fixture coverage applies a new port/data directory successfully, verifies health failure retains the candidate and LKG, then confirms rollback to the original healthy port/data directory and finds the persisted high-severity rollback Audit Entry through durable history. A version-4 database created before migration 3 is upgraded transactionally without losing the existing stream cursor, and the SQLite tests verify Pending/Active/Applied/LKG and global settings survive a Supervisor restart.
