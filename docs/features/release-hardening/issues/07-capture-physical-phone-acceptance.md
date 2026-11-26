# 07: Capture physical phone acceptance

**What to build:** The Owner validates the Web Control Plane on a physical iPhone or Android device over the same private LAN, covering sign-in, Thread viewing, a real Turn, the mobile layout, and the Activity surface. The resulting evidence shows that browser emulation is not being treated as physical-device acceptance.

**Blocked by:** 05 (Add an explicit live Codex smoke test), 06 (Add LAN readiness preflight)

**Type:** implementation

**Status:** ready-for-human

No physical-device evidence has been supplied. This ticket remains open and cannot be resolved by an implementer agent or by Chromium emulation.

- [ ] A physical phone reaches the Gateway through the private-LAN address.
- [ ] The Owner signs in and sees the phone single-column layout.
- [ ] The Owner opens a Thread and sends one real Turn.
- [ ] The Owner verifies streamed response behavior and the completion notification.
- [ ] The Owner opens and closes navigation, settings, and Activity surfaces.
- [ ] Evidence identifies the phone platform and records the tested viewport conditions.
- [ ] Any unavailable phone platform is explicitly reported as unverified rather than claimed as passed.
