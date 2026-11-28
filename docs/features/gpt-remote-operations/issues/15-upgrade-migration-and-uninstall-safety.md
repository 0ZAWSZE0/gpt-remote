# 15: Upgrade, Migration, and Uninstall Safety

**What to build:** The Owner can upgrade the suite without version skew, explicitly migrate existing Gateway data, and uninstall without accidental operational-data loss.

**Blocked by:** 14 (Per-user Suite Installer)

**Type:** implementation

**Status:** resolved

- [x] Upgrade gracefully stops the Supervisor, terminates managed process trees, replaces all suite versions together, and restores Desired State.
- [x] The installer warns about stack interruption and refuses incompatible protocol/data versions with actionable remediation.
- [x] First-run migration detects known legacy Gateway data only after explicit confirmation and never overwrites or deletes the old source.
- [x] Uninstall stops the Supervisor and login task, preserves data by default, and deletes it only with an unchecked-by-default explicit option.
- [x] Tests cover upgrade success/failure, rollback or recovery, migration accept/reject, and uninstall data preservation.

## Answer

Implemented ticket 15 on `codex/gpt-remote-operations-15` at implementation commit `348790169974c583d8273ab674e5ee1264d5360d`. The branch was fast-forwarded to the latest integration tip `aea8d39` before final verification, preserving the smoke cleanup path and packaging contract changes.

### Upgrade and compatibility

- `scripts/package-windows.ps1` validates one suite version across the root package, Gateway, Supervisor, Host Agent, and Flutter app. The immutable manifest includes `supervisorSchemaVersion: 7`, ordered Drizzle migration SHA-256 values, pinned Node identity, and every artifact size/hash.
- The fixed recovery helper exposes only bounded installer verbs. The public `gptremote-recovery://` URI remains limited to `start` and `restart`; install, migration, rollback, and deletion verbs cannot be invoked through that URI.
- Preflight rejects downgrades, protocol-major mismatches, a Supervisor database schema newer than the package, unknown Gateway migration history, and an over-new Gateway schema. Every rejection returns a stable code plus actionable remediation and occurs before files, tasks, processes, or operational data are mutated.
- Valid manifests up to 16 MiB are accepted; the final manifest is about 1.98 MiB with 6,722 artifacts and is written as UTF-8 without BOM so Unicode artifact paths remain exact.
- Activation verifies every staged artifact, writes `active-version.json` through an atomic write-through replace, and leaves the previous pointer untouched on verification failure.
- Upgrades stop the Supervisor through the fixed authenticated control pipe and wait for the descriptor to disappear plus the exact recorded process identity to exit. Managed Gateway/Host Agent descendants are closed by the Supervisor-owned process tree. Timeout paths return an error without a Force Stop or arbitrary PID/name kill.
- The pre-upgrade transaction backs up Supervisor SQLite, Gateway SQLite through the SQLite backup API, Host Agent identity, active pointer, Desired State, and login-trigger state. Task registration/start failures roll back to the previous active pointer, restore data, restore tasks and Desired State, and write explicit `rolling_back`, `rolled_back`, or `activated` transaction phases.
- Fresh installs activate and register login tasks but do not start a Supervisor during `activate-upgrade`; startup under test/user control remains deterministic. Upgrades still verify the restarted Supervisor exposes the restored Service Tree.

### Legacy Gateway migration

- Migration requires both a selected source and explicit confirmation. The default remains “Start with new data”.
- The source is opened read-only, checked with `quick_check`, and validated against the known Gateway schema and packaged Drizzle migration hashes before any destination is created.
- SQLite backup API is used so committed rows still present only in WAL are included. Source primary/WAL bytes are hashed before and after and must remain unchanged.
- Staging plus atomic rename prevents partial destinations. An existing destination is rejected without overwrite; a successful migration writes `migration-receipt.json` without token values. Rollback/failure cleanup removes only the owned staging directory.

### Uninstall safety

- Inno uninstall calls the fixed helper for graceful Supervisor shutdown and removal of both current-user login tasks. It does not use process-name/PID force-kill fallbacks.
- The custom “Delete local operations data” option is unchecked by default and requires a path-naming second confirmation. Silent deletion requires both `/DELETEOPERATIONSDATA` and `/CONFIRMDELETEDATA`.
- Default uninstall preserves the complete `%LOCALAPPDATA%\GPT Remote Operations` data root. Explicit deletion removes only that fixed data root; Codex CLI data and legacy migration sources are outside it and remain untouched.
- Uninstall removes the app version tree, active pointer, recovery helper, shortcuts, task registrations, and the software-owned HKCU key. Installer/helper errors use `SuppressibleMsgBox`, so silent failures return nonzero instead of hanging on a dialog.
- No database migration was added or renumbered. The Supervisor schema remains 7 because migrations 1–7 were already occupied and the ticket did not require an eighth schema.

### Automated evidence

- `cargo test` in `apps/service-supervisor` — all Supervisor, Host Agent-adjacent process fixtures, migration, persistence, control, rollback, and recovery tests passed; only the existing visible Windows notification smoke remained ignored.
- `operations_package` — 10 passed, including compatibility accept/reject, >1 MiB manifest, atomic activation success/failure, backup/restore, Desired State rollback, and explicit data deletion.
- `gateway_migration` — 5 passed, including WAL committed rows, source primary/WAL hash unchanged, destination collision, unknown schema, and unconfirmed rejection.
- `installer_helper` — 5 passed, including a real Supervisor plus Gateway descendant process tree, graceful shutdown, shutdown timeout without force-kill, and a real WAL migration through the helper.
- Packaging contract — 21 passed after the final source state.
- `pnpm verify` — PASS, full profile (`PASSED: full profile`): TypeScript 17 protocol tests, Gateway 26, Web 8, Rust suites, Flutter 69, PowerShell syntax 15 files, Browser E2E 7, LAN 29 under both `powershell.exe` and `pwsh.exe`, Packaging 21, Tracker 8, verification-gate 10, and worktree guard.
- `git diff --check` — PASS.

### Final installer

- `D:\code\gpt-remote-worktrees\gpt-remote-operations-15\output\installer\GPT-Remote-Operations-0.1.0-x64.exe`
- Size: `58,847,896` bytes
- SHA-256: `7ce6bc8eb890ca66fced628eb394905a6f533ce3c398525689aaa92fa15fd1c1`
- Sidecar: `output\installer\GPT-Remote-Operations-0.1.0-x64.exe.sha256` (matches)
- Inno Setup 6.7.3 compiled successfully and reports only its existing “non-commercial use” notice.

### Fresh-install smoke

Command:

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts\smoke-install-windows.ps1 `
  -InstallerPath output\installer\GPT-Remote-Operations-0.1.0-x64.exe `
  -TestRoot .scratch\installer-smoke-15-final7 `
  -KeepArtifacts
```

Result: `SMOKE_PASS`, `SERVICES=healthy`, `SMOKE_CLEANUP_COMPLETE`.

Evidence:

- `.scratch\installer-smoke-15-final7\artifacts\evidence.json`
- `.scratch\installer-smoke-15-final7\artifacts\cleanup.json`
- `.scratch\installer-smoke-15-final7\artifacts\operations-app-rendered.png`

The packaged suite ran without Node or Cargo on PATH, enrolled the fresh Host Agent, reached healthy Gateway/Host Agent/app-server states, dispatched the registered recovery URI, opened the Operations App, and passed single-instance checks. Cleanup evidence records `installRootPresent=false` and `operationalDataPreserved=true`; tasks, shortcuts, registry identities, and install root were absent. The rendered screenshot was inspected and showed the healthy Service Tree.

### Uninstall smoke

Command:

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts\smoke-uninstall-windows.ps1 `
  -InstallerPath output\installer\GPT-Remote-Operations-0.1.0-x64.exe `
  -TestRoot .scratch\uninstall-smoke-15-final4 `
  -KeepArtifacts
```

Result: `UNINSTALL_SMOKE_PASS`, `DEFAULT_UNINSTALL_PRESERVED=true`, `EXPLICIT_DELETE_REMOVED_DATA=true`.

Evidence: `.scratch\uninstall-smoke-15-final4\artifacts\evidence.json`.

The real Inno/wrapper flow proved default uninstall preserved both operational data and an external Codex data sentinel. A second isolated install followed by explicit `-DeleteData -ConfirmDeleteData` removed the operations data root while preserving the external Codex sentinel and removing the install root, both login tasks, and HKCU identities.

### Residual risks

- The installer is unsigned; distribution outside this trusted machine still needs code signing and SmartScreen reputation.
- Acceptance ran in the current interactive Windows user session, not a clean standard-user VM. A real sign-out/sign-in login-task test remains a release gate.
- Only the `0.1.0` release artifact exists on this branch, so the installer-to-installer upgrade from an older published release was not executed. Upgrade success/failure/recovery is covered with real filesystem, SQLite backup/restore, Desired State, activation, and process-tree fixtures; ticket 16 should repeat the scenario against two published release versions.

## Comments

- 2026-11-28 review fix: normal upgrade preflight, backup, and restore no longer read, hash, validate, copy, or restore Gateway SQLite or Gateway data. Backup covers only Supervisor state, Host Agent identity/data, active-version transaction, task state, and Desired State. A regression test makes the Gateway database unreadable and proves normal preflight still succeeds without changing its hash. The explicit, confirmed legacy migration remains a narrow read-only opaque SQLite backup exception and tests prove the source primary/WAL hashes are unchanged.
- 2026-11-28 review fix: Supervisor migration `8` now owns durable single-service Operation records and `clientOperationId` idempotency; migrations `1`-`7` were not renumbered. Startup fails interrupted queued/running operations instead of executing them again, while existing Stack Operation persistence remains unchanged.
- 2026-11-28 review fix: when setup exits after graceful shutdown but before activation, `DeinitializeSetup` restarts the old active suite and preserves rollback state without force-killing. A successful rollback already restarts the old suite, so setup marks that attempt before exiting and avoids a duplicate restart.
