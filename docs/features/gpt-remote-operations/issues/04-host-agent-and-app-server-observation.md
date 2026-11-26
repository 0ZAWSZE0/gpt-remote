# 04: Host Agent and App-server Observation

**What to build:** The Owner can see Host Agent health, its independent Gateway Connectivity, and the nested Codex app-server status in the Service Tree without giving the Supervisor direct ownership of app-server.

**Blocked by:** 02 (Gateway Observation)

**Type:** implementation

**Status:** resolved

- [x] Host Agent exposes a Supervisor-only loopback management health endpoint using a Supervisor-provided token.
- [x] Host Agent reports Gateway Connectivity independently and reports nested Codex app-server process and initialization state.
- [x] The Supervisor monitors Host Agent and presents the Codex app-server as a nested child without PID-based direct control.
- [x] The Flutter Service Tree displays Gateway, Host Agent, and app-server with distinct Lifecycle, Health, connectivity, and Failure Category evidence.
- [x] Browser/Gateway access to the Host Agent management endpoint is rejected and covered by tests.

## Answer

Implemented Host Agent and nested Codex app-server observation end to end.

**Host Agent management and app-server lifecycle**

- `apps/host-agent/src/config.rs`, `management.rs`: the Supervisor-injected management port/token are required as a pair; the server binds only `127.0.0.1` and exposes observation-only `GET /v1/health` and `GET /v1/app-server`. Missing/wrong bearer tokens, browser `Origin`, and incompatible protocol majors fail closed with the shared error envelope.
- `apps/host-agent/src/connectivity.rs`, `gateway.rs`: Gateway Connectivity is a shared state updated from real WebSocket authentication/disconnect events, independent of Host Agent health. RPC requests report the nested app-server as unavailable instead of terminating the Gateway loop. The Host Agent capability list remains unchanged and a unit test rejects management/app-server-operation capabilities.
- `apps/host-agent/src/app_server_manager.rs`, `app_server.rs`: app-server startup is asynchronous and failure/crash is non-fatal to Host Agent. The management surface reports `not-started`, `initializing`, `initialized`, or `failed`, plus Lifecycle, Health, Failure Category, opaque instance ID, negotiated user agent, and server capabilities. App-server events continue to feed Gateway RPC/notification relay.
- Each app-server process is assigned to a Host-Agent-owned Windows Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; a parent-exit monitor reports crashes separately from initialization failures. No PID is exposed to the Supervisor and no direct app-server control was added.

**Protocol and Supervisor observation**

- `packages/operations-protocol`: added `HostAgentHealth`, `AppServerObservation`, `AppServerInitializationState`, `ServiceObservation.initializationState`, `host_agent_invalid_response`, Host Agent management paths, generated Rust/Dart DTOs, generator support, validation, and contract tests.
- `apps/service-supervisor/src/definition.rs`, `runtime.rs`, `health.rs`, `observation.rs`: the Supervisor launches Host Agent as a Managed Instance with a fresh management port/token, probes authenticated Host Agent health and app-server observation over loopback, and maps all three services into one ordered Service Tree. Host Agent health remains healthy while Gateway Connectivity is `disconnected`; nested app-server failure is reported under `host-agent` without changing Host Agent health.
- The app-server observation is nested under Host Agent, has `restartPolicy.automatic=false`, and is never launched, identified, or controlled by the Supervisor. Service events and observation snapshots retain one monotonic sequence.

**Flutter Service Tree**

- `apps/operations-app/lib/features/services/operations_overview.dart`: Host Agent now displays Gateway Connectivity and Codex app-server displays initialization state as separate state tiles and accessibility evidence. Lifecycle, Health, Desired State, Failure Category, and managed/unmanaged instance evidence remain distinct.
- Widget tests cover two roots, nested app-server, healthy Host Agent with disconnected Gateway, and failed app-server initialization/failure evidence.
- Goldens now render Gateway, Host Agent, and nested Codex app-server together, plus the disconnected-Gateway/failed-app-server state at `1024x720`.

**Evidence**

- `cargo test --manifest-path apps/host-agent/Cargo.toml`: 7/7 passed. Real Host Agent process/HTTP tests cover authenticated health and app-server initialization, codex-missing and crash non-fatality, wrong-token/Origin/protocol rejection, and Job Object cleanup of an app-server descendant tree; unit tests cover identity and capability boundaries.
- `cargo test --manifest-path apps/service-supervisor/Cargo.toml`: 11/11 integration tests passed, including a real Supervisor -> Host Agent fixture -> app-server observation path, independent disconnected Gateway Connectivity, nested app-server failure while Host Agent remains healthy, and Gateway 404 responses for `/v1/health` and `/v1/app-server`.
- Gateway tests include a real Fastify route-boundary test confirming `/v1/health` and `/v1/app-server` are absent.
- `pnpm operations:protocol:test`: 9/9 passed.
- `powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/flutter.ps1 -Tool flutter test --no-pub`: all Flutter tests passed, including the new Service Tree and golden coverage.
- `pnpm verify`: full profile passed, including protocol, Gateway, web, Host Agent, Supervisor fmt/Clippy/tests, Flutter analyze/tests/Windows release build, PowerShell, Chromium E2E, LAN tests under PowerShell 5.1 and 7, tracker, verifier, and worktree consistency.

**Residual risk**

- Automated Host Agent/app-server evidence uses a real Host Agent process and a deterministic stdio app-server fixture, not the Owner's authenticated Codex CLI. A live Codex smoke remains future Windows acceptance.
- Host Agent lifecycle controls and nested app-server restart are intentionally not implemented; those remain ticket 05, while recovery/start ordering remains ticket 06.
