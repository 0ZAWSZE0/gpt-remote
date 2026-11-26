# 01: Make the local tracker durable

**What to build:** The Owner can use the local Markdown tracker without mixing issue history with Host Agent runtime data, logs, traces, or other scratch artifacts. Tracker files survive normal repository cleanup and remain available for later engineering flows.

**Blocked by:** None (can start immediately)

**Type:** implementation

**Status:** resolved

- [x] Spec, map, and ticket files live in a location that is retained in version control.
- [x] Host Agent test data, logs, traces, and captured runtime artifacts remain ignored.
- [x] The tracker documentation points to the actual layout.
- [x] A deterministic check distinguishes retained tracker files from ignored runtime files.

## Answer

The durable tracker now lives under `docs/features/release-hardening/`. The spec, map, and numbered tickets are normal tracked repository files, while `.scratch/` remains the ignored namespace for Host Agent test state, logs, traces, screenshots, and other runtime output.

`pnpm check:tracker` verifies that every `docs/features/` file is tracked, that representative `.scratch/` paths are ignored, and that no `.scratch/` file is tracked. `pnpm test:tracker` covers the checker's success and failure behavior.

Verification:

- `pnpm test:tracker`: 4 tests passed.
- `pnpm check:tracker`: passed after the durable tracker files were staged.
