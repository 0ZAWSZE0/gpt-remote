# 04: Make Web Control Plane UI E2E hermetic

**What to build:** The Web Control Plane can run its visual and interaction E2E suite deterministically from a fixture-backed Host, without an Owner password, live Gateway state, or a real Codex Host. Golden screenshots cover the required desktop and phone layouts.

**Blocked by:** 01 (Make the local tracker durable), 02 (Add the unified verification gate)

**Status:** ready-for-agent

- [ ] The UI E2E command starts from a fixed Owner and Thread fixture.
- [ ] Desktop dark and light screenshots are compared at 1440x900.
- [ ] The phone single-column screenshot is compared at 390x844.
- [ ] The phone drawer, settings sheet, and Activity sheet are exercised.
- [ ] No console error, warning, failed resource, or password-form warning is allowed.
- [ ] The command fails when the fixture or Golden baseline is unavailable; it does not silently skip.
- [ ] Golden baselines are updated only through an explicit update command.
