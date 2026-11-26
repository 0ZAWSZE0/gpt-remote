# 16: Real Windows Release Acceptance

**What to build:** The Owner has reproducible evidence that the installed suite works with real Windows processes, UI, scheduled startup, notifications, screenshots, upgrade, and uninstall rather than mocks alone.

**Blocked by:** 15 (Upgrade, Migration, and Uninstall Safety)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Full `pnpm verify` passes with protocol, Rust Supervisor, Host Agent, Flutter, real Chromium/Flutter E2E where applicable, tracker, and worktree guards.
- [ ] Real Windows process fixtures cover start, stop, timeout, force-stop, auto-recovery, unmanaged detection, nested app-server restart, and stack ordering.
- [ ] Committed UI baselines cover `1440x900` dark/light and `1024x720`, keyboard focus, high DPI, failure categories, and confirmation flows.
- [ ] Real-machine smoke covers login task, toast, fresh install, upgrade, legacy migration choice, uninstall preservation, and absence of network/firewall mutations.
- [ ] The acceptance report separates automated evidence, Windows integration evidence, and any residual unverified human items.
