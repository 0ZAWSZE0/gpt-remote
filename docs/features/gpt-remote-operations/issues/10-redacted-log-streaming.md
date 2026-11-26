# 10: Redacted Log Streaming

**What to build:** The Owner can view live and recent redacted output for Gateway, Host Agent, and nested Codex app-server without unbounded log storage or credential leakage.

**Blocked by:** 05 (Host Agent and App-server Control), 09 (Service Events and Audit History)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Gateway and Host Agent stdout/stderr are captured by the Supervisor; Host Agent relays bounded app-server stderr.
- [ ] Tokens, Authorization headers, passwords, session cookies, and enrollment codes are redacted before persistence and transport.
- [ ] Each service retains at most 2 MiB and seven days of Log Excerpts by default with safe configurable reduction.
- [ ] Flutter streams logs, indicates gaps/truncation, and supports copy and manual export without a second full-log mirror.
- [ ] Tests cover multiline output, invalid UTF-8, log floods, redaction, retention, reconnect, and export.
