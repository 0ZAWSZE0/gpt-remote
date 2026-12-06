# 02: Graceful Stack Shutdown & Closing State on Operations App Exit

**Type:** implementation
**Status:** resolved
**Blocked by:** 01-direct-child-spawn-and-job-object-binding

**What to build:** Clicking the **Operations App** window close button (`X`) directly exits the desktop application (with no system tray fallback) and cleanly shuts down the entire managed stack. During shutdown, the **Operations App** displays a "正在关闭服务..." closing state that prevents duplicate close actions, sends a graceful shutdown request to **Service Supervisor** (which stops **Managed Instances** in dependency order while preserving `Desired State` in SQLite and leaving **Unmanaged Instances** untouched), and waits up to 8 seconds for **Service Supervisor** to exit before closing the Job Object handle to force-terminate any remaining processes. Reopening the **Operations App** restores services whose persisted `Desired State` is `running`.

## Acceptance criteria

- [x] Clicking the window close button (`X`) triggers graceful stack shutdown instead of minimizing to a tray or leaving **Service Supervisor** running.
- [x] While shutting down, the UI displays a closing state ("正在关闭服务...") and blocks duplicate close/control actions.
- [x] **Service Supervisor** stops all **Managed Instances** (`Host Agent` / `Codex app-server`, then `Gateway`) in dependency order and exits cleanly within 8 seconds under normal conditions.
- [x] If graceful shutdown exceeds 8 seconds, the **Operations App** closes the Job Object handle to force-terminate the remaining process tree and exits promptly.
- [x] Exiting **Operations App** preserves each service's `Desired State` in SQLite so reopening **Operations App** restores previously running services, while leaving any **Unmanaged Instances** untouched.
- [x] Automated tests cover graceful exit, 8-second timeout fallback, `Desired State` preservation, and `Unmanaged Instances` isolation.

## Answer

Intercepted `WM_CLOSE` in `FlutterWindow` to route through `gpt_remote/window` (`onCloseRequested`), added `"正在关闭服务..."` closing overlay with duplicate-action blocking in `_DesktopWindowFrame`, implemented `ShutdownAndClose(8000)` with Job Object force-termination fallback, and added `shutdown_managed_stack()` in `Service Supervisor` stopping `Host Agent` then `Gateway` while preserving `Desired State` and ignoring `Unmanaged Instances`. Verified by `cargo test` in `apps/service-supervisor`, `supervisor_process_manager_test.exe`, and `flutter test --no-pub`.
