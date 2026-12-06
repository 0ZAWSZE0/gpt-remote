# Coss UI 对 GPT Remote 桌面端与 Web UI 的兼容性及迁移成本研究

- 日期：2026-11-29
- 范围：`apps/operations-app`、`apps/web`、Windows 发布链、测试与设计资产
- 结论性质：技术研究；本文不修改应用代码

## 1. 执行摘要

**Coss UI 不能直接被 Flutter 导入。** Coss UI 是运行在 React DOM 上的组件源码体系，基于 Base UI，并用 Tailwind CSS v4 和 CSS 变量实现样式；官方推荐通过 shadcn CLI 或手动复制组件源码到 React 项目。[Coss Get Started](https://coss.com/ui/docs/get-started) [Coss Styling](https://coss.com/ui/docs/styling) [cosscom/ui GitHub](https://github.com/cosscom/ui)

因此只有两条真正可行的技术入口：

1. 在 Flutter 中复刻 Coss 的颜色、圆角、间距、字体和组件结构，保留现有原生桌面壳；
2. 把桌面 UI 改成 React 前端，再放入 Tauri/Electron（或 WebView 混合壳）中运行。

WebView/Flutter 混合壳可以做出视觉原型，但不建议作为长期生产架构：它把 Flutter 原生壳、React UI 和 WebView 插件维护风险叠在一起，而当前 `webview_flutter` 的官方插件平台并不包含 Windows。[Flutter webview_flutter](https://pub.dev/packages/webview_flutter)

**推荐路线：先把 Coss 设计 token 和核心组件规范落到现有 React Web UI，再在 Flutter 中复刻同一套 token 和组件；把 Tauri/React 作为独立、可退出的战略迁移项目。** 不要在未验证 Windows 发布链前直接重写桌面端。若最终目标是桌面和 Web 共用一套 React UI，则应选择 Tauri 而不是 Electron；Electron 只在必须固定 Chromium/Node 运行时时考虑。

**最大风险：** 对当前产品而言，不是 Coss 组件本身，而是桌面端迁移会同时重写 UI、原生窗口桥接、Windows 安装/单实例/AUMID/任务计划和 44 张 Golden 基线与真实 Windows 验收资产。Coss 组件采用复制源码而非稳定 npm 版本，还需要固定上游提交，否则会产生设计漂移。

## 2. 仓库现状证据

### 2.1 当前桌面端是 Flutter，不是 Web 技术栈

- `apps/operations-app/pubspec.yaml` 使用 Flutter、`material_ui`、`flutter_svg` 和 Dart 协议包。
- `apps/operations-app/lib/app.dart:46-63` 使用 `MaterialApp`、Material 3 主题和 `_DesktopWindowFrame`。
- `apps/operations-app/lib/theme/app_theme.dart:5-66` 用 `ColorScheme.fromSeed` 生成主题，统一使用 Material 组件主题；`app_radii.dart:4-10` 固定标准圆角为 `12`。
- `docs/operations-development.md:7-12` 明确锁定 Flutter `3.50.0` / Dart `3.14.0`，并要求必须使用 `scripts/flutter.ps1` 包装器。
- `docs/adr/0016-user-session-service-supervisor.md:3` 和 `docs/adr/0018-versioned-loopback-operations-contract.md:3` 把 Flutter Operations App 作为当前架构的一部分，而不是临时 UI。

规模基线（当前工作树统计）：

- `apps/operations-app/lib`：24 个 Dart 文件，约 8,927 行；
- `apps/operations-app/test`：29 个 Dart 测试文件，约 6,430 行；
- `apps/operations-app/test/golden/goldens`：44 张 PNG Golden；
- `apps/web/src`：30 个 TS/TSX/CSS 文件，约 4,036 行，其中 `styles.css` 约 556 行。

### 2.2 当前桌面端已经有原生 Windows 壳

- `apps/operations-app/lib/shell/desktop_title_bar.dart:14-82`：42px 自定义标题栏、拖动区域、最小化/最大化/关闭按钮。
- `apps/operations-app/lib/shell/window_controller.dart:5-36`：通过 `gpt_remote/window` MethodChannel 调用原生窗口操作和打开 WebUI。
- `apps/operations-app/windows/runner/flutter_window.cpp:118-172`：原生侧实现 `minimize`、`toggleMaximize`、`close`、`openWebUi` 等窗口方法。
- `docs/operations-development.md:36-68`：Windows 发布包含 per-user Inno Setup、当前用户任务计划、AUMID、恢复 URI、单实例 mutex、版本原子切换。
- `scripts/package-windows.ps1:200-221`：构建 Flutter Windows release，并把 `build/windows/x64/runner/Release` 直接复制进发布 payload。
- `packaging/GPTRemoteOperations.iss:36-57`：安装包、快捷方式、AUMID 和卸载图标都明确指向 `gpt_remote_operations.exe`。

这些不是 Coss UI 能替代的部分。无论选择哪条迁移路线，都必须保留或重新实现它们。

### 2.3 当前 Web UI 已经是 React，但还没有 Tailwind/Base UI

- `apps/web/package.json:19-40`：React 19、Vite 8、TanStack Router/Query、Lucide，但没有 `tailwindcss`、`@base-ui/react` 或 Coss 组件依赖。
- `apps/web/src/styles.css:1-26`：使用自定义 CSS 变量（`--bg`、`--panel`、`--border`、`--accent`、`--radius`），而不是 Coss/shadcn 的语义 token。
- `apps/web/src/styles.css:364-411`：现有全局通知在桌面端位于 `top: 70px; right: 16px`，移动端位于顶部；这与你要求的统一右下角通知不一致。
- `apps/web/src/app-shell.tsx:30-178`：已有 React 全局通知栈、关闭按钮、最多 3 条、6 秒自动清理，并挂在 `AppShell` 上。

结论：Web UI 是 Coss 的最佳落点，但需要新增 Tailwind v4 和 Base UI，再把现有自定义 CSS 拆成 Coss token + 少量业务样式。

### 2.4 当前 Flutter 通知代码的可复用部分

- `apps/operations-app/lib/notifications/app_notifications.dart:100-159`：`AppNotificationHost` 已把消息定位到 `right: 18, bottom: 18`。
- 同文件 `:172-278`：已有关闭按钮、可选操作按钮、最多 4 条栈式显示。
- `apps/operations-app/lib/features/services/operations_overview.dart:168-175`：操作状态仍作为 `persistentNotices` 的顶部横幅显示；`:615` 的 `_OperationStatusBanner` 承载进度、取消和强制停止。
- `apps/operations-app/test/notifications/app_notifications_test.dart:31-39`：测试目前只断言 `CrossAxisAlignment.center`，没有测量图标、文本、关闭按钮的实际中心线；这不能保证视觉上的垂直居中。

因此，当前问题不是“Flutter 完全没有右下角 toast”，而是同时存在：

- 右下角业务 toast；
- 页面顶部操作状态横幅；
- Web UI 顶部通知；
- 其他局部提示。

若“所有通知”都指短时操作结果，应该统一到同一套 toast；若还包含长时间进度，则需要把进度控件设计成卡片内联状态或右下角可展开状态，而不是混在同一通知区域。

## 3. Coss UI 技术约束

### 3.1 Coss UI 是什么

Coss 官方对自身的定义是：**React 组件库；基于 Base UI；使用 Tailwind CSS 样式；通过复制源码或 shadcn CLI 安装**。[Coss Get Started](https://coss.com/ui/docs/get-started)

关键约束：

1. **运行时是 React DOM。** Flutter 是 Dart/Skia 渲染树，不存在把 Coss `tsx` 或 Tailwind class 直接导入 Flutter 的桥。
2. **样式依赖 Tailwind v4。** 当前 Web 项目没有 Tailwind，需要先升级构建链；当前 Flutter 不是 Tailwind 项目，只能复刻 token。
3. **交互依赖 Base UI。** Coss 的 Dialog、Menu、Toast、Tooltip、Autocomplete 等行为来自 Base UI；Coss 文档明确要求 React 项目配置 Tailwind v4，Base UI 的 portal/stacking 还需要应用根节点做 CSS isolation。
4. **复制源码模式没有 Dart 包。** Coss 官方推荐的安装方式是 `shadcn@latest add @coss/...` 或复制组件源码；仓库中的 `@coss/ui` 是 monorepo 内部包，不是 Flutter 包，也没有可被 Dart 消费的 API。
5. **上游仍在变化。** Coss 的 roadmap 说明 50+ primitives 仍在扩展；changelog 已有多项 breaking change，例如 Segmented Control、Scroll Area、Base UI 版本升级。[Coss Roadmap](https://coss.com/ui/docs/roadmap) [Coss Changelog](https://coss.com/ui/docs/changelog)
6. **Toast 的默认位置符合当前验收目标。** Coss ToastProvider 默认 `bottom-right`，支持 success/error/info/warning、dedupe、action 和 close；这比当前 Web UI 的右上角通知更接近你要求的统一通知模型。[Coss Toast](https://coss.com/ui/docs/components/toast)

### 3.2 对当前项目的兼容性判断

| 目标层                          | Coss 直接兼容度 | 说明                                                                                                          |
| ------------------------------- | --------------: | ------------------------------------------------------------------------------------------------------------- |
| `apps/web` React 页面           |              高 | React 19/Vite 8 可作为宿主；主要工作是 Tailwind v4、Base UI、shadcn registry 和 CSS token 迁移                |
| Tauri/Electron 前端             |              高 | 只需提供 HTML/JS/CSS 环境；Coss 可移植到 Vite，但需验证 `"use client"`、字体和 registry 示例中的 Next.js 假设 |
| Flutter `apps/operations-app`   |      无直接兼容 | 只能把 Coss 的视觉规则翻译成 Dart；交互行为要重新实现                                                         |
| Flutter WebView 内的 React 页面 |      技术上可行 | 需要 Windows WebView2 插件、原生日志/窗口桥和安全边界                                                         |
| Windows 原生标题栏/安装器       |      无直接帮助 | Coss 不提供原生窗口、AUMID、单实例、Task Scheduler 能力                                                       |

### 3.3 Coss token 的可移植部分

Coss 的全局样式已经把颜色和圆角定义成 CSS 变量，例如：

- 背景、前景、Card、Popover、Primary、Secondary、Muted、Accent；
- Destructive、Info、Success、Warning；
- Border、Input、Ring；
- Sidebar 系列 token；
- `--radius: 0.625rem`，以及 `sm/md/lg/xl` 派生圆角。

来源：[Coss globals.css](https://github.com/cosscom/ui/blob/main/packages/ui/src/styles/globals.css)

这部分可以建立一份平台无关的 token 清单：

- Web：直接映射成 CSS 变量 + Tailwind `@theme inline`；
- Flutter：映射成 `ThemeExtension` 或独立 `CossTokens` 类；
- 测试：用同一份 token 快照验证两侧的颜色、圆角、字体和间距。

Coss 的 Card/Toast 组件源码还体现了其视觉语言：Card 使用 `rounded-2xl`、边框、细阴影和 clip padding；Toast 使用 `items-center`、状态图标、标题/描述和 action/close 组合。可以参考：[Card 源码](https://github.com/cosscom/ui/blob/main/packages/ui/src/components/card.tsx) [Toast 源码](https://github.com/cosscom/ui/blob/main/packages/ui/src/components/toast.tsx)

**注意：** 视觉 token 可移植，不代表组件行为可移植。Base UI 的 focus trap、popup portal、keyboard navigation、ARIA 和 Toast viewport 都需要在 Flutter 中重新实现并单独测试。

## 4. 三条路线比较

### 路线 1：Flutter 中复刻 Coss 设计 token 和组件

#### 做法

- 新建 `CossTokens`/`ThemeExtension`：颜色、圆角（建议以 Coss 10px 基准派生 6/8/10/14px）、字体、间距、阴影、状态色。
- 新建 Flutter 版基础组件：`CossFrame`、`CossCard`、`CossButton`、`CossInput`、`CossBadge`、`CossAlert`、`CossDialog`、`CossToast`、`CossMenu`、`CossTabs`、`CossTooltip`。
- 逐步替换 `AppTheme` 中的 Material 默认形状、按钮和输入框主题；不强行把所有 Material 控件一次性替换完。
- 先迁移服务页卡片、操作状态、密码行和左右导航；再迁移日志/设置和确认对话框。
- Toast 统一为右下角 stack；关闭按钮、重试按钮、图标、文本和状态点必须有真实尺寸 golden。
- 保留现有 `DesktopTitleBar`、MethodChannel 和 Windows 发布链，只调整标题栏颜色/间距/图标。

#### 优点

- 保持当前已验证的 Flutter + Windows 原生运行方式。
- 不改 Windows 安装、AUMID、单实例、任务计划和恢复流程。
- 可以逐页迁移，风险局部化。
- Flutter 的键盘焦点、IME、字体和 DPI 行为已在当前测试链内。

#### 缺点

- 是**复刻**，不是使用 Coss 的真实组件实现；未来 Coss 更新不会自动进入 Flutter。
- 44 张 Golden 需要分批更新，且需要人工验收视觉和键盘状态。
- Coss 的 Base UI 行为需要重新实现；Dialog/Menu/Toast 的可访问性要额外验证。

#### 工作量

- Token + 核心 8 个组件原型：**M**（约 2-4 周）
- 全量页面迁移、44 张 Golden、真实 Windows 验收：**L**（约 4-8 周，取决于是否保持所有现有交互）
- 视觉原型可以先做 **S/M**，但不要把它误判为完整迁移。

### 路线 2：Flutter 外壳 + WebView 嵌入 React/Coss

#### 做法

- Flutter 保留原生窗口和标题栏；把 Operations 页面改为一个本地 React/Coss 页面。
- Windows 使用 WebView2；可评估 `flutter_inappwebview_windows`、`webview_flutter_windows` 或 `desktop_webview_window`。
- 通过受限 bridge 暴露：窗口最小化/最大化/关闭、打开 WebUI、打开 Supervisor 日志、恢复/重启操作。
- React 页面通过现有 loopback operations protocol 访问 Rust Supervisor。

#### 可行性证据

- `webview_flutter` 官方插件平台目前是 Android/iOS/macOS，不包含 Windows；Windows 需要额外的第三方实现或自写平台集成。[webview_flutter](https://pub.dev/packages/webview_flutter)
- Windows WebView2 是微软支持的 Chromium 宿主，支持 Evergreen 和 Fixed Version 分发。[WebView2 Introduction](https://learn.microsoft.com/en-us/microsoft-edge/webview2/) [WebView2 Distribution](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)
- 已有第三方 Flutter Windows WebView 包，例如 `flutter_inappwebview_windows`、`webview_flutter_windows`、`desktop_webview_window`；但它们是独立维护的插件，需要审查版本、许可证、插件生命周期和 Flutter 版本兼容性。
- Microsoft 要求把 WebView 内容视为不可信，验证 origin 和 bridge 消息，限制导航和 host object；不要暴露通用代理。[WebView2 Security](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/security)

#### 优点

- 可以最快复用 Coss/React 的视觉和组件行为。
- Web 与 WebView 页面可共用一套 React 组件。
- Flutter 原生窗口和恢复入口暂时可保留。

#### 缺点和阻塞

- 两套 UI runtime：Flutter 外壳 + React WebView，通知、焦点、IME、滚动、右键菜单和 DPI 行为可能不一致。
- Windows 没有 Flutter 官方内置 WebView；第三方插件升级和打包风险高。
- 原生 bridge 涉及窗口控制、日志和恢复动作，必须做 origin allowlist、消息 schema 校验和导航限制。
- WebView2 Runtime 需要在 Windows 10 安装/检测；Windows 11 通常预装，但不能假设所有用户都有。
- 当前 Windows smoke、AUMID、单实例和通知历史测试仍要重写或适配。
- 如果只是把页面上半部分嵌进去，容易继续产生“顶部横幅 + 右下角 toast”的混合通知体验。

#### 工作量

- React/Coss 页面重写：**L**
- Flutter/WebView 桥和 Windows 集成：**M/L**
- 真实 Windows UI、IME、焦点、通知、打包验收：**M/L**
- 总计：**L，约 8-12 周**；不建议作为长期终点。

### 路线 3：Tauri/Electron + React + Coss，替换 Flutter Operations App

#### Tauri 方案

- React 19 + Vite 8 + Tailwind v4 + Coss。
- Tauri 使用系统 WebView2；Windows 11 通常预装，安装器/运行时检测可处理 Windows 10 的边界。[Tauri Webview Versions](https://v2.tauri.app/reference/webview-versions/)
- Rust 已在仓库中使用；窗口定制、单实例、安装器、IPC capability 都有官方方案。[Tauri Window Customization](https://v2.tauri.app/learn/window-customization/) [Tauri Single Instance](https://v2.tauri.app/plugin/single-instance/) [Tauri Windows Installer](https://v2.tauri.app/distribute/windows-installer/)
- Coss UI 只依赖 React/DOM/Tailwind，不依赖 Flutter；Tauri/Electron 都能承载。

#### Electron 方案

- React/Coss 同样可用，且 Chromium 版本固定，视觉回归更可控。
- 但 Electron 会同时携带 Chromium 和 Node.js，应用体积和攻击面更大；安全指南要求 context isolation、sandbox、限制 IPC、CSP，不能把 Node 能力直接暴露给 renderer。[Electron Process Model](https://www.electronjs.org/docs/latest/tutorial/process-model) [Electron Security](https://www.electronjs.org/docs/latest/tutorial/security)
- 本项目已有 Rust Supervisor 和 Rust Host Agent，Tauri 与现有工具链更接近；除非团队明确需要 Electron 生态或固定 Chromium，否则不优先选 Electron。

#### 必须重写的现有资产

- 约 8,927 行 Flutter 页面/逻辑代码；
- 约 29 个 Dart 测试文件、44 张 Golden；
- `DesktopTitleBar` 与 `gpt_remote/window` MethodChannel；
- Windows runner 的日志打开、恢复入口、WebUI 打开；
- `scripts/package-windows.ps1:200-221` 的 Flutter 构建/复制路径；
- `packaging/GPTRemoteOperations.iss:36-57` 的 exe、快捷方式、AUMID；
- `docs/operations-development.md:36-68` 描述的版本原子切换、任务计划、恢复 URI、单实例验证；
- 通知历史、Windows DPI、IME、键盘焦点和真实发布 smoke。

#### 可复用资产

- `packages/operations-protocol/openapi.json` 和 `websocket.schema.json` 可作为 React 客户端契约；当前 OpenAPI 描述的是 Flutter 客户端与 Rust Supervisor 的 loopback 合同。
- 当前 `apps/web` 已有 React Query、TanStack Router、Playwright/Vitest 基础和通知组件经验。
- Rust Supervisor 不需要因为桌面 UI 框架改变而重写。

#### 优点

- 最终可以桌面和 Web 共用 React/Coss 组件和设计 token。
- Coss 的真实 Base UI 行为可以直接使用，不需要在 Flutter 中手工复刻。
- Tauri 使用系统 WebView2，通常比 Electron 更轻；Rust 与仓库现有技术方向一致。

#### 缺点和风险

- 一次性变更面非常大，尤其是 Windows 发布和真实 UI 验收。
- Coss 的 Base UI 组件与当前 Material widget 的键盘/IME/语义模型不同，必须重新验收。
- Tauri capability/IPC、资产协议、单实例、AUMID、任务计划都需要新的安全设计和测试。
- Coss 仍在快速演进；复制源码后需要固定提交和定期审计。

#### 工作量

- 垂直切片（服务页 + 标题栏 + 一个日志页 + Toast）：**M/L**（约 4-6 周）
- 完整功能等价、Windows 发布链、自动化+真实 Windows 验收：**XL**（约 12-20 周）
- 不应把“Tauri 能跑起页面”当成迁移完成；发布和恢复链才是主要成本。

## 5. 推荐方案

### 推荐：路线 1 先行，路线 3 作为可选终局；不采用路线 2 作为生产架构

理由：

1. **当前最需要的是视觉统一，不是运行时重写。** Flutter 的标题栏、MethodChannel、AUMID、单实例、恢复 URI 和 44 张 Golden 都已存在；Coss 不能直接进入 Flutter，但 token 和组件视觉可以复刻。
2. **Web 端可以先获得 Coss 的真实组件收益。** `apps/web` 已经是 React 19 + Vite 8，新增 Tailwind v4 和 Coss registry 的改动边界远小于重写桌面壳。
3. **用一份 token 契约约束两套实现。** 把 Coss 颜色、圆角、间距、字体、状态色和组件尺寸写成平台无关清单；Web 用 CSS/Tailwind，Flutter 用 `ThemeExtension`，避免两边越改越不像。
4. **Tauri 迁移只做 PoC 后再决定。** PoC 必须覆盖标题栏拖动、窗口按钮、服务控制、日志、密码/设置、Toast、单实例、安装/升级和 Windows 通知；如果这些不能在新栈里稳定通过，保留 Flutter 是更理性的结果。
5. **WebView 混合壳只适合设计验证。** 它无法消除 Flutter 与 React 的双栈，反而增加 WebView2 插件、bridge 和 IME/焦点问题。

### 建议的阶段顺序

| 阶段                               | 内容                                                                                        | 工作量 |                                           退出条件 |
| ---------------------------------- | ------------------------------------------------------------------------------------------- | ------ | -------------------------------------------------: |
| 0. 设计契约                        | 固定 Coss 上游提交；提取 token；定义 Card/Frame/Button/Input/Toast 规格                     | S      |                Web/Flutter 共用 token 清单评审通过 |
| 1. Web UI                          | Tailwind v4 + Coss registry；替换自定义 CSS 的语义 token；统一 Toast 为右下角可关闭、非阻塞 | M      |              Chromium E2E + 暗色/亮色/移动截图通过 |
| 2. Flutter 视觉迁移                | Token → ThemeExtension；先服务页、导航、密码行、Toast；保留原生窗口壳                       | M/L    | 关键页面 Golden + 键盘焦点 + 真实 Windows 截图通过 |
| 3. Tauri PoC（可选）               | 只做服务页 + 标题栏 + 日志 + Toast；保留 Supervisor 和协议                                  | M/L    |  Windows 10/11 安装、恢复、单实例、通知 smoke 通过 |
| 4. 全量桌面迁移（仅在 PoC 通过后） | 所有页面、全部测试、Inno/Tauri 发布切换、删除 Flutter 构建链                                | XL     |               功能等价 + 真实 Windows 发布验收通过 |

### 实施边界

- 不在阶段 1/2 同时改 Supervisor 协议；UI 迁移应复用现有 loopback API。
- 不把密码、bearer token 或日志正文写入前端持久化存储。
- 所有通知统一由单一 `NotificationCenter`/Toast provider 发出；短时结果使用右下角可关闭 toast，长时操作进度使用明确的内联状态或可展开状态，不能再次出现顶部横幅作为短时结果。
- Toast 验收必须测量实际几何中心：图标、文本、action、关闭按钮的垂直中心线偏差要固定阈值；仅写 `CrossAxisAlignment.center` 不够。

## 6. 主要阻塞与风险清单

| 风险                                    | 等级 | 影响                                | 缓解                                                                         |
| --------------------------------------- | ---: | ----------------------------------- | ---------------------------------------------------------------------------- |
| Coss 是 React/Tailwind，不是 Flutter 包 |   高 | 不能直接复用组件                    | 路线 1 复刻 token/组件，路线 3 才使用真实 Coss                               |
| Coss 复制源码、仍在 breaking change     |   高 | 升级后组件 API/视觉漂移             | 固定上方提交 `106c20b698cad8f7a3f549fd55747a641c8cfd40`；每次升级做快照 diff |
| Windows WebView2/第三方插件             |   高 | 混合壳崩溃、IME/焦点/DPI 异常       | 不把路线 2 作为生产架构；如试验则先验证插件生命周期和 Runtime 分发           |
| 重写 Windows 发布链                     |   高 | 安装、升级、恢复、AUMID、单实例回归 | Tauri PoC 必须复用现有 installer/smoke 证据，不通过不迁                      |
| Material 与 Base UI 行为差异            | 中高 | 键盘、ARIA、弹层层级变化            | 为 Dialog/Menu/Toast/Tabs 建立跨平台交互测试和真实 Windows 验收              |
| 44 张 Golden 与真实截图资产             | 中高 | 视觉回归维护成本上升                | 分批更新；保留人工验收截图，不自动接受全部 baseline                          |
| 双实现长期漂移                          |   中 | Web/Flutter 设计不一致              | 共享 token JSON、组件规格和截图对照表                                        |
| 通知类型混杂                            |   中 | 顶部横幅、toast、局部提示再次分裂   | 统一通知中心；明确短时/长时/阻断错误的语义                                   |
| Electron 体积与权限面                   | 中高 | 包体、启动、攻击面                  | 优先 Tauri；Electron 必须 sandbox/contextIsolation/CSP/IPC 白名单            |

## 7. 最终建议

**推荐执行顺序：**

1. 先在 Web 端引入 Coss（Tailwind v4 + Base UI + shadcn registry），把颜色、圆角、字体、Card/Frame/Button/Toast 做成共享 token；这是成本最低、收益最直接的一步。
2. 在 Flutter 端建立 Coss token 适配层和核心 widget，不重写原生窗口壳；优先修复服务页、导航、密码行和通知，保留 44 张 Golden 作为视觉门禁。
3. 只有当“桌面和 Web 必须共用一套 React UI”成为明确产品目标时，再启动 Tauri + React + Coss 的垂直切片；通过 Windows 发布链验收后再全量迁移。
4. 不推荐把 Flutter + WebView 作为最终架构；它可以作为一次短周期设计验证，但不能解决双 runtime 和 Windows 验收成本。

**一句话结论：** Coss UI 适合当前 React Web；桌面端近期最稳的是 Flutter 复刻 Coss token，长期若追求单代码库再迁 Tauri，WebView 混合壳不应成为生产路线。

## 8. 证据缺口与结论边界

本文已完成仓库结构、现有 Flutter/Windows 发布链、React Web 技术栈和三条路线的一手资料审查，但以下事项尚未做运行级 PoC，因此成本区间属于工程估算，不是实测结果：

1. **未在 `apps/web` 实际安装 Tailwind v4/Base UI/Coss registry 做构建验证。** 目前结论基于现有 React/Vite 依赖和 Coss 官方接入说明，尚未证明所有现有组件与 Coss 的 portal、字体和 `"use client"` 假设兼容。
2. **未建立 Tauri 或 Electron 垂直切片。** 尚未实测 Windows 10/11 上的标题栏拖动、单实例、日志打开、恢复 URI、AUMID、通知历史和 Inno/Tauri 安装升级。
3. **未测量包体、启动时间、内存和 WebView2 运行时差异。** 当前只判断架构方向，不声称 Tauri 一定比现有 Flutter 包更小或更快。
4. **未逐组件统计迁移面。** 已统计 24 个 Flutter 源文件、29 个测试文件、44 张 Golden，但尚未把每个 Material 控件映射到 Coss/Flutter 替代组件。
5. **未做正式安全审查和许可证归档。** Coss 仓库为 MIT，但实际复制源码时仍需固定提交、保留版权声明并做依赖漏洞审计。

这些缺口不改变当前推荐：先做 Web Coss 接入和 Flutter token 复刻；Tauri 只有在垂直切片与 Windows 发布链 PoC 通过后才进入全量迁移。

## 9. 一手来源

- [Coss UI - Get Started](https://coss.com/ui/docs/get-started)
- [Coss UI - Styling](https://coss.com/ui/docs/styling)
- [Coss UI - Toast](https://coss.com/ui/docs/components/toast)
- [Coss UI - Roadmap](https://coss.com/ui/docs/roadmap)
- [Coss UI - Changelog](https://coss.com/ui/docs/changelog)
- [Coss UI - GitHub](https://github.com/cosscom/ui)
- [Coss UI - MIT License](https://github.com/cosscom/ui/blob/main/LICENSE)
- [Coss UI - globals.css](https://github.com/cosscom/ui/blob/main/packages/ui/src/styles/globals.css)
- [Base UI - Quick Start](https://base-ui.com/react/overview/quick-start)
- [Tailwind CSS - Vite installation](https://tailwindcss.com/docs/installation/using-vite)
- [Microsoft WebView2 - Introduction](https://learn.microsoft.com/en-us/microsoft-edge/webview2/)
- [Microsoft WebView2 - Distribution](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)
- [Microsoft WebView2 - Security](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/security)
- [Flutter webview_flutter](https://pub.dev/packages/webview_flutter)
- [Flutter Windows WebView2 - webview_flutter_windows](https://pub.dev/packages/webview_flutter_windows)
- [Flutter desktop WebView - desktop_webview_window](https://pub.dev/packages/desktop_webview_window)
- [Tauri - What is Tauri](https://v2.tauri.app/start/)
- [Tauri - Webview Versions](https://v2.tauri.app/reference/webview-versions/)
- [Tauri - Window Customization](https://v2.tauri.app/learn/window-customization/)
- [Tauri - Single Instance](https://v2.tauri.app/plugin/single-instance/)
- [Tauri - Windows Installer](https://v2.tauri.app/distribute/windows-installer/)
- [Electron - Process Model](https://www.electronjs.org/docs/latest/tutorial/process-model)
- [Electron - Security](https://www.electronjs.org/docs/latest/tutorial/security)
