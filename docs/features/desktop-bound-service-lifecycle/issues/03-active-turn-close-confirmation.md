# 03: Active-Turn Close Confirmation Dialog

**Type:** implementation
**Status:** resolved
**Blocked by:** 02-graceful-stack-shutdown-on-exit

**What to build:** When the **Owner** clicks the **Operations App** close button (`X`) while any **Thread** has an active **Turn** in progress, the **Operations App** intercepts the close and displays a confirmation dialog warning that closing will stop all **Managed Services** and interrupt the active **Turn**. Confirming proceeds with the graceful shutdown flow; cancelling keeps the **Operations App** and all services running. Closing when services are idle (no active **Turn**) proceeds immediately without prompting.

## Acceptance criteria

- [x] Clicking `X` while an active **Turn** is running opens a confirmation dialog instead of shutting down immediately.
- [x] Confirming the dialog proceeds into the graceful shutdown flow and exits the **Operations App**.
- [x] Cancelling the dialog aborts exit and leaves the **Operations App**, **Service Supervisor**, and active **Turn** running uninterrupted.
- [x] Clicking `X` when **Managed Services** are running idle (no active **Turn**) shuts down and exits immediately without showing a confirmation dialog.
- [x] Widget/integration tests verify both active-**Turn** interception and idle direct-close behaviour.

## Answer

Added `activeTurnCount` tracking in `Host Agent` (`turn/started`, `turn/completed`, `turn/interrupted`, cleared on exit/restart), propagated via `operations-protocol` and `Service Supervisor` `ServiceObservation` to `Operations App`, and wired `ActiveTurnCloseConfirmationDialog` in `_DesktopWindowFrame._confirmCloseIfNeeded()`. Verified by `operations-protocol` tests (18/18), `host-agent` cargo tests, `service-supervisor` cargo tests, and `app_close_state_test.dart`.
