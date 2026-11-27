# 13: Settings and Network Readiness

**What to build:** The Owner can configure supported operational settings and run a read-only LAN readiness check with actionable remediation.

**Blocked by:** 08 (Configuration Apply and Rollback), 09 (Service Events and Audit History), 12 (Supervisor Login Startup and Recovery)

**Type:** implementation

**Status:** resolved

- [x] Settings manage health interval, log retention, explicit RFC1918 LAN address, Supervisor login auto-start, and optional Operations App login startup.
- [x] Network Readiness invokes existing read-only preflight logic and never guesses an adapter or mutates firewall state.
- [x] The UI separates PASS, partial evidence, `insufficient_privileges`, failures, and `Next:` remediation commands.
- [x] No automatic UAC elevation, credential storage, or public/LAN Supervisor exposure is introduced.
- [x] Tests cover validation, persistence, privilege limits, preflight output mapping, and unchanged firewall state.

## Answer

### Settings and effects

- Migration `7` adds `operations_app_login_start`, durable Network Readiness results, and the latest-result pointer while preserving migrations `1`-`6`: `5` is the redacted log-retention ledger and `6` is notification suppression.
- `GlobalSettings` now persists health interval, log retention, explicit RFC1918 LAN address, Supervisor login startup, and optional Operations App startup with a default of false.
- Health interval changes are applied to the live probe schedule, including the stale threshold; the persisted value is reapplied at Supervisor startup.
- Log retention is validated, persisted, and applied to ticket-10 redacted Log Excerpts on every append and during the hourly retention sweep. The settings response reports `applied` after the merge.
- Supervisor and Operations App startup settings toggle the fixed current-user AtLogOn triggers through the Task Scheduler adapter. They preserve `InteractiveToken`, least privilege, hidden/manual task execution, and never store a Windows credential. Missing adapters/tasks return explicit failed effect evidence rather than false success.
- An explicit `GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS` runtime override remains authoritative; the saved interval is persisted and its effect reports `unsupported` for that process.

### Network Readiness

- Added `POST /v1/network-readiness/check` and `GET /v1/network-readiness/latest`.
- The Supervisor invokes the packaged `Test-LanReadiness.ps1 -OutputFormat Json` with fixed arguments, no shell, a 30-second timeout, bounded concurrent stdout/stderr reads, and a hidden PowerShell window.
- Preflight output is validated for schema, input echo, timestamp, unique IDs, overall/check consistency, failure categories, remediation, redaction, and size limits before persistence and WebSocket publication.
- The preflight uses only the explicitly configured LAN address, inspects evidence read-only, and never calls firewall repair, guesses an adapter, starts a service, changes network profiles, or requests UAC.
- Results map to `pass`, `partial`, `insufficient_privileges`, or `fail`; every non-pass result carries a failure category and `Next:` remediation.
- Latest results are hashed by schema version, LAN address, and Gateway port, so changing either input marks the retained result stale.
- The Operations App renders overall and per-check states separately, displays commands/elevation instructions, and includes a committed visual baseline at `apps/operations-app/test/golden/goldens/network-readiness-fail-light-1280x1000.png`.

### Verification

- Operations protocol: **17/17**, including generated DTO checks and the WebSocket mapping.
- Operations App: **69/69** Flutter tests, format check, and analyze.
- LAN command-boundary suite: **29/29** under both PowerShell 5.1 and 7, including the real unchanged-firewall-state test.
- Supervisor targeted coverage includes settings validation/persistence, live probe/stale schedule watchers, external schedule override, persisted retention driving append and sweep pruning, migration `1,2,3,4,5,6,7`, Task Scheduler trigger disable/re-enable, durable readiness results/staleness, bounded output, and non-pass remediation validation.
- Real Windows Task Scheduler verification used a disposable current-user task and confirmed the task stays enabled and manually runnable while only its logon trigger changes.

- Full repository gate: **PASS** with `pnpm verify` (full profile).
- Supervisor Rust: **116 passed, 1 interactive Windows toast smoke ignored**. Host Agent Rust: **17/17**. Gateway: **26/26**. Web: **8/8**. Chromium E2E: **7/7**.
- Flutter Windows release build passed. PowerShell syntax passed for **10/10** scripts/modules. Tracker checker tests **8/8** and verifier tests **10/10** passed.
- Final merge-composition gate on `6d12922`: `pnpm verify` full profile passed, including unchanged-firewall-state checks under both PowerShell 5.1 and 7.

### Residual boundaries

- Log Excerpt pruning algorithms remain owned by ticket 10; ticket 13 now supplies the persisted 1-7 day value they consume.
- Ticket 14 owns installer registration of the fixed Operations App task. Ticket 13 only toggles an already registered task and reports a failed effect when it is absent.
- No public or LAN Supervisor listener was added; readiness never mutates firewall state or elevates automatically.
