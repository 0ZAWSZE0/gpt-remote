# 09: Service Events and Audit History

**What to build:** The Owner can inspect durable, ordered Service Events and Audit Entries for every Managed Service, including events missed during a temporary Operations App disconnect.

**Blocked by:** 05 (Host Agent and App-server Control), 06 (Desired State, Recovery, and Unmanaged Detection)

**Type:** implementation

**Status:** resolved

- [x] Service Events and Audit Entries persist with stable sequence IDs, timestamps, severity, service, failure category, and operation context.
- [x] WebSocket reconnection replays missed events, and duplicate event IDs are ignored by Flutter.
- [x] The service detail UI provides filterable, paginated Events and audit evidence without exposing secrets.
- [x] Event and audit retention enforce seven days/10,000 events and 90 days/20,000 audit rows.
- [x] Tests cover ordering, pagination, replay, retention, restart persistence, and redaction before storage.

## Answer

### Durable journal

- Added Supervisor migration version 4 without renumbering earlier slots.
- `stream_sequence` is the single persisted cursor authority shared by live observations, operations, Service Events, Audit Entries, and future journal domains.
- `stream_item` stores durable Service Events and Audit Entries with sequence, timestamp, service, severity, failure category, operation/client-operation context, redacted payload, payload size, redaction version, and retention class.
- Duplicate sequence allocation is prevented across Supervisor restarts. Retention never rewinds or reuses a sequence.
- Service Event payloads use `eventId` and Audit Entry payloads use `sequence`; both equal the enclosing WebSocket envelope sequence.
- Redaction version 1 runs before both SQLite insertion and WebSocket publication. Secret-like structured keys and bearer/token/password-style text are replaced with `<redacted>`.

Key files:

- `apps/service-supervisor/src/persistence.rs`
- `apps/service-supervisor/src/observation.rs`
- `apps/service-supervisor/src/redaction.rs`
- `packages/operations-protocol/openapi.json`
- `packages/operations-protocol/websocket.schema.json`

### Replay and pagination

- WebSocket snapshot control frames use envelope sequence 0 and are cursor-neutral in Flutter.
- Snapshots carry `asOfSequence`, `replayFloorSequence`, and `replayGap`.
- Reconnect replays retained durable Events/Audit Entries with `after < sequence <= asOfSequence` in ascending order.
- A lagged live broadcast closes the socket so the client reconnects from its last accepted cursor rather than silently skipping rows.
- Flutter ignores duplicate or older non-snapshot envelopes and exposes an explicit retention-gap banner.
- Added:

```text
GET /v1/services/{id}/events
GET /v1/services/{id}/audit
```

- Both endpoints require the authenticated protocol contract, use `after`, `limit=1..200`, and return `items`, `nextCursor`, `asOfSequence`, `replayFloorSequence`, and `replayGap`.
- Service Event filters: severity, failure category, kind, operation ID.
- Audit filters: severity, outcome, action, operation ID.

### UI

- Added a per-service “事件与审计证据” detail panel with Event/Audit tabs, server-side filters, pagination, refresh, loading/error states, and retention-gap notice.
- Added a cursor-neutral replay-gap banner to the overview.
- Added widget tests for pagination, filters, audit evidence, snapshot cursor neutrality, and duplicate-sequence suppression.
- Updated existing light/dark/narrow goldens and added:

`apps/operations-app/test/golden/goldens/service-history-events-light-1024x720.png`

### Retention

- Service Events: 7 days or 10,000 rows, whichever is reached first.
- Audit Entries: 90 days or 20,000 rows, whichever is reached first.
- Expiry uses `occurred_at_ms < cutoff`; exact-boundary rows remain.
- Count pruning removes the oldest rows first.
- Pruning and replay-floor update occur in the same SQLite transaction.

### Verification

Full repository gate:

```powershell
pnpm verify
```

Result: **PASS**, full profile, including:

- Operations protocol 13/13.
- Gateway 26/26 and Web 8/8.
- Host Agent Rust 13/13.
- Service Supervisor Rust 41/41 across unit/integration tests.
- Flutter analyze and 40/40 tests, including goldens and Windows release build.
- Chromium E2E 7/7.
- LAN tests 23/23 under PowerShell 5.1 and 7.
- Tracker 8/8, verifier 10/10, PowerShell syntax, and worktree consistency.

Ticket-specific evidence:

- `durable_journal.rs`: shared ordering, restart continuation, pagination/filtering, redaction-before-reopen, retention boundary, non-reused IDs, and production limit constants.
- `durable_history.rs`: real Supervisor + Gateway fixture, disconnect replay, authenticated history APIs, sequence/payload equality, and replay after Supervisor restart.
- `replay_cursor_test.dart`: snapshot frames do not advance the cursor and duplicate sequence IDs are ignored.
- `service_history_panel_test.dart`: Event pagination, server-side filtering, Audit visibility, and gap notice.
- `service_history_golden_test.dart`: expanded visual baseline for the history panel.

### Residual notes

- Operation status records and the active-operation registry remain in memory for the current Supervisor session; this ticket makes their Service Event/Audit evidence durable.
- Log Excerpt persistence is intentionally deferred to ticket 10, which can extend the same stream sequence and journal.
- Retention count boundaries are exercised with injected small limits plus an assertion of the production 10,000/20,000 constants, avoiding a multi-second 30,000-row fixture while still testing the exact pruning algorithm.

## Comments

- 2026-11-28 review fix: renamed the internal `ServiceHistoryPanel`, `_HistoryTab`, files, and golden identifiers to `ServiceEventAuditPanel` and `_EventAuditTab` so code and test vocabulary match the GLOSSARY terms Service Event and Audit Entry. UI behavior and user-facing event/audit labels were preserved.
