# 09: Service Events and Audit History

**What to build:** The Owner can inspect durable, ordered Service Events and Audit Entries for every Managed Service, including events missed during a temporary Operations App disconnect.

**Blocked by:** 05 (Host Agent and App-server Control), 06 (Desired State, Recovery, and Unmanaged Detection)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Service Events and Audit Entries persist with stable sequence IDs, timestamps, severity, service, failure category, and operation context.
- [ ] WebSocket reconnection replays missed events, and duplicate event IDs are ignored by Flutter.
- [ ] The service detail UI provides filterable, paginated Events and audit evidence without exposing secrets.
- [ ] Event and audit retention enforce seven days/10,000 events and 90 days/20,000 audit rows.
- [ ] Tests cover ordering, pagination, replay, retention, restart persistence, and redaction before storage.
