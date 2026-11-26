# 01: Operations Session Tracer

**What to build:** The Owner can launch the Flutter Operations App, discover the running Rust Service Supervisor through its current-user session descriptor, complete an authenticated loopback handshake, and see compatible version and connection status. This establishes the end-to-end operations contract and toolchain before service management is added.

**Blocked by:** None (can start immediately)

**Type:** implementation

**Status:** resolved

- [x] New Rust Supervisor, Flutter Operations App, and versioned operations-protocol artifacts are represented in the repository toolchain.
- [x] The Supervisor enforces a single instance, selects a random loopback port, generates a session bearer token, and writes the session descriptor with current-user-only access.
- [x] The Operations App reads the descriptor, requires a valid token, rejects a protocol-major mismatch, and renders connected/disconnected states with retry and remediation.
- [x] The root verification command checks the Supervisor, protocol contract, Flutter formatter/analyzer/tests, and Windows app build through a pinned Flutter `3.50.0` wrapper.
- [x] Unauthorized, LAN, and stale-session access tests fail closed.

## Answer

Implemented the ticket-01 Operations tracer and toolchain on `codex/gpt-remote-operations-01`.

### Contract and toolchain

- `packages/operations-protocol` now contains the OpenAPI 3.1 session contract, the ordered WebSocket envelope schema, frozen service/state/failure/operation enums, and generated Rust/Dart DTOs.
- Generated DTOs reject unknown fields. The Rust `SessionDescriptor` and Dart model redact the bearer token in diagnostic string output.
- `scripts/flutter.ps1` resolves `FLUTTER_ROOT` or `D:\tools\flutter`, requires Flutter `3.50.0` / Dart `3.14.0`, and runs commands from `apps/operations-app`.
- `pnpm verify` and `pnpm verify:precommit` now include the operations protocol, Supervisor, and pinned Flutter checks. The full profile also builds the Windows app.

### Supervisor and failure-closed behavior

- `apps/service-supervisor` enforces one instance with an exclusive file lock, binds a random `127.0.0.1` port, creates a 256-bit bearer token, and publishes `supervisor-session.json` atomically.
- The descriptor DACL is protected and grants only the current Owner SID and `SYSTEM`; cleanup is owned by a drop guard.
- `GET /v1/session` requires the bearer token and protocol-major header, rejects any browser `Origin`, and returns identity/version handshake evidence.
- Tests exercise unauthorized and wrong-token requests, browser-origin rejection, protocol-major mismatch, a second Supervisor instance, real non-loopback connection attempts, protected ACL contents, and stale-token rejection after restart.

### Operations App

- The Flutter app reads only `%LOCALAPPDATA%\GPT Remote Operations\run\supervisor-session.json`, rejects symlinks/malformed or unknown fields, requires a token of at least 32 characters, and refuses unsupported protocol majors before connecting.
- HTTP is fixed to `127.0.0.1`, disables proxy discovery, disables redirects, limits response size, and verifies instance ID, PID, and start time against the descriptor.
- Connected/disconnected states, retry, remediation, accessible status semantics, Simplified Chinese labels, and Material 3 light/dark themes are implemented.
- Committed goldens cover `1440x900` light/dark connected states and a `1024x720` disconnected state. A real Windows release process connected to a live Rust Supervisor, displayed protocol `1.0.0` / Supervisor `0.1.0`, and reconnected successfully through the UI.

### Verification evidence

- `pnpm operations:protocol:check` — PASS; generation freshness and OpenAPI/WebSocket validation.
- `pnpm operations:protocol:test` — PASS; 6 tests.
- `cargo fmt --manifest-path apps/service-supervisor/Cargo.toml -- --check` — PASS.
- `cargo clippy --manifest-path apps/service-supervisor/Cargo.toml --all-targets -- -D warnings` — PASS.
- `cargo test --manifest-path apps/service-supervisor/Cargo.toml` — PASS; 3 Supervisor integration tests.
- `pnpm operations:analyze` — PASS; no issues.
- `pnpm operations:app:test` — PASS; 11 tests, including 3 committed goldens.
- `pnpm operations:build` — PASS; `apps/operations-app/build/windows/x64/runner/Release/gpt_remote_operations.exe`.
- `pnpm test:verify` — PASS; 10 verifier tests, including Flutter SDK bootstrap-preamble parsing, inherited-hook Git context isolation, and mismatched-SDK fail-closed behavior.
- `pnpm verify:precommit` — PASS, including a run with inherited `GIT_DIR` and `GIT_WORK_TREE` matching the Husky hook environment.
- `pnpm verify` — PASS; full profile, including existing TypeScript, Rust, Chromium E2E, LAN, tracker, Supervisor, Flutter, and Windows release-build gates.

No ticket-01 blocker remains. Service management, recovery, notifications, installer, and release acceptance remain assigned to later tickets.
