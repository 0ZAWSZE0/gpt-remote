# Ticket 16 - Real Windows Release Acceptance

> Snapshot: 2026-11-28 Asia/Shanghai
> Branch: `codex/gpt-remote-operations-review-fixes`
> Implementation/evidence commit: `72331f3c665f7bf62a59c4434405342973729e0b`
> Integration tip: `03e93c99613c0bb3a3abd4ddddff4a6f181a740d` (ancestor of the evidence commit)
> Ticket status: `ready-for-human`; this is not a release acceptance or `resolved` claim.

The previous Ticket 16 artifact set and hashes were superseded by the review-fix implementation. The final operations review-fix evidence was produced from the same implementation commit as the source used to build A and B. The acceptance report keeps the remaining human-only checks unchecked.

## Final artifacts

| Artifact                                | Version | Source commit                              | SHA-256                                                            |
| --------------------------------------- | ------- | ------------------------------------------ | ------------------------------------------------------------------ |
| A, normal install                       | 0.1.0   | `72331f3c665f7bf62a59c4434405342973729e0b` | `a0d0ffac3fb4f4d6b86acf6441cf877c696813819bd0704bd821371961d6a019` |
| B, normal upgrade                       | 0.1.1   | `72331f3c665f7bf62a59c4434405342973729e0b` | `8f1ffeaaea082a1e242cdc688e6176a8b7a9c7063452f7760a73d18214a56f16` |
| B, activation-failure injection         | 0.1.1   | `72331f3c665f7bf62a59c4434405342973729e0b` | `f50fc9fea4fbc279db29f04a417c5f3bebb094f93f575a937fc7c00b30845a14` |
| B, post-shutdown interruption injection | 0.1.1   | `72331f3c665f7bf62a59c4434405342973729e0b` | `e3bcdc233a273c07f4f0609da5ef0dbe7b726f46a674fe2f754c6528e23a73dd` |

The failure-injection installers are test-only builds. They were compiled from the same staged payload with explicit Inno defines and were not presented as production releases.

## Automated evidence

| Gate                        | Result            | Evidence                                                                                                                                                   |
| --------------------------- | ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm verify` full profile  | PASS, exit code 0 | `.scratch/verify-final-review.log`, SHA-256 `18e57381e6ed091fd9b0e1150ed13231dc1187588ec9714c5eca58bdaa4e0f14`; final line `[verify] PASSED: full profile` |
| Operations protocol         | PASS              | 17/17 tests; generated OpenAPI/WebSocket contract check passed                                                                                             |
| Gateway and Web             | PASS              | Gateway 26/26; Web 8/8; typecheck, lint, and builds passed                                                                                                 |
| Rust Host Agent             | PASS              | 22 total tests: 12 unit, 5 control, 5 observation                                                                                                          |
| Rust Supervisor             | PASS              | All suites passed; aggregate Rust test results include 181 passed, 0 failed, and 2 intentionally ignored interactive Windows toast tests                   |
| Flutter                     | PASS              | 100/100 tests; analyze clean; format unchanged; Windows release build passed                                                                               |
| Browser E2E                 | PASS              | 7/7 Playwright tests; snapshots were not auto-updated                                                                                                      |
| PowerShell                  | PASS              | Syntax check passed for 18 files                                                                                                                           |
| LAN/firewall                | PASS              | 29/29 under each of `powershell.exe` and `pwsh.exe` (58 total), no firewall mutation in the inspection test                                                |
| Packaging                   | PASS              | 29/29 contract tests                                                                                                                                       |
| Tracker                     | PASS              | 8/8 tracker tests; durability check passed                                                                                                                 |
| Verification gate           | PASS              | 10/10 verifier tests                                                                                                                                       |
| Worktree                    | PASS              | No tracked working-tree change occurred during the full verification run                                                                                   |
| Windows Operations evidence | PASS              | Fresh and process-fixture evidence composed successfully; screenshot 1264x761; loopback-only management listeners; no force-kill                           |

## Live desktop bridge evidence

A real Chromium smoke passed against the locally installed ChatGPT/Codex desktop app-server binary on 2026-11-28. The run used an isolated Gateway at `http://127.0.0.1:18787`, enrolled a fresh Host Agent, and did not invoke any ChatGPT/OpenAI login, provider, credential, or configuration path.

| Check                                         | Result | Evidence                                                                          |
| --------------------------------------------- | ------ | --------------------------------------------------------------------------------- |
| Real Chromium owner setup and Host enrollment | PASS   | Web UI reached `Online`; Host Agent used desktop `codex.exe` `0.171.0-alpha.13.2` |
| Desktop app-server initialization             | PASS   | Host Agent `0.1.0` initialized the nested desktop app-server                      |
| Loaded Thread read/edit readiness             | PASS   | `pnpm live:smoke` checked the loaded Thread through the live Web Control Plane    |
| Prompt-created Thread and streaming response  | PASS   | `item/agentMessage/delta` observed before `turn/completed` for the new Thread     |
| Completion notification                       | PASS   | `Codex finished a turn.` toast observed by the live browser test                  |
| Login/provider mutation                       | NONE   | Suite did not perform or modify ChatGPT/OpenAI login or provider configuration    |

Evidence artifacts:

- `pnpm live:smoke` log: `output/playwright/real-desktop-bridge-20261128.log`, SHA-256 `dbb5c5b2d94801c629f49d1dbb00abaeb8d646ec2940a4e82464dae7e61d551c`.
- Sanitized main-panel screenshot: `output/playwright/real-desktop-bridge-20261128.png`, 967x1277, SHA-256 `ef77ba24b52d6032d61ed2c3491ddfe5ec582cd5db28193d11a5f464a6f922fd`.

## Windows integration evidence

| Smoke              | Evidence SHA-256                                                   | Result                                                                                                                                                                              |
| ------------------ | ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Fresh install      | `826c7e2803389720f0ba30e9ec574d743869a4364e89bde977e7f07622b3ae1a` | PASS; all three managed services healthy, AUMID and single-instance window verified, operations screenshot captured, no firewall/network change, no force-kill                      |
| Upgrade / rollback | `50175452ac918e66b9729d27304df3ff279e4d43dacd0b0d3c8c081e3bec3c1b` | PASS; failure B rolled back to A, post-shutdown interruption restarted A with phase `backup_complete`, normal B activated, tasks and Desired State preserved, data marker preserved |
| Legacy migration   | `9ad5523dbd439b6822b725970ae50f73c2bdfac4d967cb7433ca5d6b23813231` | PASS; default reject created no destination, explicit accept succeeded, WAL-only marker included, source primary/WAL hashes unchanged                                               |
| Uninstall          | `09ded1c2a30aa23f478ef4cd50837283cd34eeadcb9d3fc50482e0d705b5d387` | PASS; default uninstall preserved operations and external Codex data; explicit confirmed delete removed owned operations data only                                                  |
| Process fixture    | `26556b8cdfe277546ee3f654513d3a1d2e0815b34ec53eeee945abf9db2930a5` | PASS; timeout, force-stop, auto-recovery, and unmanaged detection scenarios                                                                                                         |
| Composed summary   | `9761e09edf665145212d46e06c26c5521d813c0ea0e43a0eb32277fff857578f` | PASS; fresh + process evidence match commit `72331f3` and A `a0d0...`                                                                                                               |

### Upgrade interruption behavior

The interruption package was compiled with `FAIL_AT_POST_SHUTDOWN=1`. The smoke recorded:

- active version remained `0.1.0`;
- task target remained `0.1.0`;
- rollback phase was `backup_complete`;
- Gateway stayed running and Host Agent stayed stopped;
- `noForceKill` was `true`.

The activation-failure package used `FAIL_AT_ACTIVATION=1` and completed the documented rollback to A. Neither failure path uses an arbitrary PID/name force-kill.

### Explicit legacy migration exception

ADR-0017 and the spec record the only Gateway database exception: an explicitly confirmed one-time legacy migration may copy opaque SQLite bytes through a read-only SQLite backup to a new destination. It must not parse Thread content or modify the source. The migration smoke verifies that the source primary and WAL hashes are unchanged and that no destination is created when the default choice is rejected. Normal observation, operations, upgrade backup/restore, and rollback never read, copy, hash, validate, or restore the Gateway database.

### Unmanaged process safety

ADR-0019 and the spec record that an Unmanaged Instance is observable but never automatically signalled, adopted, or terminated. The UI instructs the Owner to stop the external process manually, refresh and confirm that it exited, then use Start so the Supervisor launches a Managed Instance. The process fixture verifies a control request is rejected while the external process remains running and is stopped gracefully through its own fixture input afterward.

## Human-only residuals

The remaining unchecked checks prevent `resolved` / release acceptance:

- [ ] Run a real sign-out/sign-in test on a clean standard-user Windows VM and confirm both per-user scheduled startup paths.
- [ ] Visually confirm the final installed-identity toast in Notification Center; automated emission/cooldown tests and WinRT history are not visual acceptance.
- [ ] Perform manual DPI and accessibility review on real hardware, including screen-reader and keyboard checks beyond automated goldens.
- [ ] Sign the final installer and binaries with the release certificate and execute the SmartScreen/distribution check.
- [x] Exercise the Web UI through the Owner's existing ChatGPT/Codex desktop app-server; PASS on 2026-11-28 with the desktop `codex.exe` app-server, live streaming, completion notification, and no ChatGPT/OpenAI login touched. See the live bridge evidence above.
- [ ] Owner signs the final artifact hashes, residual decisions, and release disposition.

## Reproduction

Set both evidence inputs so the full verification gate cannot silently skip the Windows layer:

```powershell
$env:GPT_REMOTE_OPERATIONS_E2E_EVIDENCE = '<fresh-install evidence.json>'
$env:GPT_REMOTE_OPERATIONS_PROCESS_EVIDENCE = '<process-fixture evidence.json>'
$env:GPT_REMOTE_OPERATIONS_E2E_SUMMARY = '<summary output path>'
$env:CI = 'true'
$env:PNPM_CONFIG_PRODUCTION = 'false'
pnpm verify
```

The checked-in smoke scripts used for this report are `scripts/smoke-install-windows.ps1`, `scripts/smoke-upgrade-windows.ps1`, `scripts/smoke-migration-windows.ps1`, and `scripts/smoke-uninstall-windows.ps1`. Raw databases, tokens, SIDs, usernames, and runtime artifacts are intentionally excluded from version control; only this report and the sanitized JSON summary are durable.
