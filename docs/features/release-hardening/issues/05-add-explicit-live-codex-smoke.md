# 05: Add an explicit live Codex smoke test

**What to build:** The Owner can run a clearly separated live smoke test against an enrolled online Codex Host, proving that a prompt creates a Thread, reaches the official app-server, streams a response, and reaches the completion notification path.

**Blocked by:** 04 (Make Web Control Plane UI E2E hermetic)

**Status:** resolved

- [x] The live command requires an Owner password, a loaded Thread, and an online Host.
- [x] Missing live prerequisites are reported as NOT RUN, never as PASS.
- [x] The test sends a unique prompt through the Web Control Plane.
- [x] The test observes the real streamed response and completion toast.
- [x] Credentials are supplied only through environment variables and are not written to tracker files or logs.

## Answer

The live command is `pnpm live:smoke`. It is separate from `pnpm --dir apps/web test:e2e` and is not part of `pnpm verify`. It uses a dedicated `playwright.live.config.ts` with no web server, screenshots, video, traces, or HTML report.

Required inputs:

- `GPT_REMOTE_LIVE_SMOKE=1` for explicit opt-in.
- `GPT_REMOTE_LIVE_GATEWAY_URL` for the real Gateway.
- `GPT_REMOTE_LIVE_OWNER_PASSWORD`, read only from the environment.
- `GPT_REMOTE_LIVE_THREAD_ID` for an existing Thread on the selected Host.
- `GPT_REMOTE_LIVE_HOST_ID` when more than one Host is online.

The command resolves the ticket/spec wording with one sequenced run:

1. Authenticate to the real Gateway and require an online enrolled Codex Host.
2. Read the configured loaded Thread with `thread/read`, then discover a real project and model. Any missing or unusable input is `NOT RUN` with exit status `2`.
3. Open the loaded Thread in the real Chromium Web Control Plane and prove its composer is driveable before starting the new-Thread flow.
4. Submit a uniquely marked prompt from the new-Thread page and require the navigation to a different Thread ID.
5. Observe `thread/started`/`turn/started`, require an `item/agentMessage/delta` before `turn/completed`, and wait for both the completion toast and the final marker in the assistant message.

`LIVE SMOKE: PASS` is printed only after the real Chromium probe succeeds. Product failures exit `1`; missing Gateway, authentication, online Host, loaded Thread, project, model, or Chromium prerequisites exit `2` as `LIVE SMOKE: NOT RUN`. The wrapper captures child output and redacts the password, session cookie, Thread/Host/project/model identifiers, and unique prompt marker before printing any failure details. Runtime output is confined to a temporary directory and removed after the probe.

Verification performed for this ticket:

- `pnpm test:live-smoke:harness`: 8 prerequisite-classification and child-output redaction tests passed at the process boundary.
- `pnpm --dir apps/web typecheck:e2e`: passed.
- `pnpm live:smoke` in the current environment: exit `2`, `LIVE SMOKE: NOT RUN`, with missing opt-in, Gateway URL, Owner password, and loaded Thread reasons.

No live PASS is claimed because this environment has no configured real Gateway/Host/Thread credential set. A future run with all prerequisites available is still required to exercise the actual official app-server Turn.
