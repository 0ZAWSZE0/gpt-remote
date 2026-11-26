# 11: Windows Failure Notifications

**What to build:** The Owner receives a Windows toast when a Managed Service fails even when the Operations App is closed, with duplicate alerts suppressed.

**Blocked by:** 09 (Service Events and Audit History)

**Type:** implementation

**Status:** ready-for-agent

- [ ] The Supervisor emits a toast on first `failed` or third consecutive health failure for a Managed Service.
- [ ] The same service and Failure Category use a 15-minute cooldown; recovery clears the cooldown.
- [ ] Toast delivery works without the Flutter window and has a stable application identity from installation.
- [ ] Notification-delivery failure is recorded without crashing or blocking service recovery.
- [ ] Tests cover transition filtering, cooldown, recovery, and notification failure; a real Windows toast smoke is included.
