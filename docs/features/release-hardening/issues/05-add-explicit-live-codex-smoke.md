# 05: Add an explicit live Codex smoke test

**What to build:** The Owner can run a clearly separated live smoke test against an enrolled online Codex Host, proving that a prompt creates a Thread, reaches the official app-server, streams a response, and reaches the completion notification path.

**Blocked by:** 04 (Make Web Control Plane UI E2E hermetic)

**Type:** implementation

**Status:** ready-for-human

- [x] The live command requires an Owner password, a loaded Thread, and an online Host.
- [x] Missing live prerequisites are reported as NOT RUN, never as PASS.
- [x] Command-boundary tests cover missing model and unavailable Chromium as NOT RUN with exit status `2`.
- [x] The live harness submits a uniquely marked prompt through the Web Control Plane and requires a different prompt-created Thread.
- [x] Before submission, the harness waits for any stale completion toast to disappear; afterward it correlates the target toast timestamp with the prompt-created Turn and its `turn/completed` notification.
- [x] The prompt-created Thread ID is written to a temporary result channel, read by the parent before failure output, and redacted from URL, path, HTML, JSON, and other escaped forms.
- [ ] The Owner has run the command against the real Gateway, online Host Agent, and official app-server and observed the real streamed response before target completion plus the target completion toast.

## Answer

The implementation is complete, but this ticket is `ready-for-human` because the final checkbox requires real live execution evidence that is not available in the current environment. No live PASS is claimed.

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
4. Submit a uniquely marked prompt from the new-Thread page and require navigation to a different Thread ID.
5. Observe `thread/started`/`turn/started`, require an `item/agentMessage/delta` before the prompt-created Turn's `turn/completed`, and correlate the completion-toast observation with that target Turn after its completion time.

The completion-toast check no longer races or accepts stale state:

- Any existing `Codex finished a turn.` toast must disappear before submission.
- A page-local observer records matching completion-toast insertion times only after that stale check.
- The target `turn/completed` frame must belong to the prompt-created Thread/Turn and occur after submission; no unrelated `turn/completed` may precede the target completion or its matching toast.
- A matching toast observation must occur at or after that target completion, allowing only a bounded cross-context render tolerance. Earlier matching observations after submission fail the run.

The child writes the prompt-created Thread ID to `GPT_REMOTE_LIVE_RESULT_PATH` inside the temporary output directory. The parent reads it after the child exits and adds it to the redaction set before printing any failure output. Redaction covers raw values, URL encoding (including lowercase hex), JSON escaping/unicode escaping, named HTML entities, numeric HTML entities, paths, and the session-cookie pair. The result file is removed with the temporary directory.

`LIVE SMOKE: PASS` is printed only after the real Chromium probe succeeds. Product failures exit `1`; missing Gateway, authentication, online Host, loaded Thread, project, model, or Chromium prerequisites exit `2` as `LIVE SMOKE: NOT RUN`. The wrapper captures child output and redacts the password, session cookie, Thread/Host/project/model identifiers, prompt marker, and child-created Thread ID before printing failure details.

Verification performed for the implementation:

- `pnpm test:live-smoke:harness`: 12 command-boundary tests passed, including missing model, unavailable Chromium, isolated parameterized HTTP/WebSocket fixtures, and raw/URL/JSON/HTML escaped-secret redaction.
- `pnpm --dir apps/web typecheck:e2e`: passed.
- `pnpm live:smoke` with opt-in but no live environment variables: exit `2`, `LIVE SMOKE: NOT RUN`, with missing Gateway URL, Owner password, and loaded Thread reasons.

A future Owner run with all prerequisites available must check the remaining live-execution box and record the real PASS evidence before this ticket can be resolved.
