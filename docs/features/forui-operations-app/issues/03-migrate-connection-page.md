# 03: Migrate Connection page to Forui

**What to build:** Migrate the Connection page (connecting, disconnected, recovery launch, and failure states) to Forui widgets and `forui_lucide` icons while keeping `ConnectionController` and `SupervisorConnector` behavior unchanged.

**Blocked by:** 01

**Type:** implementation

**Status:** resolved

- [x] Connection page widgets and icons migrated to Forui and `forui_lucide`.
- [x] `flutter analyze`, Connection page tests, and regenerated Connection golden baselines pass.
- [x] Live 1440×900 light/dark screenshots verified.

## Answer

Migrated `ConnectionPage` to Forui (`FCard`, `FAlert`, `FButton`, `FCircularProgress`, `FDialog`) and `FLucideIcons`, regenerated golden baselines, and verified with `flutter analyze` (0 issues) and 19/19 Connection widget/golden tests.
