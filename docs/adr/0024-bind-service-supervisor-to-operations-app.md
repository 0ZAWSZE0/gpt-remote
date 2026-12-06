# Bind Service Supervisor lifecycle to the Operations App

Status: accepted (supersedes [ADR-0016](./0016-user-session-service-supervisor.md) on lifecycle ownership)

## Context

Under ADR-0016, the Service Supervisor ran as a standalone Windows Task Scheduler logon task so Managed Services stayed alive when the Operations App was closed. In practice, Owners expect desktop-style lifecycle semantics: opening the Operations App starts the stack, and closing the Operations App shuts down all Managed Services without leaving background processes or Scheduled Tasks running.

## Decision

We will make the Operations App the sole lifecycle owner of the Service Supervisor and all Managed Services (`Gateway`, `Host Agent`, and nested `Codex app-server`):

- **Direct child spawn & Job Object binding**: The Operations App directly spawns `Service Supervisor` as a child process inside a Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, and removes/disables Windows Task Scheduler auto-start and `gptremote-recovery://` URI launches from the normal desktop flow. If an existing `Service Supervisor` is already running on startup, the Operations App shuts it down via its named pipe before spawning a fresh bound instance.
- **Direct exit & active-Turn confirmation**: Clicking the window close button (`X`) exits the Operations App directly (no system tray). If an active `Turn` is running, the Operations App prompts for confirmation first; otherwise it shuts down immediately.
- **Graceful shutdown with process-tree fallback**: On exit, the Operations App shows a closing state, requests graceful shutdown of `Service Supervisor` (which stops `Managed Instances` in dependency order while preserving `Desired State` in SQLite for the next launch and leaving `Unmanaged Instances` untouched), and waits up to 8 seconds before closing the Job Object handle to force-terminate any remaining processes. Crash or force-kill of the Operations App automatically cascades termination through the Job Object.

## Consequences

- No Managed Services run when the Operations App is closed, eliminating unintended background resource usage and orphan processes.
- Reopening the Operations App automatically restores services whose persisted `Desired State` is `running`.
- Headless/always-on operation without the Operations App window open is no longer supported in the standard desktop workflow.
