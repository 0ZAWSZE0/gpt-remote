# 16: Real Windows Release Acceptance

**What to build:** The Owner has reproducible evidence that the installed suite works with real Windows processes, UI, scheduled startup, notifications, screenshots, upgrade, and uninstall rather than mocks alone.

**Blocked by:** 15 (Upgrade, Migration, and Uninstall Safety)

**Type:** implementation

**Status:** ready-for-human

- [x] Full `pnpm verify` passes with protocol, Rust Supervisor, Host Agent, Flutter, real Chromium/Flutter E2E where applicable, tracker, and worktree guards.
- [x] Real Windows process fixtures cover start, stop, timeout, force-stop, auto-recovery, unmanaged detection, nested app-server restart, and stack ordering.
- [x] Committed UI baselines cover `1440x900` dark/light and `1024x720`, keyboard focus, high DPI, failure categories, and confirmation flows.
- [ ] Real-machine smoke covers login task, toast, fresh install, upgrade, legacy migration choice, uninstall preservation, and absence of network/firewall mutations.
  - [x] Fresh install, upgrade A -> B, failure rollback, migration accept/reject, default-preserve uninstall, explicit-delete uninstall, and firewall/network unchanged were exercised with final A `fdeb148e...`.
  - [x] Per-user task registration and task-policy evidence are present.
  - [ ] Real sign-out/sign-in on a clean standard-user Windows VM remains Owner-only.
  - [ ] Visible Notification Center toast evidence remains Owner-only; WinRT history, AUMID, and marker matching passed, but no visible screenshot exists.
- [x] The acceptance report separates automated evidence, Windows integration evidence, and any residual unverified human items.

## Agent Handoff

Evidence source commit: `faa0bed598e1da99a2abaa1d4d97d13f1d3b8904`. Integration tip `4646d7f27e48f9b3ca8a9b67786a0dd02f891fef` is an ancestor. `faa0bed` changes `notifications.rs` only in its Windows test module, so the production notification path and final A artifact were unchanged.

Durable evidence:

- Report: `docs/features/gpt-remote-operations/acceptance/16-real-windows-release-acceptance.md`
- Machine-readable summary: `docs/features/gpt-remote-operations/acceptance/16-real-windows-release-acceptance.json`

Final artifact hashes:

- A `0.1.0`: `fdeb148ee242d2606561aec954898464b6eff63697c6dc90abf77df4f59e650f`
- B `0.1.1`: `68c81a7bad2b222f0a6e70ba238479982d03cf9277989aef753e6ee4ff8ea336`
- Failure B `0.1.1`: `5b3d4511611e16abf58e4a1256914474cee709f4589a16d1380082f358b9bec8`

Agent-completed verification:

- Full `pnpm verify` exit code 0 at the final tested worktree; all layers and Worktree guard passed.
- 38 committed goldens total, including 24 added by this ticket; no golden/snapshot auto-update.
- Process fixture passed continuously three times after correcting the startup-operation race.
- Fresh install reached three healthy services, created the production AUMID/single-instance window, rendered a 1264x761 screenshot, and left firewall/network state unchanged.
- Failure B rolled back to A; normal B activated and restored Desired State/tasks.
- Legacy migration rejected by default, accepted explicitly, preserved source hashes, and included WAL-only data.
- Default uninstall preserved operations and external Codex data; explicit confirmed deletion removed only the owned operations data.

## Human-only Acceptance

The following checks remain intentionally unchecked. Ticket 16 is not release-accepted and must remain `ready-for-human` until the Owner records evidence.

- [ ] Execute real sign-out/sign-in on a clean standard-user Windows VM and verify both per-user login-start paths.
- [ ] Capture and visually confirm the toast in Notification Center for the final installed identity.
- [ ] Perform manual DPI and accessibility visual acceptance on real hardware, including screen-reader and keyboard review beyond automated goldens.
- [ ] Code-sign the final installer and binaries, then verify SmartScreen/distribution behavior.
- [ ] Run a real external Codex CLI login and one minimal app-server Turn.
- [ ] Owner signs off artifact hashes, residual decisions, and release disposition.
