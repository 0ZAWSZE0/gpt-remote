# Release Hardening Map

## Notes

- This map and its spec, tickets, and implementation decisions are durable repository documents under `docs/features/release-hardening/`.
- Host Agent test state, logs, traces, screenshots, and other runtime output belong under ignored `.scratch/` paths and are not tracker records.
- Implementation and wayfinding tickets use separate Type/Status schemas documented in `docs/agents/issue-tracker.md`.

## Decisions so far

- 01: The local tracker is durable under `docs/features/<feature>/`; `.scratch/` remains ignored runtime scratch, and `pnpm check:tracker` verifies the boundary plus ticket metadata. See `issues/01-make-local-tracker-durable.md`.
- 02: `pnpm verify` is the authoritative non-mutating full gate across TypeScript, Rust, PowerShell, real Chromium E2E, both-engine LAN command-boundary tests, and tracker checks; `pnpm verify:precommit` is the fast Husky subset. Failures and omission of either release layer return non-zero. See `issues/02-add-unified-verification-gate.md`.
- 03: Owner session lifecycle and Host capability trust boundaries have hermetic regression coverage. Normal authenticated HTTP use slides the session and refreshes the cookie; revoked/expired sessions do not. Browser WebSocket frames revalidate their session and close with `1008` after logout or expiry. `host.hello` is challenge-only; routing and capability/status changes commit after signature verification. See `issues/03-harden-session-and-host-regressions.md`.
- 04: Web E2E drives the built Web Control Plane in Chromium against a test-only fixed HTTP/WebSocket fixture. Normal runs force screenshot comparison with no update path other than `pnpm --dir apps/web test:e2e:update`. See `issues/04-make-web-ui-e2e-hermetic.md`.
- 05: `pnpm live:smoke` is explicitly opt-in and separate from `pnpm verify`. The harness proves loaded-Thread usability and enforces prompt-created Thread, stream-before-completion, target completion-time/toast correlation, and child-created Thread ID redaction. Output redaction covers raw, URL-encoded, JSON-escaped, and HTML-escaped forms. Missing prerequisites return `NOT RUN` with exit `2`. The ticket remains `ready-for-human` because no real live PASS has been executed. See `issues/05-add-explicit-live-codex-smoke.md`.
- 06: LAN readiness uses an explicit RFC1918 address and a read-only process-level preflight. Network/address/listener/health facts and firewall validation/repair planning are separate modules behind a thin orchestrator. Deterministic facts drive command-boundary tests under both PowerShell engines; every failure class emits an actionable `Next:` line. The preflight audits the effective active policy store and fails closed. See `issues/06-add-lan-readiness-preflight.md`.
- 07: Physical-phone acceptance remains human-owned. Chromium phone emulation is not accepted as evidence. See `issues/07-capture-physical-phone-acceptance.md`.
- 08: All release-hardening review findings are implemented, including tracker schema, LAN decomposition, fixture consolidation, Host metadata, WebSocket cookie/session behavior, escaped redaction, the authoritative gate, and honest acceptance reporting. See `issues/08-address-release-hardening-review-fixes.md`.

## Fog

- Ticket 05 is `ready-for-human`: implementation and hermetic checks are complete, but the Owner still needs to run the real live smoke and record a PASS or failure using a configured Gateway, online Host Agent, official app-server, preloaded Thread, and environment-supplied credential set.
- Ticket 06 implementation is resolved, but the current environment's live LAN preflight is `NOT READY`: the shell is non-admin, the Gateway is not running, port 8787 has no listener, and the managed firewall/active policy cannot be inspected.
- Ticket 07 remains `ready-for-human` until the Owner supplies physical-phone evidence.
