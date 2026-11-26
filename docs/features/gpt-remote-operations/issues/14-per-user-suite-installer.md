# 14: Per-user Suite Installer

**What to build:** The Owner can install one version-consistent GPT Remote Operations suite under the current Windows user and launch a working Service Tree without installing Node or Rust separately.

**Blocked by:** 07 (Stack Operations), 08 (Configuration Apply and Rollback), 10 (Redacted Log Streaming), 11 (Windows Failure Notifications), 12 (Supervisor Login Startup and Recovery), 13 (Settings and Network Readiness)

**Type:** implementation

**Status:** ready-for-agent

- [ ] A per-user installer packages Flutter App, Rust Supervisor, Host Agent, Gateway artifacts, and a pinned Node runtime without requiring administrator privileges.
- [ ] Codex CLI remains external and is resolved from the Owner's environment.
- [ ] Installation registers the Supervisor login task, notification identity, Start Menu shortcut, and single-instance behavior.
- [ ] A fresh install can start the stack, display the Service Tree, and open the Operations App.
- [ ] Installer and fresh-install tests prove no Program Files writes, no Node/Rust prerequisite, and no LAN/Firewall changes.
