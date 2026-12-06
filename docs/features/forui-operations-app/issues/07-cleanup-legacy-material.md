# 07: Remove legacy Material theme and icon usages

**What to build:** Remove legacy custom Material theme definitions and remaining Material icon/widget usages from the Operations App (keeping `MaterialApp` as root), and run full verification.

**Blocked by:** 03, 04, 05, 06

**Type:** implementation

**Status:** resolved

- [x] Legacy Material theme/icon usages removed across the Operations App (keeping `MaterialApp` as root).
- [x] `flutter analyze` and full Operations App test suite pass.
- [x] Repository verification gate passes.
- [x] Final live 1440×900 light/dark screenshots verified.

## Answer

Migrated `app_notifications.dart` in-app toast UI to Forui (`FCard`, `FButton`, `FButton.icon`, `FLucideIcons`, `AppStatusColors`), kept `MaterialApp` as root per ADR-0022, verified `flutter analyze` (0 issues), full `apps/operations-app` test suite (146/146 passed), Windows build (`gpt_remote_operations.exe`), and `pnpm check:tracker`.
