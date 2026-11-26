# 03: Gateway Control

**What to build:** The Owner can safely inspect, start, stop, restart, and force-stop the Gateway from the Operations App and observe the complete operation result.

**Blocked by:** 02 (Gateway Observation)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Operations use operation IDs, per-service serialization, stable conflicts, and duplicate-submission protection.
- [ ] Start and restart succeed only after Gateway health is reached within 60 seconds; timeout does not kill the process automatically.
- [ ] Stop waits 15 seconds, reports `stop-timed-out` without implicit killing, and Force stop requires strong confirmation and an Audit Entry.
- [ ] Confirmation dialogs identify the Gateway and the dependency impact on Host Agent Connectivity.
- [ ] Flutter, API, process-fixture, and authorization tests cover success, conflict, timeout, failure, and idempotent retry paths.
