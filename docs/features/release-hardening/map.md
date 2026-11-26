# Release Hardening Map

## Notes

- This map and its spec, tickets, and implementation decisions are durable repository documents under `docs/features/release-hardening/`.
- Host Agent test state, logs, traces, screenshots, and other runtime output belong under ignored `.scratch/` paths and are not tracker records.

## Decisions so far

- 01: The local tracker is durable under `docs/features/<feature>/`; `.scratch/` remains ignored runtime scratch, and `pnpm check:tracker` verifies the boundary. See `issues/01-make-local-tracker-durable.md`.
- 02: `pnpm verify` is the authoritative non-mutating full gate across TypeScript, Rust, PowerShell, and tracker checks; `pnpm verify:precommit` is the fast Husky subset. Failures are reported by layer and return non-zero. See `issues/02-add-unified-verification-gate.md`.
- 03: Owner session lifecycle and Host capability trust boundaries have hermetic regression coverage. `host.hello` is challenge-only; routing and capability/status changes commit after signature verification, so spoofed downgrades cannot evict an active Host. See `issues/03-harden-session-and-host-regressions.md`.
- 04: Web E2E drives the built Web Control Plane in Chromium against a test-only fixed HTTP/WebSocket fixture. Normal runs force screenshot comparison with no update path other than `pnpm --dir apps/web test:e2e:update`. See `issues/04-make-web-ui-e2e-hermetic.md`.
- 05: `pnpm live:smoke` is explicitly opt-in and separate from `pnpm verify`. The harness proves loaded-Thread usability and enforces prompt-created Thread, stream-before-completion, target completion-time/toast correlation, and child-created Thread ID redaction. Missing prerequisites return `NOT RUN` with exit `2`. The ticket remains `ready-for-human` because no real live PASS has been executed; secrets remain environment-only and are redacted from output. See `issues/05-add-explicit-live-codex-smoke.md`.
- 06: LAN readiness uses an explicit RFC1918 address and a read-only process-level preflight. Deterministic facts drive command-boundary tests; the exact managed rule requires blocked edge traversal, disabled block-rule overrides/source mapping, and a Private-only profile mask. The preflight audits the effective active policy store for Public/Any or unsafe edge/override TCP conflicts, including GPO rules, and fails closed. The firewall setup script shares the same repair decision and only mutates when explicitly invoked. See `issues/06-add-lan-readiness-preflight.md`.

## Fog

- Ticket 05 is `ready-for-human`: implementation and hermetic checks are complete, but the Owner still needs to run the real live smoke and record a PASS or failure using a configured Gateway, online Host Agent, official app-server, preloaded Thread, and environment-supplied credential set.
- Ticket 06 is implemented, but a live READY result still depends on the actual elevated host, Gateway listener, private adapter, and firewall state.
- Ticket 07 remains `ready-for-human` until the Owner supplies physical-phone evidence.
