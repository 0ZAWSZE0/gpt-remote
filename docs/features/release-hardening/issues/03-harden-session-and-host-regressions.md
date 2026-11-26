# 03: Harden session and Host capability regressions

**What to build:** The Gateway has regression coverage for the Owner authentication lifecycle and the Host trust boundary, so future changes cannot silently weaken logout, session expiry, or capability rejection.

**Blocked by:** 01 (Make the local tracker durable)

**Type:** implementation

**Status:** resolved

- [x] Logout revokes only the current session and rejects its later use.
- [x] Logout-all revokes every active session.
- [x] Sliding session refresh extends expiry and refreshes the browser cookie on normal authenticated HTTP use.
- [x] Expired sessions are rejected without creating a new session or emitting a refreshed cookie.
- [x] An open browser WebSocket is revalidated per message and closes with policy code `1008` after logout or expiry.
- [x] Browser leases are released when the owning session connection is closed.
- [x] A Host with missing required capabilities becomes incompatible and cannot execute.
- [x] An incompatible Host cannot overwrite an already enrolled Host public key.
- [x] Host reconnect status, routing, and metadata change only after challenge signature verification.
- [x] The regression tests run in the normal Gateway test suite without a live Codex Host.

## Answer

Owner session lifecycle coverage now exercises current-Device logout, logout-all, sliding expiry, and fail-closed expiry through `Fastify.inject()` with an independent clock. Authenticated `/api/hosts` requests refresh both the server-side sliding expiry and the browser session cookie; revoked or expired sessions receive `401` without a replacement cookie.

Open `/ws/browser` connections retain their session ID but no longer retain access after that session becomes inactive. Every browser frame first revalidates the backing session. Logout closes matching sockets immediately, logout-all closes all browser sockets, a periodic sweep closes idle expired sockets, and a message from an expired session is rejected before RPC, Lease, subscription, or approval handling. Closing the socket also releases any Lease owned by that connection.

Host trust coverage uses the existing fake WebSocket seam to prove that incomplete enrollment is rejected, replayed enrollment cannot replace an enrolled public key, and Host identity metadata alone cannot evict or downgrade an authenticated Host connection. The reconnect tests exposed a real trust-boundary defect: `host.hello` changed routing, status, or capabilities before the new socket proved possession of the enrolled private key. Host ID and public key are forgeable metadata, so the Gateway now treats `host.hello` as challenge-only. It commits compatible routing and metadata only after signature verification. A validly signed incompatible reconnect becomes incompatible and loses execution only after verification, while an unsigned spoof leaves the active Host untouched. Compatible reconnects atomically replace routing, and a superseded socket can no longer mark the replacement offline.

Verification:

- `pnpm --dir apps/gateway test`: 21 tests passed.
- `pnpm --dir apps/gateway typecheck`: passed.
- `pnpm --dir apps/gateway lint`: passed.
