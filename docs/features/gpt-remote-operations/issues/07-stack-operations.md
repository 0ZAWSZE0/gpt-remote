# 07: Stack Operations

**What to build:** The Owner can start or stop the complete service stack with dependency-aware ordering and explicit handling of stop timeouts.

**Blocked by:** 05 (Host Agent and App-server Control), 06 (Desired State, Recovery, and Unmanaged Detection)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Start all starts Gateway first and does not start Host Agent until Gateway becomes healthy.
- [ ] Stop all stops Host Agent before Gateway and pauses on a stop timeout so the Owner can choose Force stop or continue.
- [ ] Active operations, affected child nodes, and Turn interruption risk are visible in confirmation and progress UI.
- [ ] Stack operations persist their per-service outcomes and cannot overlap with conflicting Service Operations.
- [ ] Tests cover prerequisite failure, partial progress, timeout choice, and successful recovery.
