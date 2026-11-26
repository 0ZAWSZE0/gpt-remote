# 03: Harden session and Host capability regressions

**What to build:** The Gateway has regression coverage for the Owner authentication lifecycle and the Host trust boundary, so future changes cannot silently weaken logout, session expiry, or capability rejection.

**Blocked by:** 01 (Make the local tracker durable)

**Status:** ready-for-agent

- [ ] Logout revokes only the current session and rejects its later use.
- [ ] Logout-all revokes every active session.
- [ ] Sliding session refresh extends expiry for the active session.
- [ ] Expired sessions are rejected without creating a new session.
- [ ] A Host with missing required capabilities becomes incompatible and cannot execute.
- [ ] An incompatible Host cannot overwrite an already enrolled Host public key.
- [ ] The regression tests run in the normal Gateway test suite without a live Codex Host.
