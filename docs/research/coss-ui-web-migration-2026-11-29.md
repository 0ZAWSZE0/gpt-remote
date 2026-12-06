# Coss UI 对 GPT Remote Web UI 的兼容性与迁移成本研究

- 日期：2026-11-29
- 范围：`D:/code/gpt-remote/apps/web`
- 代码基线：工作树 `c4e08bc48d861e22d8d6ad8f796bddf40e2e606c` 加现有未提交改动
- 结论性质：技术研究；本文不修改应用代码
- 配套研究：`docs/research/coss-ui-desktop-migration-2026-11-29.md`

## 1. 执行摘要

**Coss UI 在技术上适合当前 Web UI，但不能“安装后原地替换”。** 当前 `apps/web` 已经是 React 19 + Vite 8 + TanStack，和 Coss 的 React 19、Tailwind CSS v4、Base UI 技术方向兼容；真正的工作量在于把 50 KB、329 个顶层类选择器的自建 CSS 系统、原生弹层和消息界面，迁移为 Tailwind v4 token + Base UI/Coss 组件。

**总体迁移成本：L。**

- 只迁移基础视觉组件、导航、弹层、Toast 和表单，保留现有消息 DOM：约 **15-25 人日**。
- 进一步采用 Coss Chat UI 重做 Thread 会话区、Composer、Activity 和移动端面板：总体达到 **L/XL**，约 **25-40 人日**。
- 本估算未包含完整真实设备验收和后续上游升级成本。

**最大阻塞：** 当前 Web UI 没有组件层或 Tailwind，而是 `styles.css` 内的整套定制样式；对话区、流式时间线、审批、活动面板和多端 Golden 又共享这套 DOM。迁移必须成体系重写样式和组件边界，并同步重建截图与交互测试，不能按单文件安全替换。

**推荐路线：** 先做“Coss primitives-first”垂直切片，固定上游提交，只迁移设计 token、Button/Input/Card/Alert/Toast/Dialog/Menu/Sheet；验证暗色、亮色、移动端和 Golden 后，再决定是否采用 Chat UI 重写消息区。不要直接安装 `@coss/ui` 包：其仓库包声明 Next 16 peer；应使用官方推荐的 shadcn registry/复制源码路径，避免给 Vite 应用引入不必要的 Next 约束。

## 2. 当前 Web 技术栈与规模

| 项目       | 现状                                         | 证据                                                                                           |
| ---------- | -------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| 构建       | Vite 8.3.8                                   | `apps/web/package.json:28`、`apps/web/vite.config.ts:5-19`                                     |
| UI runtime | React/React DOM 19.3.1                       | `apps/web/package.json:38-40`                                                                  |
| 语言       | TypeScript 7.0.2                             | `apps/web/package.json:27`                                                                     |
| 路由       | TanStack Router 1.170.46                     | `apps/web/package.json:34-35`、`apps/web/src/router.tsx:16-57`                                 |
| 数据       | TanStack Query 5.108.4 + Context + WebSocket | `apps/web/src/main.tsx:2-20`、`apps/web/src/realtime.ts:36-67`                                 |
| 样式       | 单文件原生 CSS，无 Tailwind                  | `apps/web/src/main.tsx:5`、`apps/web/src/styles.css:1-46`                                      |
| 组件库     | 无；自建 class/JSX 组件                      | `apps/web/src/styles.css` 中的 `.button`、`.field`、`.text-input`、`.callout` 等，见 `148-167` |
| 图标       | Lucide React                                 | `apps/web/package.json:37`；与 Coss primitives 使用的图标体系一致                              |
| Markdown   | `react-markdown` + `remark-gfm`              | `apps/web/package.json:40-41`、`apps/web/src/thread-page.tsx:29-45`                            |
| 单元测试   | Vitest + Testing Library                     | `apps/web/package.json:10,20-29`                                                               |
| E2E        | Playwright，fixture 驱动                     | `apps/web/package.json:13-15`、`apps/web/e2e/control-plane.spec.ts`                            |
| 主题       | `prefers-color-scheme` 媒体查询              | `apps/web/src/styles.css:1-28,415-553`                                                         |
| 通知       | 两套机制：右上通知栈 + 居中错误 toast        | `apps/web/src/app-shell.tsx:14-24,148-178`、`apps/web/src/styles.css:363-370`                  |

当前工作树规模：

- `apps/web/src`：29 个 TS/TSX 文件，约 3,782 行；其中 18 个 TSX，7 个单元测试文件。
- `styles.css`：556 行、50,462 bytes、329 个顶层 class selector、42 个 CSS 变量声明、5 个媒体查询、3 个 keyframe。
- 4 个用户路由：`/setup`、`/login`、`/`、`/thread/$threadId`。
- 9 个 Playwright 用例，覆盖桌面暗色、桌面亮色、手机、流式通知、审批、登录等场景。
- 3 张已提交视觉 Golden：`thread-desktop-dark-1440x900.png`、`thread-desktop-light-1440x900.png`、`thread-phone-dark-390x844.png`。

仓库定位明确要求保持 Codex Desktop 风格三栏工作区和 ChatGPT 风格移动端体验；因此迁移目标不是“套用 Coss 示例页”，而是保留现有信息架构和业务行为。证据：`README.md:3-10`、`README.md:218-239`。

## 3. Coss UI 兼容性判断

| 兼容项       | 判断             | 说明                                                                                                                                            |
| ------------ | ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| React 19     | 兼容             | Coss 上游使用 React 19.2.x；当前 19.3.1 满足其 peer 范围。                                                                                      |
| Vite 8       | 兼容             | Tailwind 官方 `@tailwindcss/vite` 4.3.5 peer 范围包含 Vite 8；shadcn 官方提供 Vite 安装流程。                                                   |
| Tailwind v4  | 必须新增         | Coss 组件是 Tailwind v4 源码，不是普通 CSS 组件。当前项目没有 Tailwind。                                                                        |
| Base UI      | 必须新增         | Coss 的 Dialog、Menu、Toast、Select、Tabs 等建立在 `@base-ui/react` 上；上游 56 个组件中有 48 个直接引用 Base UI。                              |
| Next.js      | 复制源码时非必需 | 当前应使用 shadcn registry/复制源码。上游 `@coss/ui` 包本身声明 Next 16 peer，因此不建议直接把它作为当前 Vite app 的包依赖。                    |
| Dark mode    | 需要适配         | Coss 使用 `.dark` class variant；当前项目使用媒体查询。需在 Vite 入口同步系统主题到 `document.documentElement.classList`，或改造 Coss variant。 |
| Portal 层级  | 需要适配         | Coss 文档要求应用根节点设置 `isolation: isolate`，否则 Dialog/Toast/Popover 可能与现有 `z-index` 冲突。                                         |
| TypeScript 7 | 证据不足         | Coss 上游仓库使用 TypeScript 5.9.x；当前项目是 7.0.2。没有实测编译结果，需在阶段 0 做构建验证。                                                 |
| 现有业务层   | 不受影响         | TanStack Router/Query、Auth/Gateway/Workspace Context、WebSocket、协议和 Markdown 渲染都可保留。                                                |

Coss 官方说明其组件基于 Base UI、使用 Tailwind CSS、通过 shadcn CLI 或复制源码安装。交叉证据：

- [Coss Introduction](https://coss.com/ui/docs)
- [Coss Get Started](https://coss.com/ui/docs/get-started)
- [Coss Styling](https://coss.com/ui/docs/styling)
- [shadcn Vite installation](https://ui.shadcn.com/docs/installation/vite)
- [Tailwind CSS Vite installation](https://tailwindcss.com/docs/installation/using-vite)

本文固定核对的 Coss 上游提交：`106c20b698cad8f7a3f549fd55747a641c8cfd40`（2026-11-26）。上游仍处于快速演进期，changelog 已记录组件拆分、API 参数和 `render` 组合方式的破坏性调整，因此迁移时必须固定 commit 或 registry 快照。

## 4. 页面与组件映射

### 4.1 页面级映射

| 当前页面/区域            | 当前实现                                               | Coss 目标                                                                                | 类型              | 成本 |
| ------------------------ | ------------------------------------------------------ | ---------------------------------------------------------------------------------------- | ----------------- | ---- |
| `/setup`                 | 自建 Auth card、callout、提示文案                      | `Card` + `Alert` + `Button`                                                              | 可直接替换 + 适配 | S    |
| `/login`                 | 自建 field/input/button、password-manager 语义         | `Field` + `Label` + `Input` + `Button` + `Alert`                                         | 需适配            | S/M  |
| `/` 新建会话             | 顶部栏、hero、原生 select、建议按钮、`Composer`        | `Select`/`Combobox` + `Button` + `Alert` + `Composer`                                    | 需适配            | M    |
| `/thread/:threadId` 会话 | 自建三栏布局、消息时间线、活动面板、审批、设置 popover | `Sidebar` + Chat UI + `Tabs` + `Card` + `Collapsible` + `Popover` + `Sheet` + `Composer` | 部分重写          | L/XL |
| 全局壳                   | `AppShell`、自建侧栏、通知栈                           | `SidebarProvider` + `Sidebar` + `Menu` + `ToastProvider`                                 | 结构适配          | M/L  |
| 添加主机                 | 手写 modal、field、input、error                        | `Dialog` + `Field` + `Input` + `Button`                                                  | 需适配            | M    |
| 活动面板                 | 自建 tabs、items、空状态、移动端底部面板               | `Tabs` + `Card` + `Empty` + `ScrollArea` + `Sheet`/`Drawer`                              | 需适配            | M    |
| 审批卡                   | 自建 Card、warning treatment、展开 JSON、操作按钮      | `Card` + `Alert` + `Button` + `Collapsible`                                              | 需适配            | M    |
| 通知                     | 两套自建 DOM，右上与居中                               | `ToastProvider` + `toastManager` + `ToastClose`/`ToastAction`                            | 需重构通知中心    | M    |

证据：

- 路由树：`apps/web/src/router.tsx:16-57`
- 全局壳和通知：`apps/web/src/app-shell.tsx:14-24,148-178`
- 登录/设置页：`apps/web/src/auth-pages.tsx:20-130`
- 新建会话页：`apps/web/src/new-thread-page.tsx:107-218`
- 会话页：`apps/web/src/thread-page.tsx:265-356`
- 活动面板：`apps/web/src/activity-panel.tsx:33-85`
- 审批卡：`apps/web/src/approval-card.tsx:106-171`

### 4.2 基础组件映射

| 现有视觉元素              | Coss 对应                                        | 迁移判断          | 说明                                                                                         |
| ------------------------- | ------------------------------------------------ | ----------------- | -------------------------------------------------------------------------------------------- |
| `.button`、`.icon-button` | `Button` + `buttonVariants`                      | 可直接替换        | 现有 primary/secondary/small/wide 可映射为 variants/size；图标按钮用 `size="icon"`           |
| `.field`、`.text-input`   | `Field` + `Label` + `Input`                      | 可直接替换        | 需保留密码管理器的 name/autocomplete 语义                                                    |
| `.callout`、`.form-error` | `Alert`                                          | 可直接替换        | warning/destructive/info 使用 Coss 状态 variants                                             |
| Card-like panels          | `Card`/`CardHeader`/`CardPanel`/`CardFooter`     | 可直接替换        | 需决定是否保留现有紧凑间距                                                                   |
| 状态 pill / status dot    | `Badge` + 少量业务状态样式                       | 可直接替换        | 状态颜色可映射 success/warning/destructive/muted                                             |
| `LoaderCircle` + `.spin`  | `Spinner`                                        | 可直接替换        | 保留现有业务 loading copy                                                                    |
| `kbd`                     | `Kbd`                                            | 可直接替换        | 新会话快捷键等                                                                               |
| Activity tabs             | `Tabs`                                           | 可直接替换 + 适配 | 当前 DOM 使用 `role=tab`，未来应按 Coss/Base UI API 组合                                     |
| 滚动区域                  | `ScrollArea`                                     | 需适配            | 尤其活动面板和侧栏的 `min-h-0`/`fill` 行为                                                   |
| 原生 `title`              | `Tooltip`                                        | 需适配            | 需引入 TooltipProvider/触发器                                                                |
| 通知栈                    | `Toast`                                          | 需适配            | Coss 默认右下角、支持 close/action/dedupe；但现有状态和自动清理逻辑要重构                    |
| 手写 modal                | `Dialog`                                         | 需适配            | Base UI 负责 focus trap、Escape、portal、aria                                                |
| host picker / 菜单        | `Menu`                                           | 需适配            | `asChild` 思维应改为 Coss/Base UI 的 `render` 组合                                           |
| 上下文 select             | `Select` 或 `Combobox`                           | 需适配            | 当前使用透明 select 覆盖 chip；Coss 需要重新定义 trigger、portal 和键盘行为                  |
| 设置浮层                  | `Popover`                                        | 需适配            | 现有 `.settings-popover` 需迁移为 Base UI Popover                                            |
| 项目/最近折叠             | `Collapsible`                                    | 需适配            | 当前有 `aria-expanded` 和原生按钮，保留状态模型即可                                          |
| 移动端抽屉/底部面板       | `Sheet` / `Drawer`                               | 需适配            | 当前 900px/767px 媒体查询和 scrim 需由 Coss 侧栏/面板行为接管                                |
| Composer                  | `Composer` + `ComposerInput` + `ComposerActions` | 需适配            | API 从简单 string textarea 改为 structured draft；Enter/Shift+Enter 由组件提供，仍需验证 IME |
| 会话消息                  | Coss Chat UI `ChatConversation`/`ChatMessage`    | 部分重写          | 适合展示层，但不接管消息持久化、WebSocket、授权或重试                                        |
| Markdown                  | 保留 `react-markdown`                            | 不可直接替换      | Coss 没有 Markdown renderer；保留现有本地图片 URL transform                                  |
| 业务状态                  | TanStack Query / Context / WebSocket             | 保留              | Coss 只替换展示和交互，不应替换数据层                                                        |

Coss 的 Toast 文档明确说明默认位置是 `bottom-right`，并支持 `ToastProvider`、`toastManager.add`、dedupe、action 和 close；这能替代当前顶部通知栈与居中错误 toast，但需要统一通知语义，而不是只替换 DOM。[Coss Toast 文档](https://coss.com/ui/docs/components/toast)

Coss Composer 文档说明它负责持久 action row、Enter/Shift+Enter、controlled draft 和 submit disabled policy；当前 `Composer` 是自定义 string textarea，迁移时要把 `value/onChange` 改为 `ComposerValue`/`onValueChange`，不能机械替换。[Coss Composer 文档](https://coss.com/ui/docs/components/composer)

Coss Chat UI 文档明确说明组件只处理展示和本地交互，应用仍负责 messages、membership、persistence 和 authorization；当前 Thread 的 WebSocket 流式事件和本地图片 URL transform 必须保留。[Coss Chat UI 文档](https://coss.com/ui/docs/chat)

## 5. 分阶段迁移顺序

| 阶段                  | 工作                                                                                                              | 产出                                             | 等级 |
| --------------------- | ----------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ | ---- |
| 0. 基线与设计契约     | 固定 Coss commit；确定字体、颜色、圆角、间距和现有 Codex 风格的取舍                                               | token 对照表、迁移边界、视觉验收清单             | S    |
| 1. Vite/Tailwind 基座 | 添加 `tailwindcss`、`@tailwindcss/vite`、`@base-ui/react`、shadcn registry；增加 `@/*` alias；设置 root isolation | dev/build/typecheck 通过                         | S    |
| 2. 主题适配           | 处理 `.dark` class 与 `prefers-color-scheme` 的差异；映射 success/warning/destructive/info token                  | 明暗主题切换和系统跟随通过                       | M    |
| 3. 共享 primitives    | Button、Input、Field、Card、Alert、Badge、Spinner、Kbd、Empty、ScrollArea、Tooltip                                | 删除第一批自定义 CSS                             | S/M  |
| 4. 全局壳             | Sidebar、Host picker、项目/最近折叠、Menu、移动端 scrim、Dialog                                                   | 桌面三栏和手机抽屉视觉一致                       | M/L  |
| 5. 表单与认证         | setup/login、添加主机、设置表单                                                                                   | 键盘、密码管理器、错误态通过                     | S/M  |
| 6. 通知中心           | 统一 `ToastProvider`；短时结果、错误、审批/完成提醒使用同一语义；移除顶部结果栈                                   | 右下角、可关闭、非阻塞；Toast action 可重试/撤销 | M    |
| 7. 新建会话           | Context Select/Combobox、建议按钮、Coss Composer                                                                  | `/` 页面交互和视觉回归通过                       | M    |
| 8. 会话与活动         | Chat UI 或 Card/Alert/Collapsible；Activity Tabs/Sheet；审批卡；设置 Popover                                      | Thread 流式、审批、活动、移动端面板通过          | L/XL |
| 9. 测试与清理         | 更新 role/data-slot 查询，替换 `.activity-panel`/`.approval-card` 等脆弱选择器；显式审核三张 Golden               | 单测、E2E、暗/亮/手机 Golden 通过，旧 CSS 删除   | M/L  |

**推荐先做 0-6 阶段的垂直切片。** 这一步已经能证明 Coss 与现有 Vite/React/TanStack 生态兼容，并能优先修复通知和基础视觉一致性；Thread/Chat UI 重写应作为独立的第二阶段，避免一次提交同时改变消息流、布局、主题和测试。

## 6. 风险与缺口

| 风险/缺口                                              | 影响   | 缓解                                                                              |
| ------------------------------------------------------ | ------ | --------------------------------------------------------------------------------- |
| 50 KB 自建 CSS 与 Tailwind 共存时 specificity/重置冲突 | 中高   | 按 layer 分阶段迁移；先 token 和 primitives，再删旧 selector；每阶段做视觉回归    |
| Coss 使用 `.dark` class，当前用媒体查询                | 中     | 在 `main.tsx` 或主题模块同步系统主题；避免首屏闪白                                |
| Chat UI 不是数据层                                     | 高     | 保留现有 WebSocket、Query、timeline merge、审批和本地图片逻辑；Chat UI 只接管展示 |
| Golden 与真实验收资产会大量变更                        | 中高   | 只在明确视觉变更后更新三张 Golden；保留桌面/手机人工验收，不使用自动更新掩盖回归  |
| Base UI portal/focus/keyboard 行为与测试选择器变化     | 中高   | 用 role、label、`data-slot` 取代 class 选择器；补键盘、IME、焦点和移动端测试      |
| Coss 是复制源码且仍在 breaking change                  | 中高   | 固定 commit `106c20b...`；升级时做 registry diff；不要无审查追踪 main             |
| TypeScript 7 + Coss 5.9 源码没有编译实证               | 中     | 阶段 1 立即运行 `typecheck`、`build` 和一个最小页面；失败则回落 TS 5.9 验证分支   |
| 直接安装 `@coss/ui` 会引入 Next peer                   | 中     | 使用 shadcn CLI/复制源码，不把 `@coss/ui` 作为当前 Vite app 的运行时包            |
| 没有 bundle size、真实移动端和可访问性实测             | 待验证 | 在阶段 1/4 加 bundle 统计、真实手机/orientation、键盘和屏幕阅读器测试             |

### 证据缺口

本文足以支持是否启动迁移和阶段排序，但还不足以承诺最终工期：

- 未在 `apps/web` 实际编译 Tailwind v4 + Base UI + Coss 组件，因此 TypeScript 7、Vite 8 和 Coss 复制源码的组合仍是待验证项。
- 未测 Coss 引入后的 bundle 增量、首屏性能和移动端滚动性能。
- 未完成真实 iPhone/Android、屏幕阅读器和 IME 验收。
- 未决定 Thread 是否采用完整 Chat UI，还是只采用 Coss primitives；这会直接改变 L 与 XL 的边界。

## 7. 结论

**采用 Coss UI 是合理的，但应作为一次 Web 设计系统迁移，而不是一次依赖替换。**

- 兼容性：**中高**。React 19 + Vite 8 + TanStack 与 Coss 的运行时方向兼容；主要缺口是 Tailwind v4、Base UI、`.dark` 主题和 portal 隔离。
- 成本：**整体 L**。Primitives/Shell/Toast/Form 的首个可验收切片约 15-25 人日；若采用 Chat UI 重做 Thread、Activity、Composer 和移动端面板，整体进入 **L/XL**，约 25-40 人日。
- 最大阻塞：**现有自建 CSS 和会话展示层没有组件边界**；必须同时处理样式体系、Base UI 交互、流式时间线和 Golden，风险不在 Coss 的 React 兼容性。
- 建议：先固定上游提交并完成 primitives 垂直切片；在真实 Chromium E2E、暗/亮/手机截图和 TypeScript/Vite 构建全部通过后，再投入完整 Chat UI 迁移。

## 8. 一手来源

- [Coss UI Introduction](https://coss.com/ui/docs)
- [Coss UI Get Started](https://coss.com/ui/docs/get-started)
- [Coss UI Styling](https://coss.com/ui/docs/styling)
- [Coss UI Toast](https://coss.com/ui/docs/components/toast)
- [Coss UI Composer](https://coss.com/ui/docs/components/composer)
- [Coss UI Chat](https://coss.com/ui/docs/chat)
- [Coss UI Roadmap](https://coss.com/ui/docs/roadmap)
- [Coss UI Changelog](https://coss.com/ui/docs/changelog)
- [Coss UI GitHub](https://github.com/cosscom/ui)
- [Coss UI `packages/ui/package.json`](https://github.com/cosscom/ui/blob/main/packages/ui/package.json)
- [Coss UI Toast source](https://github.com/cosscom/ui/blob/main/packages/ui/src/components/toast.tsx)
- [Coss UI Sidebar source](https://github.com/cosscom/ui/blob/main/packages/ui/src/components/sidebar.tsx)
- [Coss UI globals.css](https://github.com/cosscom/ui/blob/main/packages/ui/src/styles/globals.css)
- [shadcn/ui Vite installation](https://ui.shadcn.com/docs/installation/vite)
- [Tailwind CSS Vite installation](https://tailwindcss.com/docs/installation/using-vite)

前端仓库证据均以当前工作树为准；测试数量和 Golden 数量为本研究时的文件统计。
