# Ticket 16 - Real Windows Release Acceptance

> Snapshot: 2026-11-28 Asia/Shanghai
> Branch: `codex/gpt-remote-operations-16`
> Implementation/evidence commit: `faa0bed598e1da99a2abaa1d4d97d13f1d3b8904`
> Integration tip: `4646d7f27e48f9b3ca8a9b67786a0dd02f891fef` (ancestor of the evidence commit)
> Ticket status: `ready-for-human`; this is not a release acceptance or `resolved` claim.

The full verification gate was run before the durable-report commit on the final tested worktree. That worktree contained `faa0bed` plus the finalization-only test-harness changes in this change set; the Worktree guard passed. The installer used by the Windows evidence remained final A `fdeb148ee242d2606561aec954898464b6eff63697c6dc90abf77df4f59e650f`.

`faa0bed` changes `apps/service-supervisor/src/notifications.rs` only inside `#[cfg(test)] mod windows_tests`; it does not change the production notification path. Therefore final A built at that commit did not require a rebuild for that test-only change. The fresh-install evidence was produced at `faa0bed` against final A `fdeb...`, not against an older artifact.

## Automated evidence

| Gate                        | Result            | Evidence                                                                                                                                                                          |
| --------------------------- | ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm verify` full profile  | PASS, exit code 0 | All reported layers passed: TypeScript, Rust, Flutter, PowerShell, Browser E2E, Windows Operations, LAN, Packaging, Tracker, Worktree; final line `[verify] PASSED: full profile` |
| Protocol                    | PASS              | 17 operations-protocol tests; generated OpenAPI/WebSocket artifacts check passed                                                                                                  |
| Gateway and Web             | PASS              | Gateway 26 tests; Web 8 tests; typecheck, lint, and builds passed                                                                                                                 |
| Rust Host Agent             | PASS              | All unit and integration suites passed, including app-server restart, timeout, and Job Object cleanup                                                                             |
| Rust Supervisor             | PASS              | Format, Clippy with `-D warnings`, all unit/integration suites, and doctests passed                                                                                               |
| Flutter                     | PASS              | 94 tests passed, analyze clean, format reported 0 changed, Windows release build succeeded                                                                                        |
| Browser E2E                 | PASS              | 7 Playwright tests; snapshots were not auto-updated (`--update-snapshots=none`)                                                                                                   |
| PowerShell                  | PASS              | Syntax check passed for 18 files                                                                                                                                                  |
| Windows Operations evidence | PASS              | Fresh evidence plus process-fixture evidence validated together; screenshot 1264x761                                                                                              |
| LAN/firewall tests          | PASS              | 29 tests under each of `powershell.exe` and `pwsh.exe`; all 58 passed                                                                                                             |
| Packaging                   | PASS              | 26 contract tests passed                                                                                                                                                          |
| Tracker                     | PASS              | Tracker tests 8, durability check, verification-gate tests 10                                                                                                                     |
| Worktree                    | PASS              | No tracked working-tree change occurred during the full verification run                                                                                                          |

### Real process fixtures

The separate Windows process fixture emitted machine-readable evidence with SHA-256 `67e28f520f0c4d0add26e631ae6d311d65e45b4752ff10c252048f0b893e4873` at commit `faa0bed...`.

- `timeout`: `stop-timed-out`; process left running and not force-killed.
- `forceStop`: `succeeded`; managed process stopped.
- `autoRecovery`: process and instance IDs changed; recovered state `running` / `healthy`.
- `unmanagedDetection`: external instance detected as `unmanaged`; control request rejected with `unmanaged_instance_present` and the foreign process was shut down gracefully.

The acceptance fixture was run three consecutive times after correcting a startup-operation race; all three passed in 4.43s, 4.35s, and 4.48s. The earlier 409 failure and its exact text are recorded below.

### UI baselines

- Committed golden files: 38 total.
- Added by this ticket relative to integration tip `4646d7f`: 24.
- Coverage includes 1440x900 light/dark, 1024x720, DPR 1.5 and 2.0, keyboard focus, all Failure Categories, stack/service confirmations, force-stop, restart, cached replay gap, and app-server active-turn confirmation.
- Flutter and Playwright visual tests passed without updating baselines.

## Windows integration evidence

### Fresh install

Evidence: fresh evidence SHA-256 `3454e8d29702c2e168ed52c54165f6b60085f989f4e892707cc702783d4e677a`; commit `faa0bed...`; installer A `fdeb148ee242d2606561aec954898464b6eff63697c6dc90abf77df4f59e650f`.

- `SMOKE_PASS`; three managed services reached `healthy`.
- Production AUMID `GPTRemote.Operations`; app window title `GPT Remote Operations`; single instance enforced.
- Both Node and Cargo were absent from PATH during the packaged-app run.
- No Program Files write, no arbitrary force-kill, and per-user task policy checked.
- Fresh-install/flight evidence covers `start`, `stop`, `forceStop`, `nestedAppServerRestart`, and `stackOrdering`; the process fixture contributes `timeout`, `autoRecovery`, and `unmanagedDetection`.
- The full verifier now accepts the fresh artifact and process coordinates together rather than incorrectly requiring all eight scenarios to live in one JSON file.

### Firewall and network

- Firewall profile/rule hashes were unchanged before/after the fresh run.
- Network interface, route, WinHTTP proxy, and sampled HKLM host-key hashes were unchanged.
- Both management endpoints remained loopback-only.
- No firewall configuration command was run as part of this acceptance work.

### Upgrade A -> B and failure rollback

Evidence SHA-256: `5dabf64fb949811cdc84685cd4837eedac8b26d92fd01b491e7c1e3df8931b75`; commit `faa0bed...`.

| Artifact  | Version | SHA-256                                                            |
| --------- | ------- | ------------------------------------------------------------------ |
| Final A   | 0.1.0   | `fdeb148ee242d2606561aec954898464b6eff63697c6dc90abf77df4f59e650f` |
| B         | 0.1.1   | `68c81a7bad2b222f0a6e70ba238479982d03cf9277989aef753e6ee4ff8ea336` |
| Failure B | 0.1.1   | `5b3d4511611e16abf58e4a1256914474cee709f4589a16d1380082f358b9bec8` |

- Failure B rolled back to A (`rolled_back`); active version returned to `0.1.0`; task action returned to A; data marker hash was preserved.
- Normal upgrade activated B; active version became `0.1.1`; both version payloads remained present; login tasks were re-registered to B; Desired State was restored.
- Old Supervisor A exited and the descriptor was replaced before the new generation became active.
- Manifest counts: A 6723 artifacts, B 6722 artifacts.

### Legacy migration

Evidence SHA-256: `21689f3fc7076db1377479439b82aa2e84ffea3a97f66d666cc756ad3c08b013`; commit `faa0bed...`; final A `fdeb...`.

- Default migration choice rejected: exit code 1, no destination created, source unchanged.
- Explicit accept succeeded: source unchanged, source hash list identical before/after.
- WAL-only committed row was included; migration count `1`; marker `present`.
- Receipt SHA-256: `8843e6553926d90641ec4033ae557e55b91df5aeb4574c702a48f1a238394430`.
- Destination database SHA-256: `bb0a94864c37ec01500ee9de8b363037e47fb36a0ca9d988be148ec3cbe18078`.

### Uninstall preservation and explicit deletion

Evidence SHA-256: `f0d5301a72d8f8a97500396c4859a528900fcc767fed981eb9c447c658a3341f`; final A `fdeb...` (version `0.1.0`).

This evidence is reused with an explicit provenance note: its JSON has no commit field, but it records the same final A artifact hash and was produced against that installer. The uninstall wrapper and recovery helper are unchanged from integration tip `4646d7f`; the artifact itself contains the final installer/uninstall logic.

- Default uninstall preserved the operations data root and an external Codex-data sentinel.
- Default uninstall removed the install root, both login tasks, and owned HKCU identities.
- Explicit delete required explicit data/confirmation flags; operations data root was removed and external Codex data remained preserved.

### Toast / notification evidence

Evidence SHA-256: `704d5a05b253fc3d0ebaa1311a3a88b0877dd5c8be8bef018bedd5ff5c6dcc04`.

- AUMID `GPTRemote.Operations` matched.
- WinRT notification history count: `1`.
- The unique marker matched the toast content.
- Operations App was not running when the installed-identity toast was posted.
- **Residual:** no screenshot or other evidence shows the toast visible in Notification Center. Human visual confirmation and Owner sign-off are still required.

## Residual human-only items

These items are intentionally unchecked in Ticket 16 and prevent `resolved`:

- [ ] Run a real sign-out/sign-in test on a clean standard-user Windows VM and confirm both per-user scheduled startup paths.
- [ ] Capture/visually confirm the toast in Notification Center using the final installed identity; history/marker/AUMID evidence alone is not visual acceptance.
- [ ] Perform a manual DPI and accessibility visual review on real hardware, including screen-reader/keyboard acceptance beyond automated goldens.
- [ ] Sign the final installer/binaries with the release certificate and execute the SmartScreen/distribution check.
- [ ] Exercise a real external Codex CLI login and one minimal app-server Turn; fixture app-server lifecycle evidence is not a real Turn.
- [ ] Owner signs the final artifact hashes, residual decisions, and release decision.

## Verification failure and recovery log

The following long-run failures occurred during finalization and are recorded verbatim rather than hidden:

1. Initial `pnpm verify` environment recovery: `.scratch\verify-full-faa0bed.log`

   ```text
   . prepare: 'husky' is not recognized as an internal or external command,
   VERIFY_EXIT_CODE=1
   ```

2. First substantive full gate: `.scratch\verify-full-faa0bed-r2.log`

   ```text
       = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_if
       = help: to override `-D warnings` add `#[allow(clippy::collapsible_if)]`
   Operations process evidence is missing or failed: timeout
   VERIFY_EXIT_CODE=1
   ```

   Corrected the Clippy-collapsible test helper and taught the E2E verifier to compose fresh evidence with the independent process-fixture evidence.

3. Compatibility failure in the verifier: `.scratch\verify-full-faa0bed-r3.log`

   ```text
   'Get-FileHash' is not recognized as the name of a cmdlet, function, script file, or operable program. Check the
       + CategoryInfo          : ObjectNotFound: (Get-FileHash:String) [verify-operations-windows-e2e.ps1], CommandNotFou
   VERIFY_EXIT_CODE=1
   ```

   Replaced the module-dependent hash call with a .NET SHA-256 helper.

4. Real process-fixture startup race: `.scratch\verify-full-faa0bed-r4.log`

   ```text
   assertion `left == right` failed: {"error":{"code":"operation_in_progress","message":"A conflicting Gateway Service Operation is already in progress.","remediation":"Wait for the current operation to finish before retrying."}}
     left: 409
    right: 202
   VERIFY_EXIT_CODE=1
   ```

   Added bounded retry only for the stable `operation_in_progress` response, then ran the process fixture three consecutive times successfully.

5. Final full gate: `.scratch\verify-full-faa0bed-r5.log`

   ```text
   [verify] PASS TypeScript
   [verify] PASS Rust
   [verify] PASS Flutter
   [verify] PASS PowerShell
   [verify] PASS Browser E2E
   [verify] PASS Windows Operations
   [verify] PASS LAN
   [verify] PASS Packaging
   [verify] PASS Tracker
   [verify] PASS Worktree
   [verify] PASSED: full profile
   VERIFY_EXIT_CODE=0
   ```

## Reproduction

Set both Windows evidence inputs so the full gate is not silently skipped:

```powershell
$env:GPT_REMOTE_OPERATIONS_E2E_EVIDENCE = '<fresh-install evidence.json>'
$env:GPT_REMOTE_OPERATIONS_PROCESS_EVIDENCE = '<process-fixture evidence.json>'
$env:GPT_REMOTE_OPERATIONS_E2E_SUMMARY = '<summary output path>'
pnpm verify
```

Real smoke commands use the checked-in scripts:

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/smoke-install-windows.ps1 -InstallerPath <A> -TestRoot <scratch> -KeepArtifacts
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/smoke-upgrade-windows.ps1 -InstallerA <A> -InstallerB <B> -FailureInstallerB <FailureB> -TestRoot <scratch> -KeepArtifacts
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/smoke-migration-windows.ps1 -InstallerPath <A> -TestRoot <scratch> -KeepArtifacts
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/smoke-uninstall-windows.ps1 -InstallerPath <A> -TestRoot <scratch> -KeepArtifacts
```

Raw `.scratch` evidence, databases, tokens, SIDs, and usernames are intentionally excluded from version control. Only this report and the sanitized machine-readable summary are durable.
