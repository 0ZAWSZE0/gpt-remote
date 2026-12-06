# Desktop-Bound Service Lifecycle

Bind the lifecycle of the **Service Supervisor** and all **Managed Services** (`Gateway`, `Host Agent`, and nested `Codex app-server`) to the **Operations App** desktop application.

See [ADR-0024](../../adr/0024-bind-service-supervisor-to-operations-app.md) and [GLOSSARY.md](../../../GLOSSARY.md).

## Scope

- **Operations App** directly spawns **Service Supervisor** as a child process bound to a Windows Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), shutting down any pre-existing **Service Supervisor** first.
- Clicking the window close button (`X`) exits the **Operations App** directly (no system tray), prompting for confirmation only when an active **Turn** is running.
- Exiting gracefully stops all **Managed Instances** in dependency order and shuts down **Service Supervisor** (preserving `Desired State` in SQLite for the next launch and leaving **Unmanaged Instances** untouched), with an 8-second timeout before Job Object force-termination.
- In-app **Service Supervisor** restart/start actions manage the bound child process directly, and Windows Task Scheduler logon auto-start is retired from the standard desktop flow.
