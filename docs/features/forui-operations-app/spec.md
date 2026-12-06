# Forui Operations App UI Refactor

**Status:** ready-for-agent

## Problem Statement

The desktop Operations App currently uses Material components with a custom theme, giving the Owner a generic Material appearance instead of a cohesive, modern shadcn/ui-inspired desktop interface. At the same time, the Services overview has grown into a large monolithic module, making UI updates harder to review and verify safely.

## Solution

Migrate the Operations App's visual layer—theme, typography integration, icons, navigation shell, dialogs, banners, and controls—to Forui (`0.28.0`, pinned exactly) and `forui_lucide`, while keeping `MaterialApp` as the root application container and preserving ADR-0020's task-focused three-workspace architecture, all controllers, session clients, and the Service Supervisor loopback contract. Perform the migration incrementally page by page, splitting the Services overview first without changing behavior, and regenerating golden baselines and capturing live light/dark screenshots at each step for Owner acceptance.

## User Stories

1. As an Owner, I want the Operations App to use Forui's neutral light and dark themes following my system appearance, so that the desktop client looks clean and consistent with shadcn/ui conventions.
2. As an Owner, I want Chinese text across the Operations App to continue rendering in `NotoSansSC`, so that typography remains legible and consistent.
3. As an Owner, I want the custom desktop title bar to adopt Forui styling and icon buttons while keeping minimize, maximize/restore, and close behavior intact, so that the window frame matches the rest of the app.
4. As an Owner, I want the Connection page to render its connecting, disconnected, recovery, and failure states using Forui components, so that startup and troubleshooting flows feel cohesive.
5. As an Owner, I want to launch Service Supervisor recovery or open logs from the Connection page when disconnected, so that recovery workflows remain intact.
6. As an Owner, I want a fixed left `FSidebar` with three workspaces—Services, Logs and Audit, and Settings—so that routine control stays separated from diagnostics and configuration per ADR-0020.
7. As an Owner, I want global connection and operation banners to remain visible across all three workspaces, so that I never miss an active failure or in-progress operation when switching pages.
8. As an Owner, I want minimal, icon-led Service Summary Cards using `forui_lucide` icons (and the ChatGPT brand icon for Codex app-server), so that service identity and state are scannable at a glance.
9. As an Owner, I want directional dependency arrows and composite Service Status Points to remain clearly rendered using `FTheme` semantic colors, so that dependency relationships and health states are immediately clear.
10. As an Owner, I want start, stop, restart, and force-stop controls on Services to trigger `FDialog` confirmations—with destructive styling for force-stop and clear warnings when an active Turn is running—so that dangerous actions require explicit confirmation.
11. As an Owner, I want to view, copy, edit, or generate the Web Login Password from the Services workspace using Forui inputs and buttons, so that browser authentication to the Web Control Plane remains seamless.
12. As an Owner, I want the Web Control Plane entry card and Host Agent enrollment controls on Services to use Forui components, so that accessing the Web UI and pairing Codex Hosts works reliably.
13. As an Owner, I want the Logs and Audit workspace to display Service Events, Audit Entries, redacted Log Excerpts, and replay-gap indicators in Forui cards and lists, so that I can diagnose issues without cluttering the Services view.
14. As an Owner, I want the Settings workspace to render configuration forms, validation errors, and Network Readiness checks using Forui form controls and alerts, so that editing settings is clear and consistent.
15. As an Owner, I want in-app feedback and alerts to use `FAlert` / `FToaster` while Windows system notifications continue working as before, so that both in-app and OS-level notifications remain dependable.
16. As an Owner, I want the app to render cleanly without overflow or clipping at 1024×720 and 1440×900 across 1.0, 1.5, and 2.0 device pixel ratios in both light and dark themes, so that the UI is reliable on different Windows displays.

## Implementation Decisions

- **UI Library & Version Pin**: Adopt `forui` pinned at `0.28.0` and `forui_lucide` for all general icons; keep the existing ChatGPT SVG brand asset.
- **Root Application & Theme**: Retain `MaterialApp` as the root widget for localization, navigation, and text selection support, wrapping child routes in `FTheme` using `FThemes.neutral` (light and dark, following system mode) with `NotoSansSC` font family and centralized semantic status colors.
- **Information Architecture**: Preserve ADR-0020 unchanged—three fixed left-navigation workspaces (`FSidebar`) for Services, Logs and Audit, and Settings, with persistent global connection/operation banners.
- **Unchanged Core Layers**: Keep all controllers, session clients, window-control MethodChannel contracts, Windows system notifications, localization strings, and the Service Supervisor loopback contract untouched.
- **Services Overview Decomposition**: Split the monolithic Services overview module into focused sub-modules (summary cards, dependency arrows, status points, banners, confirmation dialogs) in a behavior-preserving refactor before migrating its widgets to Forui.
- **Custom Painters**: Keep `CustomPainter` implementations for directional dependency arrows and composite Service Status Points, reading their colors and sizing tokens from `FTheme`.
- **Dialogs, Alerts, and Title Bar**: Migrate confirmation dialogs to `showFDialog` / `FDialog` (using destructive styling for force-stop), in-app notices to `FAlert` / `FToaster`, and desktop title bar controls to Forui styling and `FButton.icon`.
- **Incremental Delivery**: Work on a dedicated feature branch in seven discrete steps: (1) dependencies, theme, shell, and title bar; (2) behavior-preserving split of Services overview; (3) Connection page; (4) Logs and Audit; (5) Settings; (6) Services overview; (7) cleanup of legacy Material theme/icon usages.
- **Governance**: Governed by ADR-0020 and ADR-0022; no `GLOSSARY.md` updates are required as no new domain terms are introduced.

## Testing Decisions

- **Primary Test Seam**: Test at the existing highest UI seam—pumping the top-level `OperationsApp` (or individual workspace/page widgets) injected with fake/stubbed `SupervisorConnector`, observation/operation/configuration clients, recovery launcher, log opener, pairing client, and window controller, matching the existing widget and golden test suites.
- **Behavior-First Assertions**: Assert externally observable behavior (visible Chinese labels, status text, enabled/disabled states, dialog prompts, and recorded client/controller invocations) rather than specific Material or Forui internal widget types.
- **Golden Baselines**: Preserve the existing 44-image golden matrix (1024×720, 1440×900, DPR 1.5/2.0, light/dark, failure and confirmation dialogs) and regenerate baselines per migrated page upon Owner visual approval.
- **Verification Cadence**: Run `flutter analyze` and the affected page/widget tests after each step, launch the live Windows application to capture light and dark 1440×900 screenshots for Owner acceptance before advancing, and run the full `operations-app` test suite plus repository verification (`scripts/verify.mjs`) after the final cleanup step.

## Out of Scope

- Web Control Plane (`apps/web`), Gateway, Host Agent, Service Supervisor, and Windows installer/packaging scripts.
- Changes to the Service Supervisor loopback operations contract, localization copy, or ADR-0020's information architecture.
- Replacing `MaterialApp` with `WidgetsApp` or removing transitive Material dependencies.

## Further Notes

- Related ADRs: `docs/adr/0020-task-focused-operations-ui.md` and `docs/adr/0022-adopt-forui-for-operations-app.md`.
