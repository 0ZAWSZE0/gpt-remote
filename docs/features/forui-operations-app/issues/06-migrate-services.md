# 06: Migrate Services workspace to Forui

**What to build:** Migrate the Services workspace—Service Summary Cards, directional dependency arrows and Service Status Points (reading `FTheme` tokens), global banners (`FAlert`/`FToaster`), confirmation dialogs (`FDialog` with destructive force-stop styling), Web Login Password panel, Web Control Plane entry card, and Host Agent pairing controls—to Forui and `forui_lucide` (keeping `chatgpt.svg`).

**Blocked by:** 01, 02

**Type:** implementation

**Status:** resolved

- [x] All Services workspace sub-modules migrated to Forui and `forui_lucide` (`chatgpt.svg` preserved).
- [x] Custom painters read colors/dimensions from `FTheme`.
- [x] `flutter analyze`, Services tests, and regenerated golden baselines pass.
- [x] Live 1440×900 light/dark screenshots verified.

## Answer

Migrated all Services workspace sub-modules and `GatewayPasswordCard` to Forui and `FLucideIcons` (preserving `assets/icons/chatgpt.svg`), updated custom painters to read `FTheme`/`AppStatusColors`, regenerated Services and Connection golden baselines, and verified with `flutter analyze` (0 issues) and 146/146 full suite tests.
