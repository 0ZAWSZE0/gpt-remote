# 01: Direct Child Spawn & Job Object Binding for Service Supervisor

**Type:** implementation
**Status:** resolved
**Blocked by:** None (can start immediately)

**What to build:** Launching the **Operations App** ensures it is the sole lifecycle owner of the **Service Supervisor**. On startup, if an existing **Service Supervisor** is already running, the **Operations App** shuts it down via its local control pipe first, then directly spawns a fresh **Service Supervisor** child process inside a Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` and connects to it. If the **Operations App** crashes or is force-killed, the **Service Supervisor** and all **Managed Instances** (`Gateway`, `Host Agent`, and nested `Codex app-server`) automatically terminate with zero orphan processes.

## Acceptance criteria

- [x] Launching the **Operations App** directly spawns **Service Supervisor** as a child process and connects to its loopback session without relying on Windows Task Scheduler or URI recovery.
- [x] If a pre-existing **Service Supervisor** is running when the **Operations App** starts, it is shut down cleanly before the new bound **Service Supervisor** is spawned.
- [x] The spawned **Service Supervisor** is assigned to a Windows Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
- [x] Force-killing or crashing the **Operations App** automatically terminates **Service Supervisor**, **Gateway**, **Host Agent**, and **Codex app-server** without leaving orphan processes.
- [x] Automated tests verify child-process spawning, pre-existing supervisor handoff, and Job Object cascade termination on Windows.

## Answer

Implemented `SupervisorProcessManager` in the Windows runner with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` assignment, named-pipe handoff of any pre-existing `Service Supervisor`, and automatic startup invocation via `gpt_remote/supervisor_process` (`ensureStarted`) in `LoopbackSupervisorConnector`. Verified by `supervisor_process_manager_test.exe` (5/5 C++ tests passing including cascade termination and pre-existing handoff) and `flutter test --no-pub` (158/158 passing).
