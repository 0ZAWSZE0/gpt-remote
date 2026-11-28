# 06: Desired State, Recovery, and Unmanaged Detection

**What to build:** The Owner can rely on persistent Desired State, bounded automatic recovery for Gateway and Host Agent, and truthful handling of services started outside the Supervisor.

**Blocked by:** 03 (Gateway Control), 04 (Host Agent and App-server Observation)

**Type:** implementation

**Status:** resolved

- [x] Desired State persists across Supervisor restarts and drives automatic start for Gateway and Host Agent.
- [x] Unexpected exits retry after 5, 15, and 30 seconds, stop after three attempts in ten minutes, and reset after ten healthy minutes.
- [x] Owner-requested stops never trigger auto-restart; Codex app-server never auto-restarts.
- [x] Matching processes launched outside the Supervisor are shown as Unmanaged and are never automatically adopted or killed.
- [x] Tests prove no duplicate Managed Instance is created and that Supervisor restart restores the expected state.

## Answer

Desired State, bounded recovery, and Unmanaged Instance handling are implemented for the root Gateway and Host Agent services.

- The Service Supervisor now owns `%LOCALAPPDATA%\GPT Remote Operations\data\supervisor.db`, applies numbered SQLite migrations before publishing the session descriptor, and stores Desired State, rolling recovery attempts, recovery exhaustion, and stable-health evidence. `JournalPort` is the frozen publication seam for ticket 09; this ticket does not add the full event/audit/log retention stream.
- Startup reconciliation loads persisted Desired State, runs Gateway first, waits for a healthy Gateway, and starts Host Agent only when both Gateway readiness and the Host Agent's persisted `running` intent permit it. Owner Stop persists `stopped` before the graceful shutdown request.
- Unexpected Gateway and Host Agent exits use the fixed 5/15/30 second retry delays, at most three attempts in a rolling ten-minute window, and reset after ten continuous healthy minutes. Automatic recovery never changes Desired State. The nested Codex app-server has `automatic: false` and is not restarted by the Supervisor.
- A matching external Gateway is detected through its loopback identity; a matching external Host Agent is detected through its configured management listener. Both are published as `unmanaged`, and mutation attempts fail with `unmanaged_instance_present`. External processes are never adopted, signaled, terminated, or duplicated.
- The Flutter Service Tree presents Unmanaged Instances with a distinct non-color label and degrades an otherwise healthy stack when any instance is unmanaged.

### Verification evidence

- Deterministic recovery tests: 3/3 pass for the 5/15/30 schedule, rolling ten-minute window, and ten-minute healthy reset.
- SQLite tests: 2/2 pass for Desired State/recovery persistence across reopen and stable-health reset.
- Real Windows process fixtures: 6/6 pass for Supervisor restart restoration, Host Agent restart restoration, bounded recovery without duplicates, owner-stop suppression after restart, external Gateway discovery/duplicate prevention, and external Host Agent discovery/duplicate prevention.
- Supervisor suite: 29 tests pass, including 6 recovery/unmanaged process fixtures.
- Host Agent suite: 7 tests pass.
- `pnpm verify`: full profile PASS, including Protocol, Gateway, Web, Flutter analyze/tests/Windows build, Chromium E2E, PowerShell, LAN tests under PowerShell 5.1 and 7, tracker checks, verifier tests, and worktree consistency.

### Residual risk

The production ten-minute wall-clock windows are covered by deterministic state-machine tests and shortened process fixtures rather than a ten-minute real-time wait. Full durable event replay and audit retention remain ticket 09 work. Host Agent lifecycle controls remain ticket 05 work.

## Comments

- 2026-11-28 review fix: Unmanaged recovery is now explicitly manual. The Owner stops the external process, refreshes and confirms it exited, then starts the Managed Service. The UI and API remediation provide that guidance, ADR-0019 records the rationale, and no PID/process-name signal, adoption, or termination path was added.
