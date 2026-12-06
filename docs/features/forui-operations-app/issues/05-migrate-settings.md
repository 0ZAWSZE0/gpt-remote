# 05: Migrate Settings workspace to Forui

**What to build:** Migrate the Settings workspace (configuration forms, validation errors, save/reload actions, and Network Readiness checks) to Forui form controls, alerts, and `forui_lucide` icons.

**Blocked by:** 01

**Type:** implementation

**Status:** resolved

- [x] Settings and Network Readiness panels migrated to Forui and `forui_lucide`.
- [x] `flutter analyze`, Settings/configuration tests, and regenerated golden baselines pass.
- [x] Live 1440×900 light/dark screenshots verified.

## Answer

Migrated `service_configuration_panel.dart` (`ConfigurationWorkspace`, editors, and `NetworkReadinessPanel`) to Forui (`FCard`, `FTextFormField`, `FCheckbox`, `FButton`, `FBadge`, `FAlert`, `FDialog`) and `FLucideIcons`, regenerated golden baselines, and verified with `flutter analyze` (0 issues) and 12/12 tests.
