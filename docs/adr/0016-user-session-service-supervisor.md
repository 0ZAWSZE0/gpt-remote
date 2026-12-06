# Use a user-session supervisor with a Flutter operations client

Status: superseded by [ADR-0024](./0024-bind-service-supervisor-to-operations-app.md) (for lifecycle ownership; user-session execution and Host-Agent-owned app-server remain in effect)

GPT Remote needs a management surface that remains available when the Gateway is down, while the Codex app-server must run with the Owner's Windows user credentials. We will run a standalone Rust Service Supervisor in the Owner's interactive login session, expose an authenticated loopback API to a Flutter Operations App, and keep the Codex app-server owned by the Host Agent behind a Supervisor-only local management interface. We rejected a LocalSystem Windows Service because it loses the Owner's user credential context, embedding management in the Gateway because it fails with the Gateway, and making the Flutter process own service lifecycle because closing the UI would stop or orphan the managed services.
