# 05: Host Agent and App-server Control

**What to build:** The Owner can control the Host Agent lifecycle and request an explicit restart of its nested Codex app-server when that service is unhealthy.

**Blocked by:** 03 (Gateway Control), 04 (Host Agent and App-server Observation)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Host Agent supports the same safe inspect/start/stop/restart/force-stop semantics as Gateway through the Supervisor API.
- [ ] Host Agent management supports app-server inspect and restart only; the Supervisor cannot signal app-server by PID.
- [ ] App-server restart requires confirmation, respects operation concurrency, and records its outcome in Service Events and Audit Entries.
- [ ] The UI enables only supported nested-service actions and explains why direct start, stop, or force-stop is unavailable.
- [ ] Tests cover unsupported actions, restart failure, timeout, and confirmation behavior.
