# Store control metadata in SQLite

The Gateway stores Owner authentication material, Device registrations, Host identities, Thread Leases, event cursors, minimal Thread summaries, and Push subscriptions in SQLite using WAL and versioned Drizzle migrations. We rejected PostgreSQL for the single-Owner deployment because it adds operational overhead without a current concurrency need. Backups are encrypted and contain no Thread messages, source code, terminal output, or screenshots.
