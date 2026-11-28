# 12: Supervisor Login Startup and Recovery

**What to build:** The Owner is signed in and the Service Supervisor starts automatically in the interactive user session, remains single-instance, and restores managed services after Supervisor failure or restart.

**Blocked by:** 06 (Desired State, Recovery, and Unmanaged Detection)

**Type:** implementation

**Status:** resolved

- [x] A current-user Task Scheduler entry starts the Supervisor hidden at login without stored Windows credentials.
- [x] Supervisor Job Object ownership terminates Managed Instances on unexpected Supervisor exit and prevents orphans.
- [x] The Operations App provides actionable Start Supervisor and controlled Restart Supervisor recovery paths.
- [x] Restarting the Supervisor restores persisted Desired State in dependency order.
- [x] Tests cover duplicate launches, stale sessions, task failure, child cleanup, and recovery.

## Answer

Implemented current-user login startup and fixed-path Supervisor recovery.

**Startup and ownership**

- `apps/service-supervisor/src/task_scheduler.rs` adds a COM-based `TaskSchedulerPort` and a real Windows adapter. The fixed task is `\GPT Remote Operations\<current-SID>\Service Supervisor`, with an AtLogOn trigger delayed by `PT10S`, `InteractiveToken`, least privilege, `IgnoreNew`, unlimited runtime, battery-start enabled, battery-stop disabled, `StartWhenAvailable`, and restart count/interval `3`/`PT1M`.
- Task registration uses an empty password VARIANT and `TASK_LOGON_INTERACTIVE_TOKEN`; no Windows credential is stored. The release Supervisor and recovery helper are Windows GUI-subsystem binaries, verified with PE subsystem value `2`.
- `apps/service-supervisor/src/instance.rs` keeps the existing file lock and adds a current-user-only named mutex. Test runtime overrides isolate the mutex and control pipe; production uses the fixed current-user names and duplicate direct/task launches cannot replace the live descriptor.
- The existing per-Managed-Instance Job Object ownership is preserved. A controlled restart test confirms the old Gateway and Host Agent descendants exit and new instances are launched without orphans.

**Fixed control and recovery**

- `apps/service-supervisor/src/control.rs` implements a current-user-only named pipe with bounded frames and the closed verbs `status`, `shutdown`, and `restart`. Restart/shutdown require the exact current instance ID; unknown fields, verbs, stale IDs, malformed frames, and wrong identities fail closed.
- `apps/service-supervisor/src/supervisor_recovery.rs` orchestrates start and restart through injectable Task Scheduler and control ports. It checks task existence/enabled state before stopping a running Supervisor, waits for graceful exit, runs the task once, and waits for a fresh descriptor. Control timeouts and shutdown timeouts return actionable errors without force-killing the process.
- `apps/service-supervisor/src/bin/gpt-remote-operations-recovery.rs` provides fixed `register`, `remove`, `start`, `restart`, and `status` verbs and writes `supervisor-recovery-status.json` for the Operations App. The release installer will register the fixed `gptremote-recovery://` URI in ticket 14.

**Operations App**

- The disconnected session view now offers `Start Supervisor`, a confirmed `Restart Supervisor` dialog warning about interrupted Turns and no implicit force stop, and recovery status polling. Recovery launch uses a fixed URI through a native Windows method channel rather than spawning a process directly.
- A failed or missing recovery handler and a failed recovery status are shown in the UI. Stale descriptors still fail the normal session connection path and can be recovered through the fixed restart action.
- The disconnected golden was intentionally updated and visually inspected.

### Verification evidence

- `pnpm verify` full profile: **PASS** (Protocol 11/11, Gateway 26/26, Web 8/8, Host Agent 13 tests, Supervisor 44 tests, Flutter 40/40, Chromium E2E 7/7, LAN 23/23 under PowerShell 5.1 and 7, tracker 8/8, verifier 10/10, worktree consistency).
- Real Windows Task Scheduler registration/query/removal passed with a unique test task name: current user `ZAWSZE`, `InteractiveToken`, least privilege, hidden, `IgnoreNew`, unlimited runtime, battery settings, restart count 3, one-minute interval, `PT10S` AtLogOn delay, and fixed action/working directory.
- Real fixed-pipe integration passed with the HTTP descriptor port deliberately tampered: status succeeded through the pipe, controlled restart ran the task, the old child processes exited, the replacement Supervisor restored Gateway and Host Agent, and the new instance/token was observed.
- Duplicate launch and stale-token rejection remain covered by `session_tracer`; stale descriptor/control identity handling is covered by the recovery tests.
- `cargo clippy --manifest-path apps/service-supervisor/Cargo.toml --all-targets -- -D warnings` passed. `cargo test --manifest-path apps/service-supervisor/Cargo.toml` passed 44 tests. Flutter analyze and Windows release build passed.

### Residual risk

- The production Task Scheduler action is registered by the installer in ticket 14; this ticket proves the adapter and a disposable current-user task, not an installed login task after sign-out/sign-in.
- The fixed URI handler and actual sign-out/sign-in hidden-launch acceptance remain ticket 14/16 work.
- The controlled-restart integration uses a deterministic process-launch adapter around the real Supervisor and real named pipe rather than a production Task Scheduler child; the real Task Scheduler COM shape is tested separately.

## Comments

- 2026-11-28 review fix: Supervisor process output is now appended to the fixed current-user file `%LOCALAPPDATA%\GPT Remote Operations\logs\supervisor.log` with current-user ACLs. The unavailable-Supervisor UI exposes `打开 Supervisor 日志` through a fixed-path native method channel only.
