# GPT Remote Operations App

Flutter desktop client for the local GPT Remote Service Supervisor.

- Connects only to `127.0.0.1`.
- Discovers the current Owner session through `%LOCALAPPDATA%\GPT Remote Operations\run\supervisor-session.json`.
- Requires the per-session bearer token and rejects protocol-major or stale-session mismatches.
- Shows connected/disconnected state with retry and remediation.

Use the repository-pinned wrapper from the repository root:

```powershell
pnpm operations:pub-get
pnpm operations:analyze
pnpm operations:app:test
pnpm operations:build
```

See `docs/operations-development.md` for protocol generation, Windows Developer Mode/plugin symlink guidance, sandbox app-data redirects, and golden-test policy.
