# 14: Per-user Suite Installer

**What to build:** The Owner can install one version-consistent GPT Remote Operations suite under the current Windows user and launch a working Service Tree without installing Node or Rust separately.

**Blocked by:** 07 (Stack Operations), 08 (Configuration Apply and Rollback), 10 (Redacted Log Streaming), 11 (Windows Failure Notifications), 12 (Supervisor Login Startup and Recovery), 13 (Settings and Network Readiness)

**Type:** implementation

**Status:** resolved

- [x] A per-user installer packages Flutter App, Rust Supervisor, Host Agent, Gateway artifacts, and a pinned Node runtime without requiring administrator privileges.
- [x] Codex CLI remains external and is resolved from the Owner's environment.
- [x] Installation registers the Supervisor login task, notification identity, Start Menu shortcut, and single-instance behavior.
- [x] A fresh install can start the stack, display the Service Tree, and open the Operations App.
- [x] Installer and fresh-install tests prove no Program Files writes, no Node/Rust prerequisite, and no LAN/Firewall changes.

## Answer

Implemented ticket 14 on `codex/gpt-remote-operations-14`.

### Installer and layout

- `packaging/product.json` freezes the product, AUMID, URI scheme, task names, protocol major, and pinned Node identity. `packaging/GPTRemoteOperations.iss` builds a per-user Inno Setup installer with `PrivilegesRequired=lowest`.
- `scripts/package-windows.ps1` builds and stages the Flutter Operations App, release Supervisor and recovery helper, Host Agent, built Gateway plus a hoisted production dependency deployment, built Web Control Plane, Network Readiness scripts, and pinned Node `v22.23.5`. The official Node archive SHA-256 is pinned to `4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3`.
- The install root is `%LOCALAPPDATA%\Programs\GPT Remote Operations`. The immutable payload is under `versions\0.1.0`, while mutable Operations data remains under `%LOCALAPPDATA%\GPT Remote Operations`. Codex is never bundled; the Host Agent resolves the Owner's external Codex command and the Supervisor resolves the packaged `node\node.exe` by absolute path.
- Stable identities are `GPTRemote.Operations` for the Start Menu shortcut, runtime AUMID, and single-instance mutex; `gptremote-recovery://start` and `/restart` for recovery; and the two current-user tasks under `\GPT Remote Operations\<SID>`. Windows normalizes host-only URIs to a trailing slash, so the helper accepts only that normalized form in addition to the exact start/restart URIs and still rejects all other URI paths, queries, and privileged verbs.
- `scripts/install-windows.ps1` and `scripts/uninstall-windows.ps1` provide the current-user install/removal entry points. `scripts/smoke-install-windows.ps1` provides the disposable fresh-install acceptance harness.

Built artifact:

- `D:\code\gpt-remote-worktrees\gpt-remote-operations-14\output\installer\GPT-Remote-Operations-0.1.0-x64.exe`
- Size: `57,776,285` bytes
- SHA-256: `826869fec444e288dedfc6d8811b4d54eb949e4923448fef1a5ca9436bfb1fdd`
- Sidecar: `output\installer\GPT-Remote-Operations-0.1.0-x64.exe.sha256` (matches)

Inno Setup 6.7.3 was provisioned user-locally at `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`; no administrator installation was used.

### Fresh-install evidence

Command:

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts\smoke-install-windows.ps1 `
  -InstallerPath output\installer\GPT-Remote-Operations-0.1.0-x64.exe `
  -TestRoot .scratch\installer-smoke-final-14q `
  -KeepArtifacts
```

Result: `SMOKE_PASS`, `SERVICES=healthy`, `SMOKE_CLEANUP_COMPLETE`.

Retained evidence:

- `.scratch\installer-smoke-final-14q\artifacts\evidence.json`
- `.scratch\installer-smoke-final-14q\artifacts\cleanup.json`
- `.scratch\installer-smoke-final-14q\artifacts\operations-app-rendered.png`

The smoke installed into a disposable directory with process `PATH` reduced to `System32` and `SystemRoot`; both `nodeOnPath` and `cargoOnPath` were `false`. The installed Node reported `v22.23.5`. The fresh Gateway setup and Host enrollment completed (`enrollmentApproved=true`), and Gateway, Host Agent, and nested Codex app-server all reported `running` / `healthy`; app-server initialization was `initialized`.

The two current-user tasks were present with `InteractiveToken`, `IgnoreNew`, and `PT0S` execution-time policy and without `HighestAvailable`. Both Start Menu shortcuts existed and exposed AUMID `GPTRemote.Operations`. A real ShellExecute dispatch of the registered `gptremote-recovery://start` URI succeeded through the normalized `start/` form (`already_running` for the already-started Supervisor). The Operations App opened with title `GPT Remote Operations`; a duplicate launch exited while the original process remained alive.

No Program Files installation was created. The firewall snapshot was unchanged: profile hash `284ffff18bb35c6b3099d47f8cfaf84d84f121df8ca1d4571ae306817bf0da53`, 792 rules before and after, and rule hash `81c6314ab8758ad796fd485bf0f55bdd739889eb2b6f222243500a31ef7370fd`. Cleanup evidence confirms both tasks, both shortcuts, all three HKCU identity keys, and the install root were absent after the run. The rendered screenshot was inspected visually and showed the healthy Service Tree with Gateway and Host Agent visible.

### Repository verification

- `pnpm verify` — PASS, full profile (`PASSED: full profile`), including TypeScript, Rust/Host Agent/Supervisor, Flutter 69 tests and Windows release build, Browser E2E 7 tests, LAN tests under both `powershell.exe` and `pwsh.exe`, packaging contract 8 tests, tracker checks, and verification-gate 10 tests.
- PowerShell syntax — PASS, 14 files.
- `git diff --check` — PASS.

### Residual risks

- The installer is unsigned. Distribution outside the Owner's trusted machine still requires code signing and SmartScreen reputation; this remains a release gate.
- The smoke ran in the current interactive Windows user session, not a clean standard-user VM. A real sign-out/sign-in login-task and toast session belongs to ticket 16 release acceptance.
- The Codex app-server component used the repository's fixture process, not a real ChatGPT/Codex desktop bridge. The desktop runtime remained external as required.
- Flutter native UIA exposes only `FLUTTERVIEW`; the healthy Service Tree proof is the rendered screenshot plus Supervisor API evidence, not native accessibility text. Ticket 16 should retain the clean-machine, upgrade, migration, and uninstall acceptance work.
