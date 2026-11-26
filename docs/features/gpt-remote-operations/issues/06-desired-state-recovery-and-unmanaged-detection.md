# 06: Desired State, Recovery, and Unmanaged Detection

**What to build:** The Owner can rely on persistent Desired State, bounded automatic recovery for Gateway and Host Agent, and truthful handling of services started outside the Supervisor.

**Blocked by:** 03 (Gateway Control), 04 (Host Agent and App-server Observation)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Desired State persists across Supervisor restarts and drives automatic start for Gateway and Host Agent.
- [ ] Unexpected exits retry after 5, 15, and 30 seconds, stop after three attempts in ten minutes, and reset after ten healthy minutes.
- [ ] Owner-requested stops never trigger auto-restart; Codex app-server never auto-restarts.
- [ ] Matching processes launched outside the Supervisor are shown as Unmanaged and are never automatically adopted or killed.
- [ ] Tests prove no duplicate Managed Instance is created and that Supervisor restart restores the expected state.
