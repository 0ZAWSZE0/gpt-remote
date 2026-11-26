# 03: Harden session and Host capability regressions

**What to build:** The Gateway has regression coverage for the Owner authentication lifecycle and the Host trust boundary, so future changes cannot silently weaken logout, session expiry, or capability rejection.

**Blocked by:** 01 (Make the local tracker durable)

**Status:** resolved

- [x] Logout revokes only the current session and rejects its later use.
- [x] Logout-all revokes every active session.
- [x] Sliding session refresh extends expiry for the active session.
- [x] Expired sessions are rejected without creating a new session.
- [x] A Host with missing required capabilities becomes incompatible and cannot execute.
- [x] An incompatible Host cannot overwrite an already enrolled Host public key.
- [x] The regression tests run in the normal Gateway test suite without a live Codex Host.

## Answer

Owner session lifecycle coverage now exercises current-Device logout, logout-all, sliding expiry,
and fail-closed expiry through `Fastify.inject()` with an independent clock. Host trust coverage
uses the existing fake WebSocket seam to prove that incomplete enrollment is rejected, replayed
enrollment cannot replace an enrolled public key, and incompatible reconnects cannot retain or
route through an older authenticated connection.

The reconnect tests exposed a real trust-boundary defect: an incompatible `host.hello` changed the
stored Host status but left the previous authenticated socket in the routing map. The Gateway now
invalidates that connection, rejects its pending work, closes it, and preserves the incompatible
status so the Host cannot execute until it reconnects with every required capability.

Verification:

- `pnpm --dir apps/gateway test`: 17 tests passed.
- `pnpm --dir apps/gateway typecheck`: passed.
- `pnpm --dir apps/gateway lint`: passed.
