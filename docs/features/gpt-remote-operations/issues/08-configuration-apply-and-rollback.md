# 08: Configuration Apply and Rollback

**What to build:** The Owner can edit allowlisted service settings, review pending changes, restart to apply them, and explicitly roll back to the last healthy configuration when an applied change fails.

**Blocked by:** 05 (Host Agent and App-server Control), 06 (Desired State, Recovery, and Unmanaged Detection)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Only the agreed Gateway, Host Agent, and global fields are accepted; unknown fields and arbitrary arguments or environment maps fail validation.
- [ ] Running-service changes become Pending Configuration with `restartRequired` guidance and no partial application.
- [ ] Successful restart promotes the applied configuration and updates Last Known Good Configuration.
- [ ] Failed health retains the failed attempt and offers an explicit Rollback and restart using Last Known Good Configuration.
- [ ] API, persistence, Flutter, and real process-fixture tests cover validation, apply, failure, and rollback.
