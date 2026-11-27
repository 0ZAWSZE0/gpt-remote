# 11: Windows Failure Notifications

**What to build:** The Owner receives a Windows toast when a Managed Service fails even when the Operations App is closed, with duplicate alerts suppressed.

**Blocked by:** 09 (Service Events and Audit History)

**Type:** implementation

**Status:** resolved

- [x] The Supervisor emits a toast on first `failed` or third consecutive health failure for a Managed Service.
- [x] The same service and Failure Category use a 15-minute cooldown; recovery clears the cooldown.
- [x] Toast delivery works without the Flutter window and has a stable application identity from installation.
- [x] Notification-delivery failure is recorded without crashing or blocking service recovery.
- [x] Tests cover transition filtering, cooldown, recovery, and notification failure; a real Windows toast smoke is included.

## Answer

Implemented on `codex/gpt-remote-operations-11`.

- `ObservationStore` now classifies failure edges at the shared state machine: lifecycle entry into `failed`, or the health transition to `unhealthy` after three consecutive failures. A combined `failed` + `unhealthy` app-server update produces one candidate; failed-state repeats, first two health failures, `unknown`, `stale`, `stopped`, `stop-timed-out`, owner Stop, and Gateway Connectivity changes produce none.
- Migration `6` adds `notification_suppression`; version `5` is the log-retention migration from ticket 10. Both migrations are preserved in order. The suppression table persists the `(service_id, failure_category)` cooldown, trigger/attempt sequence, delivery state, and delivery error. Pending records become `delivery_unknown` after restart and are not resent.
- `NotificationDispatcher` reserves the 15-minute cooldown before bounded queue dispatch. A successful recovery to healthy deletes all suppression rows for that service. Missing Failure Category falls back to `unknown_failure`.
- Delivery runs on a dedicated named OS thread with COM/WinRT initialized on that thread. Queue enqueue is non-blocking. Delivered, unavailable, timeout, and failed outcomes are persisted; failures also append a durable Service Event and never propagate into the service recovery path.
- The stable production identity is `TOAST_APP_USER_MODEL_ID = "GPTRemote.Operations"`. The real smoke creates only a unique temporary AUMID, temporary Start Menu shortcut, and temporary current-user registration, then cleans them up. Ticket 14 must create the production shortcut/registration using this constant.
- The Operations App is not in the delivery path: the Supervisor owns both policy and the toast worker.

### Verification

- `pnpm verify` (full profile) — PASS: TypeScript, Rust, Flutter 62/62, PowerShell, Browser E2E 7/7, LAN 23/23 in Windows PowerShell 5.1 and 7, Tracker 8/8, verifier 10/10, and Worktree.
- Failure-injection test repeated 20 times — PASS.
- `cargo test --manifest-path apps/service-supervisor/Cargo.toml --all-targets` — PASS: 89 passed, 1 interactive smoke ignored.
- `cargo clippy --manifest-path apps/service-supervisor/Cargo.toml --all-targets -- -D warnings` — PASS.
- Real Windows smoke:
  `GPT_REMOTE_TOAST_SMOKE_HOLD_SECS=5 cargo test --manifest-path apps/service-supervisor/Cargo.toml --lib notifications::windows_tests::real_windows_toast_smoke_with_temporary_identity -- --ignored --nocapture`
  — PASS with `TOAST_HISTORY_COUNT=1`; WinRT accepted the toast, and Windows notification history contained the temporary-identity record.
- Focused notification suite: 9/9 PASS, covering edge coalescing, third-failure threshold, non-trigger states, per-service/category cooldown, exact cooldown expiry, recovery clearing, failure injection, non-blocking recovery, and restart `delivery_unknown`.
- Migration tests assert `schema_migrations = [1, 2, 3, 4, 5, 6]`, both `service_log_retention` and `notification_suppression` exist, and `user_version = 6`.

Residual acceptance: production installation of the stable shortcut/AUMID and the final clean-machine visual notification-center check remain with installer/release tickets 14 and 16. The interactive smoke proved real WinRT delivery/history, but the Owner's notification presentation settings may suppress a visible banner even when delivery succeeds.
