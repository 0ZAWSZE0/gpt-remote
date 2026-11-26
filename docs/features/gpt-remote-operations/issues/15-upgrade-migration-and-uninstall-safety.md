# 15: Upgrade, Migration, and Uninstall Safety

**What to build:** The Owner can upgrade the suite without version skew, explicitly migrate existing Gateway data, and uninstall without accidental operational-data loss.

**Blocked by:** 14 (Per-user Suite Installer)

**Type:** implementation

**Status:** ready-for-agent

- [ ] Upgrade gracefully stops the Supervisor, terminates managed process trees, replaces all suite versions together, and restores Desired State.
- [ ] The installer warns about stack interruption and refuses incompatible protocol/data versions with actionable remediation.
- [ ] First-run migration detects known legacy Gateway data only after explicit confirmation and never overwrites or deletes the old source.
- [ ] Uninstall stops the Supervisor and login task, preserves data by default, and deletes it only with an unchecked-by-default explicit option.
- [ ] Tests cover upgrade success/failure, rollback or recovery, migration accept/reject, and uninstall data preservation.
