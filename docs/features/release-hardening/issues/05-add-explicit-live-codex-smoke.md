# 05: Add an explicit live Codex smoke test

**What to build:** The Owner can run a clearly separated live smoke test against an enrolled online Codex Host, proving that a prompt creates a Thread, reaches the official app-server, streams a response, and reaches the completion notification path.

**Blocked by:** 04 (Make Web Control Plane UI E2E hermetic)

**Status:** ready-for-agent

- [ ] The live command requires an Owner password, a loaded Thread, and an online Host.
- [ ] Missing live prerequisites are reported as NOT RUN, never as PASS.
- [ ] The test sends a unique prompt through the Web Control Plane.
- [ ] The test observes the real streamed response and completion toast.
- [ ] Credentials are supplied only through environment variables and are not written to tracker files or logs.
