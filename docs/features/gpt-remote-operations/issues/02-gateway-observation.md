# 02: Gateway Observation

**What to build:** The Owner can open the Operations App and see a live, read-only Gateway service card backed by a real Supervisor-managed Gateway process and independent health checks.

**Blocked by:** 01 (Operations Session Tracer)

**Type:** implementation

**Status:** ready-for-agent

- [ ] The Gateway is represented by a fixed Service Definition and launched as a Managed Instance under Supervisor ownership.
- [ ] Lifecycle State, Health State, Desired State, and Gateway health evidence update through the Supervisor API and WebSocket stream.
- [ ] The Flutter overview renders the Gateway node with accessible text, icons, and colors, and clearly distinguishes unhealthy from stopped or unknown.
- [ ] Continuous health failures, stale evidence, and process exit produce ordered Service Events without misreporting Gateway health.
- [ ] Process-fixture and Flutter tests cover the full observation path.
