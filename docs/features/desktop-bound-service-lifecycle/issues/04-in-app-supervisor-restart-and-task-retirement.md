# 04: In-App Service Supervisor Restart & Task Scheduler Retirement

**Type:** implementation
**Status:** resolved
**Blocked by:** 01-direct-child-spawn-and-job-object-binding

**What to build:** In-app "Start / Restart Service Supervisor" actions in the **Operations App** directly stop and respawn the bound **Service Supervisor** child process (re-attaching the Windows Job Object) instead of invoking `gptremote-recovery://` URIs, and Windows Task Scheduler logon auto-start registration is disabled/removed from the standard desktop workflow so no background **Service Supervisor** starts without the **Operations App**.

## Acceptance criteria

- [x] Triggering "Start / Restart Service Supervisor" inside the **Operations App** directly restarts the bound child process under a Job Object without invoking `gptremote-recovery://` URIs.
- [x] Standard desktop startup and configuration no longer register or rely on a Windows Task Scheduler logon task to keep **Service Supervisor** running in the background.
- [x] Any existing Task Scheduler logon task from prior versions is cleaned up or disabled during normal desktop lifecycle management (while preserving CLI/debug invocation of the supervisor binary if needed).
- [x] Automated tests verify in-app restart re-establishes Job Object binding and no Task Scheduler launch occurs in the standard desktop path.

## Answer

Added `RestartSupervisor()` in `SupervisorProcessManager` and `restartSupervisor` on `gpt_remote/supervisor_process`, replaced `gptremote-recovery://` calls and removed `recovery_channel_` / `recovery_launcher.dart` and the `supervisor-login-start` UI toggle, and retired Windows Task Scheduler logon registration in `Service Supervisor` with `cleanup_retired_supervisor_task()` on startup. Verified by `supervisor_process_manager_test.exe` (`TestRestartSupervisorRebindsJobObject`), `flutter test --no-pub`, and `cargo test` in `apps/service-supervisor`.
