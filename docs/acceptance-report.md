# Web Control Plane Acceptance Report

Date: 2026-11-26
Environment: Windows, `D:\code\gpt-remote`, Codex app-server `0.172.0`
Network: private LAN, Gateway `0.0.0.0:8787`

## Automated checks

| Gate | Result | Evidence |
| --- | --- | --- |
| Protocol build | PASS | `pnpm build` |
| TypeScript typecheck | PASS | `pnpm typecheck` |
| Gateway tests | PASS | 10 tests: auth, SPA routing, capability gate/policy, Ed25519, Lease, approval relay |
| Web unit tests | PASS | 8 tests: Timeline, Composer, ApprovalCard |
| Host Agent tests | PASS | 2 Rust tests: identity persistence and enrollment code lifecycle |
| Real Chromium E2E | PASS | 5 Playwright tests against the live Gateway and Codex Host |
| Browser console/resource gate | PASS | No console error/warning, no failed HTTP resources, no password-form warning |
| Desktop 1440x900 golden | PASS | `apps/web/e2e/__screenshots__/thread-desktop-dark-1440x900.png` |
| Desktop light-theme golden | PASS | `apps/web/e2e/__screenshots__/thread-desktop-light-1440x900.png` |
| Phone 390x844 golden | PASS | `apps/web/e2e/__screenshots__/thread-phone-dark-390x844.png` |
| Real Turn round trip | PASS | Prompt created a Thread, reached app-server, streamed a response, and raised the completion toast |

The Playwright run also exercises the phone drawer, model/reasoning bottom sheet, Activity bottom sheet, desktop Activity panel, root SPA route, and a real Codex response.

## Manual Chromium visual checks

- Desktop dark home and Thread layouts reviewed at `1440x900`.
- Desktop light home and Thread layouts reviewed at `1440x900`.
- Phone dark Thread layout reviewed at `390x844`.
- Phone model/reasoning bottom sheet reviewed after fixing its `backdrop-filter` containing-block bug.
- Phone Activity bottom sheet reviewed.
- Composer placeholder clipping and login favicon/MIME issues were found in Chromium and fixed.

Manual captures used for the review are under ignored `output/playwright/`; the committed visual gates are the three golden PNGs above.

## LAN checks

- Gateway listens on all interfaces and reports `http://192.168.110.101:8787`.
- `http://192.168.110.101:8787/api/health` returned HTTP 200 from the host machine.
- A Windows Private-profile firewall rule script is provided at `scripts/configure-firewall.ps1`.
- No firewall rule was created during this run because the current PowerShell session was not elevated.

## Physical-device checks

Not completed. No physical phone was available to the agent in this run. Chromium device emulation is not treated as a substitute for the physical-phone acceptance gate.

## Unverified/remaining release work

- Physical iPhone/Android access over the same LAN.
- Creation of the Windows firewall rule requires an Administrator terminal.
- Tauri Tray and Windows installer.
- Attachment upload and 24-hour temporary Host cleanup.
- Remote access, tunnel, TLS and extra network hardening.
- Background/lock-screen notifications.
- Full per-method app-server version negotiation. The required Host capability gate and fail-closed rejection are implemented.