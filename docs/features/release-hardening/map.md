# Release Hardening Map

## Notes

- This map and its spec, tickets, and implementation decisions are durable repository documents under `docs/features/release-hardening/`.
- Host Agent test state, logs, traces, screenshots, and other runtime output belong under ignored `.scratch/` paths and are not tracker records.

## Decisions so far

- 01: The local tracker is durable under `docs/features/<feature>/`; `.scratch/` remains ignored runtime scratch, and `pnpm check:tracker` verifies the boundary. See `issues/01-make-local-tracker-durable.md`.
- 02: `pnpm verify` is the authoritative non-mutating full gate across TypeScript, Rust, PowerShell, and tracker checks; `pnpm verify:precommit` is the fast Husky subset. Failures are reported by layer and return non-zero. See `issues/02-add-unified-verification-gate.md`.
- 03: Owner session lifecycle and Host capability trust boundaries have hermetic regression coverage. `host.hello` is challenge-only; routing and capability/status changes commit after signature verification, so spoofed downgrades cannot evict an active Host. See `issues/03-harden-session-and-host-regressions.md`.
- 04: Web E2E drives the built Web Control Plane in Chromium against a test-only fixed HTTP/WebSocket fixture. Normal runs force screenshot comparison with no update path other than `pnpm --dir apps/web test:e2e:update`. See `issues/04-make-web-ui-e2e-hermetic.md`.
- 05: `pnpm live:smoke` is explicitly opt-in and separate from `pnpm verify`. It proves the preloaded Thread is usable, then creates and streams a new prompt-created Thread in Chromium, requires a delta before completion, and verifies the completion toast. Missing prerequisites return `NOT RUN` with exit `2`; secrets remain environment-only and are redacted from output. See `issues/05-add-explicit-live-codex-smoke.md`.

## Fog

- Ticket 06 remains agent-implementable release-hardening work.
- Ticket 07 remains `ready-for-human` until the Owner supplies physical-phone evidence, including the live smoke PASS from a configured real Host environment.
