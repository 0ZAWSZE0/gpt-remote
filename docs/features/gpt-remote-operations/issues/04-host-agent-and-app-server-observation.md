# 04: Host Agent and App-server Observation

**What to build:** The Owner can see Host Agent health, its independent Gateway Connectivity, and the nested Codex app-server status in the Service Tree without giving the Supervisor direct ownership of app-server.

**Blocked by:** 02 (Gateway Observation)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Host Agent exposes a Supervisor-only loopback management health endpoint using a Supervisor-provided token.
- [ ] Host Agent reports Gateway Connectivity independently and reports nested Codex app-server process and initialization state.
- [ ] The Supervisor monitors Host Agent and presents the Codex app-server as a nested child without PID-based direct control.
- [ ] The Flutter Service Tree displays Gateway, Host Agent, and app-server with distinct Lifecycle, Health, connectivity, and Failure Category evidence.
- [ ] Browser/Gateway access to the Host Agent management endpoint is rejected and covered by tests.
