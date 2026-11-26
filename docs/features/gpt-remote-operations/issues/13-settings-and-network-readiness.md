# 13: Settings and Network Readiness

**What to build:** The Owner can configure supported operational settings and run a read-only LAN readiness check with actionable remediation.

**Blocked by:** 08 (Configuration Apply and Rollback), 09 (Service Events and Audit History), 12 (Supervisor Login Startup and Recovery)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Settings manage health interval, log retention, explicit RFC1918 LAN address, Supervisor login auto-start, and optional Operations App login startup.
- [ ] Network Readiness invokes existing read-only preflight logic and never guesses an adapter or mutates firewall state.
- [ ] The UI separates PASS, partial evidence, `insufficient_privileges`, failures, and `Next:` remediation commands.
- [ ] No automatic UAC elevation, credential storage, or public/LAN Supervisor exposure is introduced.
- [ ] Tests cover validation, persistence, privilege limits, preflight output mapping, and unchanged firewall state.
