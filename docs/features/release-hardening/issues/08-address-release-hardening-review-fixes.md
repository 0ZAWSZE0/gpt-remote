# 08: Address release-hardening review fixes

**What to build:** Resolve every Standards and Spec finding from the release-hardening review without weakening the existing product boundary or claiming human-only acceptance.

**Blocked by:** None (review remediation is independent of human-only acceptance)

**Type:** implementation

**Status:** resolved

- [x] Document one implementation-ticket Type/Status schema and keep wayfinding separate.
- [x] Normalize release-hardening tickets and reject missing, duplicate, unknown, or cross-schema metadata.
- [x] Split LAN network facts and firewall policy from the thin readiness orchestrator.
- [x] Replace repeated live-smoke HTTP/WebSocket fixture setup with one isolated parameterized helper.
- [x] Centralize Host platform, agent version, and capabilities in a `HostMetadata`/`HostDescriptor` value type.
- [x] Localize the unused exported golden-path helper.
- [x] Revalidate browser WebSocket sessions per message and close revoked or expired sockets.
- [x] Separate hermetic checks, live smoke, LAN preflight, and physical-phone evidence in the acceptance report.
- [x] Add Chromium E2E and both-engine LAN suites to the full verification profile only.
- [x] Refresh sliding cookies on normal authenticated HTTP use and fail closed without a cookie for revoked or expired sessions.
- [x] Redact raw, URL-encoded, JSON-escaped, and HTML-escaped secret forms at the live-smoke command boundary.
- [x] Require actionable `Next:` remediation for every LAN preflight failure class.

## Answer

The release-hardening review findings are implemented on `codex/release-hardening-review-fixes`. The tracker schema distinguishes implementation tickets (`Type: implementation`) from wayfinding tickets and gives `resolved` an explicit closure meaning; `ready-for-human` remains an open acceptance status. All numbered release-hardening implementation tickets now carry the same Type/Status schema.

`scripts/lan-readiness.psm1` is a thin composition layer over `scripts/lan-network.psm1` and `scripts/lan-firewall.psm1`. Live-smoke tests use one parameterized HTTP/WebSocket fixture per case, and Host metadata is derived through one descriptor/column mapping path in the Gateway. Browser WebSocket frames revalidate their session before routing work, while authenticated HTTP requests refresh sliding cookies without refreshing revoked or expired sessions.

`pnpm verify` now runs the real Chromium E2E suite and both PowerShell-engine LAN command-boundary suite; `pnpm verify:precommit` does not. Process-boundary tests prove that omission or failure of either new release layer fails the full gate.

Verification:

- `pnpm --dir apps/gateway test`: 21 tests passed.
- `pnpm --dir apps/web test:e2e`: 7 tests passed in real Chromium with committed goldens and no-skip update policy.
- `pnpm test:live-smoke:harness`: 12 tests passed.
- `pnpm test:lan`: 23 tests passed under Windows PowerShell 5.1 and 23 under PowerShell 7.
- `pnpm test:verify`: 7 tests passed.
- `pnpm test:tracker`: 8 tests passed.
- `pnpm live:smoke` without live prerequisites: exit `2`, `LIVE SMOKE: NOT RUN`.
- `pnpm lan:preflight -LanAddress 192.168.110.101`: exit `1`, `LAN readiness: NOT READY` in the current non-admin/unstarted environment.
- `pnpm verify`: passed after all review fixes.

Tickets 05 and 07 remain `ready-for-human`. No live Gateway/Host/app-server Turn PASS and no physical-phone PASS are claimed.
