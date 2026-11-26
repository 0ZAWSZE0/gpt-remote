# 02: Gateway Observation

**What to build:** The Owner can open the Operations App and see a live, read-only Gateway service card backed by a real Supervisor-managed Gateway process and independent health checks.

**Blocked by:** 01 (Operations Session Tracer)

**Type:** implementation

**Status:** resolved

- [x] The Gateway is represented by a fixed Service Definition and launched as a Managed Instance under Supervisor ownership.
- [x] Lifecycle State, Health State, Desired State, and Gateway health evidence update through the Supervisor API and WebSocket stream.
- [x] The Flutter overview renders the Gateway node with accessible text, icons, and colors, and clearly distinguishes unhealthy from stopped or unknown.
- [x] Continuous health failures, stale evidence, and process exit produce ordered Service Events without misreporting Gateway health.
- [x] Process-fixture and Flutter tests cover the full observation path.

## Answer

Implemented the Gateway observation path end to end.

**Managed Instance foundation**

- `apps/service-supervisor/src/definition.rs`: closed `gateway` Service Definition with fixed `node <dist/index.js>` launch shape, packaged-source-compatible environment (`GPT_REMOTE_HOST`, `GPT_REMOTE_PORT`, `GPT_REMOTE_DATA_DIR`, `GPT_REMOTE_WEB_DIST`, `NODE_ENV=production`), restart policy, and expected health identity (`gpt-remote-gateway`).
- `apps/service-supervisor/src/process.rs`: Windows `CreateProcessW(CREATE_SUSPENDED)` -> per-instance Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` -> `AssignProcessToJobObject` -> `IsProcessInJob` -> `ResumeThread`. The Supervisor retains the process, Job, and control-pipe handles; records instance ID, PID, process creation time, session ID, and image path; injects `GPT_REMOTE_INSTANCE_ID` and `GPT_REMOTE_SUPERVISED=1`. The control pipe is held but intentionally has no operations yet; typed controls remain ticket 03.
- `apps/service-supervisor/src/observation.rs` and `runtime.rs`: serialized Desired State, Lifecycle State, Health State, evidence, and monotonically sequenced Service Events and observation envelopes. The independent health task uses an accelerated startup cadence (`min(steady interval, 2s)`), 5-second steady cadence by default, three consecutive successes/failures, and stale detection at `max(15s, 2 * steady interval + 2s)` so the configurable 60-second interval does not make every probe instantly stale.
- `apps/gateway/src/app.ts`: `/api/health` now returns the Supervisor-provided `instanceId`; the probe requires HTTP success, `ok=true`, the expected Gateway identity, and the exact Managed Instance ID. Health requests use no proxy and do not follow redirects.

**Protocol and Supervisor API**

- `packages/operations-protocol/openapi.json`, `websocket.schema.json`, generated Rust/Dart DTOs, generator, validator, and contract tests now cover `GET /v1/services`, `GET /v1/services/{id}`, `WS /v1/events`, `ServiceTreeSnapshot`, `ServiceObservation`, `HealthEvidence`, and ordered `ServiceEvent` data.
- The authenticated `/v1/events` stream sends a Service Tree snapshot first, then cursor replay and live envelopes in increasing sequence order. Auth, browser Origin rejection, protocol-major refusal, and unknown-service errors remain failure-closed.

**Flutter overview**

- `apps/operations-app/lib/session/supervisor_observation_client.dart` connects to the real authenticated loopback WebSocket and validates protocol versions.
- `apps/operations-app/lib/features/services/service_tree_controller.dart` consumes snapshots/observations, deduplicates sequences, retries with the last cursor, and keeps the last snapshot visible when the stream fails.
- `apps/operations-app/lib/features/services/operations_overview.dart` renders a two-root-ready Service Tree with Gateway, Host Agent, and nested Codex app-server support. Gateway detail presents lifecycle, health, desired state, managed/unmanaged instance, health evidence, and Failure Category independently.
- Accessible non-color status indicators distinguish `已停止` (gray stop icon), `不健康` (red error icon), `状态未知` (amber help icon), and healthy (green check). The official full Noto Sans SC variable font prevents Chinese tofu; source and OFL license are recorded in `apps/operations-app/assets/fonts/README.md`.
- Flutter tests cover descriptor -> handshake -> authenticated WebSocket typed snapshot delivery, status accessibility, two-root/nested tree rendering, and 1024x720 plus 1440x900 light/dark goldens.

**Evidence**

- `cargo test --manifest-path apps/service-supervisor/Cargo.toml`: 9/9 Supervisor tests passed, including real process fixture observation, ordered health observations, exactly three failures before unhealthy, stale -> unknown while the process remains running, unexpected exit -> failed process event, failure-closed routes, and Supervisor exit killing a Gateway descendant tree through the Job Object.
- `pnpm operations:protocol:test`: 8/8 contract tests passed.
- `powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/flutter.ps1 -Tool flutter test --no-pub`: 15/15 Flutter tests passed.
- `pnpm verify`: full profile passed, including protocol, Gateway, web, Host Agent, Supervisor fmt/Clippy/tests, Flutter analyze/tests/Windows release build, PowerShell, Chromium E2E, LAN tests under PowerShell 5.1 and 7, tracker, verifier, and worktree consistency.
- Live smoke: a real Supervisor + Gateway fixture reached `running`/`healthy`/`managed`, and the running Flutter window exposed the expected Gateway semantics through accessibility. Native desktop screenshot capture returned a blank Impeller surface, so committed goldens are the visual evidence; the live capture is not claimed as screenshot acceptance.
