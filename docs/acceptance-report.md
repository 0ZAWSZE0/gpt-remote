# Release Hardening Acceptance Report

Date: 2026-11-26
Environment: isolated Windows worktree `D:\code\gpt-remote-worktrees\release-hardening-review-fixes`
Scope: release-hardening implementation on branch `codex/release-hardening-review-fixes`

This report separates hermetic automated evidence from environment-dependent evidence. A hermetic browser PASS is not a live Gateway/Host/app-server PASS, and Chromium device emulation is not physical-phone acceptance.

## Automated hermetic checks

| Gate | Result | Evidence |
| --- | --- | --- |
| Full verification gate | PASS | `pnpm verify` runs TypeScript, Rust, PowerShell, real Chromium E2E, both-engine LAN command-boundary tests, tracker checks, verification-gate tests, and the worktree-mutation guard |
| Gateway tests | PASS | 21 tests, including sliding `/api/hosts` cookie refresh, logout/logout-all fail-closed behavior, WebSocket session revalidation, Host capability rejection, and signed reconnect handling |
| Real Chromium E2E | PASS | 7 hermetic Playwright tests against the fixed fixture; no live Owner password, Gateway, Host, or Thread required |
| Visual golden gate | PASS | Desktop dark, desktop light, and phone viewport screenshots compared with committed baselines and `--update-snapshots=none` |
| Browser diagnostics | PASS | Console errors/warnings, page errors, failed resources, HTTP 4xx/5xx responses, and password-form warnings are rejected by the hermetic fixture |
| Live-smoke harness boundary tests | PASS | 12 tests, including NOT RUN status `2`, Chromium-unavailable handling, fixture isolation, child-result-channel redaction, and raw/URL/JSON/HTML escaped-secret redaction |
| LAN command-boundary tests | PASS | 23 tests under both Windows PowerShell 5.1 and PowerShell 7; every failure class asserts an actionable `Next:` remediation |
| LAN module structure | PASS | Network/address/listener/health facts and firewall snapshot/validation/repair planning are separate modules behind a thin orchestrator |
| Tracker durability and schema | PASS | Tracker checker tests cover missing/duplicate/cross-schema Type and Status metadata; durable tracker files are tracked and `.scratch/` remains ignored |

The full gate is authoritative. The fast pre-commit profile remains limited to fast TypeScript/Rust/PowerShell/tracker checks and does not run the Chromium E2E or LAN command-boundary suites.

## Live smoke

**Result: NOT RUN / pending.**

`pnpm live:smoke` was invoked without live prerequisites and returned exit status `2` with `LIVE SMOKE: NOT RUN` for the missing opt-in flag, Gateway URL, Owner password, and loaded Thread. No real Gateway, online Host Agent, official app-server, or prompt-created real Turn was available in this environment.

No live Gateway/Host E2E PASS and no real Turn PASS are claimed. Ticket 05 remains `ready-for-human` until the Owner supplies a real run and records the remaining evidence.

## LAN preflight

**Result: NOT READY in this non-admin/unstarted environment.**

Read-only invocation:

```powershell
pnpm lan:preflight -LanAddress 192.168.110.101
```

Observed evidence:

- PASS: `192.168.110.101` is an RFC1918 private IPv4 address.
- PASS: the adapter is Up with the Private network profile.
- FAIL: the current shell is not elevated.
- FAIL: no TCP listener on port 8787.
- FAIL: local and LAN health endpoints are unavailable because the Gateway is not started.
- FAIL: the managed Private-profile firewall rule is missing.
- FAIL: effective ActiveStore firewall policy inspection was denied without elevation.

The command returned exit status `1`, `LAN readiness: NOT READY`, and concrete `Next:` commands. No firewall or network configuration was changed.

## Physical phone

**Result: unverified / pending.**

No physical iPhone or Android device was available. Chromium phone emulation is not accepted as physical-device evidence. Ticket 07 remains `ready-for-human` until the Owner completes the physical-device checklist and records the platform and viewport conditions.

## Remaining human acceptance gaps

- Real live smoke against the configured Gateway, online Host Agent, official app-server, and preloaded Thread (ticket 05).
- Physical-phone LAN acceptance, including a real Turn and completion notification (ticket 07).
