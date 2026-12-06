# 01: Add Forui dependencies, theme, shell, and title bar

**What to build:** Pin `forui: 0.28.0` and `forui_lucide`, wrap the `MaterialApp` root in `FTheme` (`FThemes.neutral` light/dark with `NotoSansSC` and semantic status colors), migrate the workspace shell to `FSidebar`, and update the desktop title bar to Forui styling and `FButton.icon` while preserving window controller behavior.

**Blocked by:** None (can start immediately)

**Type:** implementation

**Status:** resolved

- [x] `forui: 0.28.0` and `forui_lucide` added to the Operations App package dependencies.
- [x] `FTheme` light/dark configured with `NotoSansSC` and centralized semantic status colors.
- [x] Left navigation shell uses `FSidebar` with three fixed workspaces (Services, Logs and Audit, Settings).
- [x] Desktop title bar uses Forui styling and `FButton.icon` with existing `AppWindowController` contract intact.
- [x] `flutter analyze`, affected tests pass, and live 1440×900 light/dark screenshots verified.

## Answer

Configured `forui: 0.28.0` and `forui_lucide`, `FTheme.neutral` light/dark with `NotoSansSC` and `AppStatusColors`, `FSidebar` three-workspace navigation, and Forui desktop title bar controls. Verified with `flutter analyze` (0 issues) and 21/21 unit/widget tests.
