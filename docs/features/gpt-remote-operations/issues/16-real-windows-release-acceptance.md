# 16: Real Windows Release Acceptance

**What to build:** The Owner has reproducible evidence that the installed suite works with real Windows processes, UI, scheduled startup, notifications, screenshots, upgrade, and uninstall rather than mocks alone.

**Blocked by:** 15 (Upgrade, Migration, and Uninstall Safety)

**Type:** implementation

**Status:** ready-for-human

- [x] Full `pnpm verify` passes with protocol, Rust Supervisor, Host Agent, Flutter, real Chromium/Flutter E2E where applicable, tracker, and worktree guards.
- [x] Real Windows process fixtures cover start, stop, timeout, force-stop, auto-recovery, unmanaged detection, nested app-server restart, and stack ordering.
- [x] Committed UI baselines cover `1440x900` dark/light and `1024x720`, keyboard focus, high DPI, failure categories, and confirmation flows.
- [ ] Real-machine smoke covers login task, toast, fresh install, upgrade, legacy migration choice, uninstall preservation, and absence of network/firewall mutations.
  - [x] Fresh install, upgrade A -> B, activation-failure rollback, post-shutdown interruption recovery, migration accept/reject, default-preserve uninstall, explicit-delete uninstall, and firewall/network unchanged were exercised with final A `a0d0ffac...`.
  - [x] Per-user task registration and task-policy evidence are present.
  - [ ] Real sign-out/sign-in on a clean standard-user Windows VM remains Owner-only.
  - [ ] Visible Notification Center toast evidence remains Owner-only; automated emission/cooldown and AUMID tests pass, but no visible screenshot exists.
- [x] The acceptance report separates automated evidence, Windows integration evidence, and any residual unverified human items.

## Agent Handoff

Evidence/implementation commit: `72331f3c665f7bf62a59c4434405342973729e0b`. Integration tip `03e93c99613c0bb3a3abd4ddddff4a6f181a740d` is an ancestor. Ticket 16 remains `ready-for-human`; it is not `resolved` and release acceptance is not claimed.

Durable evidence:

- Report: `docs/features/gpt-remote-operations/acceptance/16-real-windows-release-acceptance.md`
- Machine-readable summary: `docs/features/gpt-remote-operations/acceptance/16-real-windows-release-acceptance.json`

Final artifact hashes:

- A `0.1.0`: `a0d0ffac3fb4f4d6b86acf6441cf877c696813819bd0704bd821371961d6a019`
- B `0.1.1`: `8f1ffeaaea082a1e242cdc688e6176a8b7a9c7063452f7760a73d18214a56f16`
- Failure B `0.1.1`: `f50fc9fea4fbc279db29f04a417c5f3bebb094f93f575a937fc7c00b30845a14`
- Interruption B `0.1.1`: `e3bcdc233a273c07f4f0609da5ef0dbe7b726f46a674fe2f754c6528e23a73dd`

Agent-completed verification:

- Full `pnpm verify` exit code 0 with Windows Operations evidence supplied; all layers and Worktree guard passed.
- 100 Flutter tests passed; 7 Browser E2E tests passed; 58 LAN tests passed across both PowerShell engines; 29 packaging contract tests and 10 verifier tests passed.
- Rust test results: 181 passed, 0 failed, and 2 intentionally ignored interactive Windows toast tests; Host Agent contributed 22 passing tests.
- Fresh install reached three healthy services, verified the production AUMID/single-instance window, rendered a 1264x761 screenshot, and left firewall/network state unchanged.
- Activation-failure B rolled back to A; post-shutdown interruption left A active with `backup_complete`, and normal B activated with tasks and Desired State restored.
- Legacy migration rejected by default, accepted explicitly, preserved source primary/WAL hashes, and included WAL-only data.
- Default uninstall preserved operations and external Codex data; explicit confirmed deletion removed only owned operations data.
- Process fixture separately passed timeout, force-stop, auto-recovery, and unmanaged detection without force-killing an external process.
- Real Chromium live desktop bridge smoke passed through pnpm live:smoke against the installed desktop codex.exe app-server; loaded Thread readiness, prompt-created streaming Thread, `turn/completed`, and completion notification passed without ChatGPT/OpenAI login or provider changes.

## Human-only Acceptance

The remaining checks stay open. Ticket 16 must stay `ready-for-human` until the Owner records the remaining environment, accessibility, signing, and release evidence.

- [ ] Execute real sign-out/sign-in on a clean standard-user Windows VM and verify both per-user login-start paths.
- [ ] Capture and visually confirm the toast in Notification Center for the final installed identity.
- [ ] Perform manual DPI and accessibility visual acceptance on real hardware, including screen-reader and keyboard review beyond automated goldens.
- [ ] Code-sign the final installer and binaries, then verify SmartScreen/distribution behavior.
- [x] Run one live Web UI bridge smoke against the Owner's existing ChatGPT/Codex desktop app-server; PASS on 2026-11-28, including live streaming and completion notification, with no ChatGPT/OpenAI login by the suite.
- [ ] Owner signs off artifact hashes, residual decisions, and release disposition.
