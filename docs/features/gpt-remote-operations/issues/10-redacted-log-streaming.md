# 10: Redacted Log Streaming

**What to build:** The Owner can view live and recent redacted output for Gateway, Host Agent, and nested Codex app-server without unbounded log storage or credential leakage.

**Blocked by:** 05 (Host Agent and App-server Control), 09 (Service Events and Audit History)

**Type:** implementation

**Status:** resolved

- [x] Gateway and Host Agent stdout/stderr are captured by the Supervisor; Host Agent relays bounded app-server stderr.
- [x] Tokens, Authorization headers, passwords, session cookies, and enrollment codes are redacted before persistence and transport.
- [x] Each service retains at most 2 MiB and seven days of Log Excerpts by default with safe configurable reduction.
- [x] Flutter streams logs, indicates gaps/truncation, and supports copy and manual export without a second full-log mirror.
- [x] Tests cover multiline output, invalid UTF-8, log floods, redaction, retention, reconnect, and export.

## Answer

Implemented on `codex/gpt-remote-operations-10` and merged no-ff into
`codex/gpt-remote-operations` as `22ea9e2`. Merge-blocking follow-ups are `628302f`,
`f2d3686`, and `47eb36a`.

### Process capture and relay

- Extended the existing `CreateProcessW(CREATE_SUSPENDED)` + Job Object launcher instead of replacing it with `tokio::process::Command`.
- The launcher now creates inheritable stdout/stderr write pipes, clears inheritance on the read ends, assigns the suspended process to its Job Object, verifies membership, resumes it, and exposes the two read handles to the Supervisor.
- Gateway and Host Agent stdout/stderr are drained immediately by bounded readers. Physical lines are grouped into redaction-safe multiline windows of at most 16 KiB or 250 ms. The line decoder:
  - preserves physical line order and stream identity;
  - preserves newlines inside each coalesced excerpt;
  - normalizes CRLF without creating an extra blank line;
  - reassembles multibyte UTF-8 split across reads;
  - replaces invalid UTF-8 lossily and records `hadInvalidUtf8`;
  - caps a physical line at 64 KiB and marks oversized lines `truncated`;
  - flushes a final partial line at EOF.
- The bounded collector channel never blocks service lifecycle or health work. Channel pressure drops lines, counts bytes and source sequence ranges, and emits one durable `collector-lag` gap excerpt once capacity returns. A full-channel regression test verifies the gap itself is not lost.
- The Host Agent now owns a 1 MiB bounded app-server stderr relay. It coalesces stderr into the same bounded multiline windows so folded headers are redacted as one unit, stores only stderr, emits generation/source sequence/timestamp/truncation/invalid-UTF-8 evidence as base64 over the authenticated loopback management channel, and drops the oldest chunks with explicit dropped-byte accounting.
- Added Host Agent management seam `GET /v1/app-server/logs?after=...&limit=...`. Supervisor polling consumes every retained page, preserves source timestamps, inserts a `relay-overflow` gap when needed, and advances the cursor only through records actually consumed.

### Redaction before persistence and distribution

- All Log Excerpts enter the single Supervisor persistence path in `StateStore::append_log_excerpt_with_limits_at`.
- The raw producer value is normalized, decoded lossily, redacted, bounded to 16 KiB, inserted with `redactionVersion=1`, and only then returned for REST/WebSocket publication. A failed SQLite write suppresses publication.
- Text and structured redaction covers Authorization/Proxy-Authorization/WWW-Authenticate, Bearer/Basic values, access/refresh/session tokens, passwords/passphrases, API keys, cookies, CSRF/XSRF, enrollment/enroll/pairing/bootstrap codes, query parameters, and JSON-style key/value pairs.
- Folded multiline headers and pretty-printed JSON values are covered before persistence and WebSocket/REST distribution. The Supervisor registers its session token and the Host Agent management token as exact runtime secrets; exact matches are replaced longest-first.
- Gateway bootstrap-token logging and Host Agent enrollment-code logging were hardened at the source so those current runtime secrets are not printed at all.
- The raw Host Agent-to-Supervisor relay remains authenticated loopback-only and is never exposed to Flutter or the Gateway, matching the research decision that the Supervisor journal is the only persistence/distribution redaction boundary.

### Bounded Log Excerpts

- Supervisor migration version `5` adds `service_log_retention` and the per-service log index; migrations `1`, `2`, `3`, and `4` remain unchanged.
- Retention is enforced transactionally on every insert and by the hourly sweep:
  - hard maximum 2 MiB of redacted persisted payload per Managed Service;
  - default seven days;
  - existing `app_settings.log_retention_days` supports future safe reduction to 1-7 days;
  - oldest rows are deleted first;
  - `prunedThroughSequence`, dropped bytes, and the shared replay floor never move backwards;
  - sequence IDs are never reused.
- Exact-cutoff rows remain (the established ticket-09 retention boundary is `occurredAt < cutoff`); a newer row survives at the boundary.
- `GET /v1/services/{id}/logs` requires the session bearer token and protocol major, accepts `after`, `limit=1..1000`, and `maxBytes=1..262144`, and returns bounded `items`, `highWaterSequence`, `oldestRetainedSequence`, `prunedThroughSequence`, `gap`, `hasMore`, and retention metadata.
- WebSocket `log.excerpt` payloads are the same redacted `LogExcerpt` DTO. Reconnect uses the durable `after` cursor and replay floor; lagged broadcast receivers close so the client reconnects instead of silently skipping rows. `truncated`, invalid UTF-8, collector lag, relay overflow, retention, and process/generation context remain visible in the payload.

### Operations App

- Added the loopback Log Excerpt client and controller stream aggregation.
- Added a per-service “日志摘录” panel that:
  - loads paginated retained excerpts;
  - streams matching live excerpts while expanded;
  - merges only ascending unique sequences;
  - keeps a bounded 2,000-row / 512 KiB display ring;
  - shows gap and truncation/invalid-UTF-8 notices;
  - supports load-more, copy visible excerpts, and manual export of visible sanitized excerpts only;
  - never creates a second local log database or downloads raw complete log files.
- Updated affected light/dark/narrow goldens after visually inspecting each layout. The only intended visual change is the added collapsed log-excerpt entry on each service card.

### Verification

Full repository gate passed:

```powershell
pnpm verify
```

Result: **PASS**, full profile.

- Operations protocol: 16/16.
- Gateway: 26/26.
- Web: 8/8.
- Host Agent Rust: 17/17.
- Service Supervisor Rust: 97/97.
- Flutter analyze: PASS.
- Flutter tests: 64/64, including updated goldens.
- Flutter Windows release build: PASS.
- Chromium E2E: 7/7.
- LAN tests: 23/23 under each of PowerShell 5.1 and 7.
- Tracker: 8/8; verifier: 10/10; PowerShell syntax: 9 files; worktree consistency: PASS.

Ticket-specific evidence:

- `apps/service-supervisor/tests/log_history.rs`: exact runtime-secret redaction, invalid UTF-8 through secret values, multiline normalization, 2 MiB/7-day metadata, exact retention boundary, bounded pagination, non-reused sequence IDs, and synthetic gap evidence.
- `apps/service-supervisor/tests/log_streaming.rs`: real Supervisor + Gateway fixture; authenticated GET, coalesced stdout/stderr, folded-header redaction, invalid UTF-8, WebSocket replay, disconnect, and reconnect after cursor.
- `apps/service-supervisor/src/runtime.rs` tests: bounded-channel log flood and durable collector-gap emission.
- `apps/host-agent/src/log_relay.rs`: bounded relay flood, multiline coalescing, invalid UTF-8, stream isolation, final partial line, and retained lines accompanying a reported gap.
- `apps/host-agent/tests/host_agent_observation.rs`: authenticated, coalesced app-server stderr relay including a folded-only continuation line over the management endpoint.
- `apps/operations-app/test/services/service_log_panel_test.dart`: initial page, live merge without reload overwrite, gap/truncation notices, copy contents, and export callback containing only visible excerpt objects.
- Updated `connection_page_golden_test.dart` baselines for the intentional collapsed log entry.

### Residual notes

- The retention setting remains data-only in this ticket; ticket 13 owns the Settings UI.
- Export is deliberately the visible bounded sanitized excerpt set, not a complete log archive.
- The Host Agent relay buffer is transient memory. Durable retention and redaction remain Supervisor-owned.
- Multiline redaction boundaries are 16 KiB or 250 ms. A folded-only continuation delayed beyond that window is outside the coalescing guarantee.
- The panel initially loads the oldest retained page and advances forward with load-more; live excerpts append in real time. The display remains bounded to 2,000 rows or 512 KiB but is not virtualized.
- Real installer/login acceptance and production packaging remain tickets 14-16.

## Comments

- 2026-11-28 review fix: Host Agent now performs the same secret and multiline redaction policy before bounded app-server lines are Base64 encoded and relayed to the Supervisor. Tests cover secret headers, folded multiline values, invalid UTF-8, and line/size bounds. Supervisor redaction remains defense in depth.
