# 17: Task-focused Operations UI

**What to build:** Replace the single scrolling Operations page with fixed left navigation and three task-focused pages: Services, Logs and Audit, and Settings. Services uses compact Service Summary Cards with composite Service Status Points and unchanged controls.

**Blocked by:** none

**Type:** implementation

**Status:** ready-for-human

- [x] Add fixed left navigation for Services, Logs and Audit, and Settings.
- [x] Render Gateway, Host Agent, and Codex app-server as equal-height Service Summary Cards with top-right composite Service Status Points.
- [x] Preserve Start, Stop, Restart, Force Stop, stack, confirmation, timeout, and nested app-server behavior.
- [x] Move events, audit, logs, and runtime details to a service-selected Logs and Audit page.
- [x] Move service configuration, rollback, global settings, and Network Readiness to tabbed Settings.
- [x] Keep stream and operation banners global across pages.
- [x] Add widget coverage for navigation, card selection, status priority, and detail placement.
- [x] Review and update dark/light, 1440x900, 1024x720, high-DPI, and keyboard-focus goldens.
- [x] Run Flutter analyze/tests, relevant Rust configuration tests, and tracker checks.

## Comments

- 2026-11-28: Implemented from the shared design captured in ADR-0020 and the updated Operations spec.
- 2026-11-28: Owner refinement made healthy cards content-sized and much shorter, added a compact `Gateway → Host Agent → Codex app-server` dependency strip with accessible arrow labels, and regenerated affected light/dark and DPI goldens.
- 2026-11-28: Final Owner refinement replaced the dependency strip with arrows directly between minimal cards, removed card state-tag pills, introduced icons and concise Chinese names (`网关`, `本机助手`, `Codex 引擎`), and moved failure-category evidence into Logs and Audit.
- 2026-11-28: Combined Start and Stop into one stateful power button per root service; Restart and Force Stop remain separate.
- 2026-11-29: Added one-click Host Agent pairing/reconnect recovery and clearer `待连接`/`未连接` states; localized the WebUI login and workspace to Chinese and verified both in a real browser.
- 2026-11-29: Added a Codex-style collapsible Project Tree in the WebUI. Projects are deduplicated by root path, Threads without `projectId` are assigned by matching `cwd`, and each project exposes its own new-Thread action.
- 2026-11-29: Matched the native Codex sidebar structure: separate collapsible Project and Recent sections, no Other Conversations group, and Project rows without inline Thread lists. Projects are deduplicated by root using the newest `updatedAt`, then ordered by that value. Live order is `tradingviewz -> gpt-remote -> ai-relay-station -> vps -> inklog-astro -> asmr`.
- 2026-11-29: Matched Codex section affordances: collapsed section chevrons stay visible, expanded section chevrons and Project actions are hidden until hover or visible keyboard focus, and Project settings/add buttons are present as visual placeholders for later functionality.
- 2026-11-29 bug fix: Project and Recent section toggle buttons now fill the entire header row. Regression coverage clicks the center of a collapsed Project header and verifies the folder list returns, matching the Owner-observed failure mode.
- 2026-11-29 follow-up: Project folder rows are now independent disclosure controls. Clicking a project toggles its child Thread list without navigating; the active Thread project auto-expands. Playwright coverage verifies fixture project expansion and collapse.
- Verification: WebUI typecheck passed; Vitest passed 4 files / 11 tests; Vite production build passed; real Chromium showed 6 deduplicated projects plus other conversations, matched 29 Threads to `gpt-remote`, verified collapse, search, project-scoped new Thread, and zero console errors in dark and light themes.

## Answer

Implemented the task-focused Operations workspace defined by ADR-0020 and the updated Operations spec.

- Fixed 176 px left navigation now exposes Services, Logs and Audit, and Settings; the app starts on Services.
- Services renders `网关`, `本机助手`, and `Codex 引擎` as minimal icon-led cards connected directly by dependency arrows; state pills were removed from cards and detailed failure evidence remains in Logs and Audit. The composite status point is red for failed/unhealthy/stop-time-out, yellow for transitional/degraded/connectivity/unmanaged, green for a managed running healthy service with connected dependencies, and gray for a stopped or uninstantiated unknown service. Explicit status text remains visible.
- Card bodies open Logs and Audit with that service selected. A single power control switches between Start and Stop based on state; Restart, Force Stop, stack actions, confirmations, and nested app-server behavior remain independent card controls and do not navigate.
- Logs and Audit contains the service selector, runtime details, and Events, Audit, and Log Excerpts tabs.
- Settings separates Service Configuration, Global Settings, and Network Readiness into tabs.
- Active operations, stream failures, replay gaps, operation results, and control errors remain global banners above every workspace.

### Verification evidence

- `pnpm operations:analyze`: no issues found.
- `pnpm operations:format`: 41 files checked, 0 changed.
- `pnpm operations:app:test`: 112 tests passed, including task-focused workspace tests for navigation, status precedence, responsive dependency-chain layout, the stateful power control, card selection, control isolation, and settings separation, plus all golden tests.
- `pnpm operations:protocol:check`: OpenAPI 3.1 and WebSocket schema valid.
- `cargo test --manifest-path apps/service-supervisor/Cargo.toml configuration_api`: configuration API test passed (1 passed).
- `pnpm check:tracker`: tracker durability check passed; 30 retained tracker files tracked.
- `pnpm operations:build`: Windows release built successfully at `apps/operations-app/build/windows/x64/runner/Release/gpt_remote_operations.exe`.
- Updated and visually inspected light/dark 1440x900 and 1024x720 service, logs/audit, settings, failure, operation, high-DPI, and keyboard-focus golden images.
- New workspace tests: `apps/operations-app/test/services/task_focused_workspace_test.dart`; new page goldens: `logs-audit-light-1440x900.png`, `logs-audit-dark-1024x720.png`, `settings-light-1440x900.png`, and `settings-dark-1024x720.png`.

### Remaining acceptance

- Owner visual acceptance of the running Windows build remains open. The release executable was launched for manual verification; no automated test substitutes for that final visual/product check.
