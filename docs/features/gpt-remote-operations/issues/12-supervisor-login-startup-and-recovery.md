# 12: Supervisor Login Startup and Recovery

**What to build:** The Owner is signed in and the Service Supervisor starts automatically in the interactive user session, remains single-instance, and restores managed services after Supervisor failure or restart.

**Blocked by:** 06 (Desired State, Recovery, and Unmanaged Detection)

**Type:** implementation

**Status:** ready-for-agent

- [ ] A current-user Task Scheduler entry starts the Supervisor hidden at login without stored Windows credentials.
- [ ] Supervisor Job Object ownership terminates Managed Instances on unexpected Supervisor exit and prevents orphans.
- [ ] The Operations App provides actionable Start Supervisor and controlled Restart Supervisor recovery paths.
- [ ] Restarting the Supervisor restores persisted Desired State in dependency order.
- [ ] Tests cover duplicate launches, stale sessions, task failure, child cleanup, and recovery.
