# 04: Make Web Control Plane UI E2E hermetic

**What to build:** The Web Control Plane can run its visual and interaction E2E suite deterministically from a fixture-backed Host, without an Owner password, live Gateway state, or a real Codex Host. Golden screenshots cover the required desktop and phone layouts.

**Blocked by:** 01 (Make the local tracker durable), 02 (Add the unified verification gate)

**Type:** implementation

**Status:** resolved

- [x] The UI E2E command starts from a fixed Owner and Thread fixture.
- [x] Desktop dark and light screenshots are compared at 1440x900.
- [x] The phone single-column screenshot is compared at 390x844.
- [x] The phone drawer, settings sheet, and Activity sheet are exercised.
- [x] No console error, warning, failed resource, or password-form warning is allowed.
- [x] The command fails when the fixture or Golden baseline is unavailable; it does not silently skip.
- [x] Golden baselines are updated only through an explicit update command.

## Answer

`pnpm --dir apps/web test:e2e` now typechecks the browser tests, builds the real Web Control Plane, starts it with Vite preview on `127.0.0.1:4173`, and drives the built application in Chromium. It reads no Owner password, live Gateway URL, Host, or Thread environment variables.

The test-only fixture owns fixed Owner authentication, one online Codex Host, two Threads, projects, models, Thread items, streamed deltas, an approval request, and a completed Turn. HTTP requests are intercepted before reaching the preview proxy, and `/ws/browser` is served through Playwright's WebSocket route. The fixture records unexpected requests or methods and fails the test instead of falling through to live infrastructure. It does not add a production transport, capability, or control-plane path; Thread content remains ephemeral test data under the ADR-0005/0007/0015 boundaries.

Every test runs with fixed time, locale, timezone, reduced motion, and one worker. An automatic diagnostics fixture rejects console errors and warnings, page errors, HTTP 4xx/5xx responses, and failed requests. Dedicated login and first-run setup coverage verifies password-manager form semantics in addition to the console check.

Normal execution forces `--update-snapshots=none`, and each Golden test checks that its committed baseline exists before taking a screenshot. The only update path is:

```powershell
pnpm --dir apps/web test:e2e:update
```

Committed Goldens:

- `apps/web/e2e/__screenshots__/thread-desktop-dark-1440x900.png`
- `apps/web/e2e/__screenshots__/thread-desktop-light-1440x900.png`
- `apps/web/e2e/__screenshots__/thread-phone-dark-390x844.png`

Verification:

- `pnpm --dir apps/web test:e2e`: 7 tests passed in real Chromium.
- `pnpm --dir apps/web test`: Web unit tests passed.
- `pnpm --dir apps/web typecheck`: application and E2E typecheck passed.
- `pnpm --dir apps/web build`: Web build passed.
