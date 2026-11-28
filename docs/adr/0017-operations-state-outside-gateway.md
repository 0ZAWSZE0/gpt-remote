# Keep operations state outside the Gateway

## Decision

The Operations App must remain usable when the Gateway is down, and Thread content must remain Host-owned. The Service Supervisor keeps its Service Definitions, Desired State, Service Events, Audit Entries, Log Excerpts, and Single-Service Operation records in its own LocalAppData SQLite database. It exposes no management API through the Gateway.

Normal Operations work, including a normal suite upgrade or rollback, must not read, copy, back up, restore, parse, or modify the Gateway SQLite database. Upgrade backups contain only Supervisor state, Host Agent identity/data, Desired State, Task Scheduler state, the active-version pointer transaction, and Operations-owned evidence.

## Narrow legacy migration exception

The installer may offer a one-time migration from a detected pre-existing Gateway data directory only after the Owner explicitly selects and confirms that copy. That migration may open the legacy source database read-only and use SQLite's backup API to copy the database, including committed WAL content, to a new Gateway data directory.

The exception is deliberately narrow:

- It does not parse, inspect, transform, or expose Gateway Thread content.
- It does not modify the source database, WAL, SHM, or source directory.
- It writes only to a new destination and records source/destination hashes in a migration receipt.
- It refuses unconfirmed, changed, locked, invalid, or colliding sources/destinations.
- It is never used by the normal upgrade backup/restore path.

## Consequences

Operations availability and data ownership remain independent of the Gateway. A normal upgrade cannot mask a Gateway database regression by silently backing up or restoring Gateway-owned state. The explicit migration is a bounded compatibility bridge for legacy installations, not a general Gateway database management capability.
