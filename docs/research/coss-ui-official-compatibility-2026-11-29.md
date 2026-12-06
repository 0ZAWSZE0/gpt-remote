# Coss UI 官方兼容性与采用条件研究

- 研究日期：2026-11-29
- 研究对象：Coss UI（coss.com/ui）及其底层 Base UI、Tailwind CSS v4、shadcn CLI 分发链路
- 上游快照：`cosscom/ui` 提交 `106c20b698cad8f7a3f549fd55747a641c8cfd40`（2026-11-26）
- 证据原则：优先使用官网、官方文档、官方 GitHub 源码、npm registry 和许可证；二手文章不作为结论依据
- 结论边界：本文是技术可行性研究，不替代完整迁移原型、性能压测、法务审查或无障碍认证

## 1. 执行结论

**技术结论：Coss UI 适合作为本仓库 Web UI 的候选设计系统，但不适合被当作可直接接入 Flutter 桌面端的通用组件库。**

原因如下：

1. Coss UI 是 React 组件源码集合，不是跨平台组件运行时；官方定位明确是“React apps”，底层为 Base UI、样式层为 Tailwind CSS v4。[S3][S4]
2. 官方推荐方式是通过 shadcn CLI 把源码复制到项目中，或手动复制；项目的组件代码由使用方拥有并维护，而不是通过一个稳定的 npm UI 包自动升级。[S4]
3. 当前 Web UI 已经是 React 19 + Vite + TanStack Router，技术上具备接入基础；但仓库目前没有 Tailwind CSS，需要先引入 Tailwind v4、路径别名和 `components.json`。[S20][S21]
4. 当前桌面端是 Flutter/Dart；Coss 的 React 源码不能直接复用。若要“真正使用 Coss”，桌面端需要改成 WebView/Tauri/Electron 一类 React 承载方式，属于架构级迁移；若保留 Flutter，只能移植其设计 token 与视觉规范，不能复用组件实现。
5. 维护风险主要不是许可证，而是“源码复制 + 活跃演进 + 无公开 release/tag + 局部定制后升级冲突”。适合先做一个垂直切片验证，不建议一次性全量替换。

**建议决策：**

- Web UI：可以进入小范围原型验证。
- Flutter 桌面端：暂不把 Coss UI 作为直接依赖；先明确是否接受桌面端架构调整。
- 若继续：固定上游 commit、建立本地组件清单、安装官方 `coss` skill，并用 shadcn CLI 的预览模式管理升级。
- 首个试点建议只覆盖：左侧导航、一个内容页、一套表单和一个 toast；通过真实键盘、暗色模式和视觉回归后再扩大。

## 2. 项目身份与成熟度

| 项目       | 事实                                                                                                            | 影响                                                                     |
| ---------- | --------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| 官方归属   | GitHub 仓库描述为 “coss.com/ui is the official design system of Cal.com”                                        | 不是个人实验库，有明确的第一方维护方。[S2][S25]                          |
| 当前状态   | README 说明 Cal.com 会“逐步采用”该体系；Roadmap 表示已有 50+ primitives，particles 仍在扩展，atoms 属于后续方向 | 生产导向，但仍在演进，不能假设 API 已冻结。[S3][S8]                      |
| 仓库活跃度 | 截至研究时 11,250 stars、586 forks、11 open issues；最近推送 2026-11-26                                         | 活跃度和社区规模足够，但 issue 数不能单独代表质量。[S25]                 |
| 发布治理   | GitHub releases 为 0，tags 为 0；monorepo 内部 `packages/ui` 版本为 `0.0.0`                                     | 没有可供消费者依赖的公开语义化版本线，升级必须按源码快照管理。[S10][S26] |
| 变更频率   | 2026-03 至 2026-10 的 changelog 含多项 API/文件位置/导出变更和迁移说明                                          | 源码复制后不能“装完即忘”，需要持续跟进差异。[S9]                         |

## 3. 框架兼容性

### 3.1 React

- Base UI 官方声明支持 React 17 及更新版本，npm 元数据中的 peer range 为 `^17 || ^18 || ^19`。[S16][S19][S23]
- Coss UI 官方前置条件只要求“React 项目 + Tailwind CSS v4”；组件示例和内部应用当前使用 React 19。[S4][S10]
- Coss 的 monorepo 内部 `@coss/ui` 包声明 `react`/`react-dom` 为 `^19.2.6`、Next.js 为 `^16.3.8`。这是内部 workspace 包的约束，不等于“所有复制出来的组件只能在 Next.js 中使用”。[S10]

**判断：** 对源码复制方式，Coss 组件本身的 React 下限主要受 Base UI 约束，理论上 React 17+；但 Coss 官方主要验证组合和示例以当前 React/Next 栈为主，实际项目建议至少用 React 19 做首轮验证。

### 3.2 Vite

- Coss 官方没有单独的 Vite 安装页；官方采用通用 React + Tailwind v4 前置条件，并通过 shadcn CLI 分发。[S4]
- Base UI 官方明确声明支持 maintained Vite、webpack、Turbopack、Parcel。[S16]
- shadcn 官方提供完整 Vite 指南：安装 `tailwindcss` 与 `@tailwindcss/vite`，配置 `@` alias，再执行 `shadcn init` 和 `shadcn add`。[S20]
- Coss 组件源码通常以 `"use client"` 开头；该指令在 Vite 中是无害的模块级声明，在 Next.js 中则用于标识 Client Component。[S10]

**判断：** 当前仓库的 Vite Web UI 可以接入。主要工作是 Tailwind v4、路径别名、`components.json`、registry 访问和逐个组件适配，而不是替换打包器。

### 3.3 Next.js 与 SSR

- Coss 文档和 monorepo 示例大量使用 Next.js；Next.js 是官方主要展示栈。[S3][S10]
- Coss 组件是带交互状态的 React Client Component 源码。Next.js App Router 中可由 Server Component 引入 Client Component，但交互边界仍应保持在客户端。[S10]
- Base UI 具备服务端渲染相关实现和测试，例如 prehydration、稳定的 server snapshot；Quick Start 也明确了 portal 和 iOS viewport 的全局初始化要求。[S16][S18]
- Coss 的迁移文档特别提示 `Select`/`Command` 等组件要验证 SSR/hydration；`Select` 推荐先传 `items` 数据，避免仅从 children 推导选项造成 SSR 标签或 hydration 边界问题。[S7]

**判断：**

- Client-only Vite：兼容风险低。
- Next.js/SSR：基础组件层可用，但不是“零配置 SSR 保证”。需要重点验证 Select、Command、Dialog/Portal、主题初始化和首屏水合。
- 若当前桌面 WebView 只加载本地 Web UI，优先按 client-only SPA 处理可显著降低 SSR 风险。

## 4. 分发方式与依赖

### 4.1 分发模式

Coss 官方有两条路径：

1. 自动：`npx shadcn@latest add @coss/<component>`，或初始化时使用 `npx shadcn@latest init @coss/style`。
2. 手动：从组件页复制源码，补装依赖，并调整项目 alias。[S4]

官方刻意采用 shadcn 式“copy, paste, and own”模式：

- 没有统一运行时抽象；
- 组件可由业务直接修改；
- 依赖和本地文件被复制进目标项目；
- 升级需要重新比对或覆盖，而不是简单升级一个包。[S3][S4]

### 4.2 npm 包的实际情况

- 截至 2026-11-29，npm registry 查询 `@coss/ui` 返回 404。[S24]
- Coss 仓库内确有 `@coss/ui` workspace 包，版本 `0.0.0`，用于 monorepo 和 registry 源文件组织。[S10]
- 因此，`@coss/ui` 在文档命令中是 shadcn registry namespace/内部包名，不能据此假设存在一个稳定发布的 `npm install @coss/ui` 公共包。

**采用条件：** 应把 Coss 组件源码 vendoring 到本仓库；不要设计成“升级 npm 依赖即可获得新版 UI”。

### 4.3 核心依赖

Coss 上游 `packages/ui/package.json` 的代表性依赖包括：[S10]

- `@base-ui/react`：当前固定为 `1.9.0`
- `class-variance-authority`
- `clsx`
- `tailwind-merge`
- `lucide-react`
- `motion`
- `next-themes`
- `@daypicker/react`
- Hugeicons 相关包
- Shiki/Rehype 等文档渲染依赖

并非每个组件都需要上述全部依赖。registry 会按组件声明安装对应依赖；例如 toast 依赖 Base UI，日历依赖 DayPicker 和 Lucide。[S13][S14]

**风险点：** registry 中的某些依赖声明没有固定版本；实际版本主要由项目的 lockfile 固定。应先锁定并记录本轮采用的 `@base-ui/react` 版本，避免团队不同成员拉到不同版本。

## 5. Tailwind CSS v4 与配置方式

### 5.1 版本要求

- Coss 官方明确要求 Tailwind CSS v4。[S4]
- 内部包 peer range 为 `>=4.1.17 <5`。[S10]
- shadcn 官方 Tailwind v4 指南说明了 `@theme`、`@theme inline`、React 19 和 CSS variable 方式。[S21]

### 5.2 配置形态

Coss 不再依赖传统 `tailwind.config.js` 中心配置：

- `components.json` 的 `tailwind.config` 为空字符串；
- 全局 CSS 使用 `@import "tailwindcss"`；
- 使用 `@theme inline` 映射语义 token；
- 使用 `@source` 扫描组件路径；
- 使用 `@custom-variant dark (&:is(.dark *))` 定义暗色模式；
- 使用 `@custom-variant fixed (...)` 等自定义 variant。[S11][S12]

Vite 官方推荐方式是安装 `@tailwindcss/vite`，在 `vite.config.ts` 加入 `tailwindcss()`，并在 CSS 中引入 `@import "tailwindcss"`。[S20]

### 5.3 当前仓库额外成本

当前 `apps/web` 是 Vite + React 19，但 `package.json` 没有 Tailwind 依赖，`styles.css` 是手写 CSS 变量和选择器，没有 Tailwind 构建链。这意味着接入 Coss 前至少需要：

1. 增加 Tailwind v4 与 `@tailwindcss/vite`；
2. 配置 `@` 路径别名；
3. 增加 `components.json`；
4. 把 Coss 颜色、字体、radius、sidebar、chart 等 token 合并进全局 CSS；
5. 决定现有手写 CSS 是逐步共存还是分页面替换。

## 6. 主题、设计 token 与暗色模式

### 6.1 Token 体系

Coss 使用 shadcn 风格的 CSS variable 语义 token，并扩展了 Cal.com 需要的状态色：[S5][S12]

- 基础：`background`、`foreground`、`card`、`popover`、`primary`、`secondary`、`muted`、`accent`
- 边框与焦点：`border`、`input`、`ring`
- 状态：`destructive`、`info`、`success`、`warning` 及对应 `foreground`
- 布局：`sidebar-*`
- 图表：`chart-1..5`
- 代码块：`code`、`code-foreground`、`code-highlight`
- 字体：`--font-sans`、`--font-heading`、`--font-mono`
- 圆角：`--radius` 及其派生 `radius-sm/md/lg/xl`

这有利于把“状态色、卡片层级、侧栏、输入框圆角”统一成可审查的设计 token，而不是散落硬编码。

### 6.2 暗色模式

- 全局 CSS 使用 `.dark` 类选择器切换变量。[S5][S12]
- 上游提供 `next-themes` 包装的 `ThemeProvider`，设置 `attribute="class"`、`defaultTheme="system"`、`enableSystem`、`enableColorScheme`。[S28]
- Vite 项目可以保留 `class` 切换机制，但不一定需要引入 `next-themes`；可以沿用项目自己的主题状态管理，只要最终给根节点正确添加 `.dark`。

**采用条件：** 必须在迁移前确定唯一主题 owner。若同时保留现有 `:root`、Coss `.dark` 和页面局部主题状态，容易出现 token 覆盖、首屏闪烁和弹层颜色不一致。

## 7. 无障碍

### 7.1 官方能力

Base UI 官方说明其组件默认处理大量复杂无障碍细节，包括 ARIA attributes、roles、键盘导航、指针交互和 focus management；组件遵循 WAI-ARIA Authoring Practices。[S17]

Coss 官方 skill 进一步要求：

- 图标按钮必须提供可访问名称；
- 表单必须保留 label 或 `aria-label`；
- 错误状态要使用一致的 `aria-invalid`/语义；
- 变更 trigger-based primitive 后要重新做键盘和 a11y 验证；
- 迁移后要检查 focus、Escape、Select/Command SSR 行为。[S29]

### 7.2 不能外包的责任

Base UI/Coss 提供的是基础能力，不自动保证产品合规。项目仍需自行保证：

- 可见的 `:focus-visible` 样式；
- 颜色对比度；
- 图标按钮可访问名称；
- 表单错误提示与控件关联；
- 减少动效偏好；
- 键盘、屏幕阅读器、缩放和高 DPI 回归；
- 业务自定义组件（时间线、审批卡、Markdown、日志查看器）的可访问语义。

**判断：** 无障碍基础优于手写组件，但迁移成本中必须包含真实的键盘和屏幕阅读器验收，不能只看单元测试。

## 8. 图标

- Coss 的 `components.json` 指定 `iconLibrary: "lucide"`。[S11]
- Toast 等组件直接使用 Lucide 图标。[S14]
- 文档站和部分 shared UI 使用 Hugeicons；上游内部应用还出现 Remix Icon 依赖。[S10][S28]
- 这说明 Coss 没有强制一个不可替换的图标运行时；图标通常通过组件源码中的直接 import 使用。

**建议：** 本仓库已使用 `lucide-react`，继续统一用 Lucide 的阻力最低；不要同时把 Hugeicons 和 Remix Icon 引入产品包，除非确有图标缺口。

## 9. 许可证

- Coss 仓库采用 MIT License，版权声明包含 “coss.com and Origin UI”。[S15]
- Base UI 采用 MIT License。[S19]
- MIT 允许使用、复制、修改、合并、发布、分发、再许可和销售，但要求在副本或实质性部分中保留版权和许可声明。[S15][S19]

**采用条件：**

- 保存 `LICENSE`/THIRD_PARTY_NOTICES；
- 对复制进来的 Coss/Base UI 源码保留归属和许可信息；
- 若修改后对外分发，继续满足 MIT notice 要求；
- 以上为工程合规说明，不替代法务意见。

## 10. 可维护性与升级风险

### 10.1 主要风险

| 风险             | 证据                                                             | 后果                                                                               |
| ---------------- | ---------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| 无公开版本线     | tags/releases 均为 0；内部包为 `0.0.0`                           | 不能靠 semver 判断 breaking change，必须按 commit 管理。[S10][S26]                 |
| 源码复制后分叉   | 官方模式是 copy/paste/own                                        | 本地样式和业务改动会使重新 `add` 产生覆盖冲突。[S3][S4]                            |
| 上游仍在演进     | Roadmap 表明 particles/atoms 尚在扩展；changelog 有多次 API 调整 | 现在编写的封装可能需要跟进迁移。[S8][S9]                                           |
| 依赖未全部固定   | registry 依赖以包名声明；内部包固定 `@base-ui/react@1.9.0`       | 不同安装时间可能得到不同传递依赖，需靠 lockfile 和显式版本控制。[S10][S13]         |
| SSR 需要回流验证 | Coss 没有单一 SSR 手册；迁移文档点名 Select/Command hydration    | Next/SSR 项目需要额外的水合和交互回归。[S7]                                        |
| 设计体系偏好     | Tailwind v4、CSS variables、Base UI `render` 组合模型            | 团队和 AI 若沿用 Radix/shadcn 的 `asChild`、`onSelect` 心智，会持续写错。[S7][S29] |

### 10.2 建议的升级策略

1. 记录上游 commit `106c20b698cad8f7a3f549fd55747a641c8cfd40` 作为本轮设计基线。
2. 维护 `coss-components.lock.md`：记录复制过的组件、依赖版本、本地修改点和对应上游路径。
3. 使用 shadcn CLI 的 `--dry-run`、`--diff`、`--view` 预览变更，禁止无审查全量覆盖。[S30]
4. 对所有本地修改加统一标记或在独立 wrapper 中完成，尽量不直接改 vendored 源码。
5. 升级时按组件做视觉、键盘、暗色模式和水合回归，不采用“全项目一次替换”。

## 11. 对 AI/代码生成友好的程度

**评价：高，但需要安装官方规则。**

一手证据：

- 官网定位明确写有 “Designed for developers and AI”。[S1]
- 官方文档提供 `npx skills add cosscom/ui`，并明确支持 Codex、Claude Code、Cursor 等 Agent Skills 生态。[S6]
- 官方提供 `llms.txt`、逐页 Markdown、迁移指南和 particle examples。[S4][S6]
- registry item 描述组件、文件和依赖，便于 CLI 和 LLM 发现。[S22][S29]
- 官方 skill 明确禁止只改 shadcn import、继续使用 Radix `asChild` 等错误做法。[S29]

**风险：** Coss 与 shadcn/Radix 的 API 差异足够大，未加载 skill 或未读组件文档时，模型很容易生成“看起来像 shadcn、实际不能运行”的代码。接入后应把 `npx skills add cosscom/ui` 列为项目初始化步骤，而不是可选项。

## 12. 对本仓库的迁移成本判断

### 12.1 Web UI（React + Vite）

| 工作项                                                    | 成本       | 判断                                                               |
| --------------------------------------------------------- | ---------- | ------------------------------------------------------------------ |
| Tailwind v4 + Vite 插件 + alias + `components.json`       | 低         | 有官方步骤，可一次性完成。[S20]                                    |
| 基础 token、暗色模式、全局字体和 radius                   | 低至中     | CSS 变量可对齐，但要清理现有 token 冲突。[S5]                      |
| Button/Input/Dialog/Toast 等基础组件替换                  | 中         | API 迁移和视觉回归为主。                                           |
| Sidebar、Composer、Timeline、Approval Card 等业务组件重构 | 中至高     | Coss 只提供 primitives/particles，复杂业务组合仍需本仓库自己实现。 |
| 键盘、焦点、屏幕阅读器、SSR/hydration（若启用）           | 中         | Base UI 提供基础，但真实回归不可省。[S17]                          |
| 后续上游升级                                              | 持续中成本 | 源码复制模式决定没有“自动升级”。                                   |

**结论：** Web UI 的技术接入可行，适合先做垂直切片；全量迁移不是依赖替换，而是一次设计系统和组件实现重构。

### 12.2 Flutter 桌面端

- 当前桌面端使用 Flutter/Dart，Coss UI 是 React 源码，不能直接 import、组合或运行。[S3][S4]
- 若要在桌面端“真正复用 Coss”，需要把桌面 UI 承载层改成 React/WebView/Tauri/Electron 等方案，属于架构迁移，成本高，且会改变现有 Flutter 测试、打包和 Windows 壳层策略。
- 若保留 Flutter，只能把 Coss 的颜色、间距、圆角、字体、状态色和交互规范移植到 Flutter theme/widget 层；这不是 Coss 组件复用，而是设计语言对齐。

**结论：** 不应把 Coss UI 列为 Flutter 桌面的直接依赖。桌面端路线必须先做架构决策，不能被“Web UI 可以接入”掩盖。

## 13. 采用前必须满足的条件

1. **Web 端先做原型**：只迁移一个页面和 3-5 个基础组件，验证 Vite、Tailwind v4、暗色模式、portal、toast、键盘操作和构建产物。
2. **锁定源码快照**：记录上游 commit，使用 lockfile 固定 Base UI 等依赖。
3. **安装官方 skill**：`npx skills add cosscom/ui`，并要求实现前读取对应组件文档。
4. **建立本地组件清单**：记录来源、版本、修改点和升级方式。
5. **桌面端单独决策**：Flutter 与 React 两条路线不要混为一个“UI 库替换”任务。
6. **补齐验收门禁**：视觉回归、键盘导航、屏幕阅读器、暗色模式、不同 DPI、CSP/portal 和 SSR（如启用）。
7. **保留许可证与第三方声明**。

## 14. 证据缺口

以下项目本轮没有做到完全证实，不能当作已确认事实：

- 没有完成一个真实 Coss + Vite 的端到端迁移原型，因此没有实测 bundle size、首屏性能、构建时间和运行时兼容问题。
- 没有完整迁移本仓库现有自定义组件，因此无法给出精确人日或精确组件级工作量。
- 没有完成 Next.js App Router 全链路 SSR/hydration 测试；官方有基础能力和注意事项，但没有 Coss 专属一站式 SSR 指南。
- 没有找到 Coss 产品层正式的无障碍认证、WCAG 符合性声明或 VPAT；Base UI 的 WAI-ARIA/测试声明不等同于产品认证。
- 没有找到 Coss UI 专属浏览器支持矩阵；只能引用 Base UI 的 Baseline Widely Available 支持声明。[S16]
- 没有进行法务审查；本文只核对 MIT 许可证文本和 notice 条件。
- npm registry、GitHub tags/releases 和活跃度数据是研究时快照，后续可能变化。

## 15. 最终建议

**Go / No-Go：**

- 对 Web UI：**有条件 Go**。先做单页垂直切片；满足 Vite + Tailwind v4 + a11y + 视觉回归后再扩展。
- 对 Flutter 桌面端：**No-Go（直接采用）**。除非产品明确接受 React/WebView 架构迁移，否则应只移植设计规范。
- 对全量立即迁移：**No-Go**。Coss 当前没有公开语义化版本线，业务组件改造成本和升级治理尚未被验证。

## 16. 一手来源

- [S1] Coss UI 官网：https://coss.com/ui
- [S2] Coss UI 官方 GitHub：https://github.com/cosscom/ui
- [S3] 官方 README：https://github.com/cosscom/ui/blob/main/README.md
- [S4] Get Started 官方文档：https://coss.com/ui/docs/get-started.md
- [S5] Styling 官方文档：https://coss.com/ui/docs/styling.md
- [S6] Skills 官方文档：https://coss.com/ui/docs/skills.md
- [S7] Radix/shadcn 迁移官方文档：https://coss.com/ui/docs/radix-shadcn-migration
- [S8] Roadmap 官方文档：https://coss.com/ui/docs/roadmap.md
- [S9] Changelog 官方文档：https://coss.com/ui/docs/changelog.md
- [S10] Coss `packages/ui/package.json`：https://github.com/cosscom/ui/blob/main/packages/ui/package.json
- [S11] Coss `packages/ui/components.json`：https://github.com/cosscom/ui/blob/main/packages/ui/components.json
- [S12] Coss 全局样式源码：https://github.com/cosscom/ui/blob/main/packages/ui/src/styles/globals.css
- [S13] Coss UI registry：https://github.com/cosscom/ui/blob/main/apps/ui/registry/registry-ui.ts
- [S14] Toast 组件官方文档：https://coss.com/ui/docs/components/toast
- [S15] Coss 许可证：https://github.com/cosscom/ui/blob/main/LICENSE
- [S16] Base UI About 官方文档：https://base-ui.com/react/overview/about.md
- [S17] Base UI Accessibility 官方文档：https://base-ui.com/react/overview/accessibility.md
- [S18] Base UI Quick Start 官方文档：https://base-ui.com/react/overview/quick-start.md
- [S19] Base UI `packages/react/package.json`：https://github.com/mui/base-ui/blob/master/packages/react/package.json
- [S20] shadcn 官方 Vite 指南：https://ui.shadcn.com/docs/installation/vite.md
- [S21] shadcn 官方 Tailwind v4 指南：https://ui.shadcn.com/docs/tailwind-v4.md
- [S22] shadcn 官方 Registry 指南：https://ui.shadcn.com/docs/registry/getting-started.md
- [S23] npm registry `@base-ui/react`：https://registry.npmjs.org/@base-ui%2freact
- [S24] npm registry `@coss/ui` 查询结果：https://registry.npmjs.org/@coss%2fui
- [S25] GitHub API `cosscom/ui` 仓库元数据：https://api.github.com/repos/cosscom/ui
- [S26] GitHub API `cosscom/ui` tags：https://api.github.com/repos/cosscom/ui/tags?per_page=100
- [S27] GitHub API `cosscom/ui` commits：https://api.github.com/repos/cosscom/ui/commits?per_page=100
- [S28] Coss ThemeProvider 源码：https://github.com/cosscom/ui/blob/main/packages/ui/src/shared/theme-provider.tsx
- [S29] Coss 官方 Agent Skill：https://github.com/cosscom/ui/blob/main/apps/ui/skills/coss/SKILL.md
- [S30] Coss CLI 参考：https://github.com/cosscom/ui/blob/main/apps/ui/skills/coss/references/cli.md

## 17. 本仓库核查文件

以下用于判断当前接入面，不是外部一手资料：

- `D:/code/gpt-remote/apps/web/package.json`：React 19、Vite、TanStack Router，当前无 Tailwind 依赖
- `D:/code/gpt-remote/apps/web/vite.config.ts`：当前只有 React 插件和代理，无 Tailwind/Vite alias
- `D:/code/gpt-remote/apps/web/src/styles.css`：手写 CSS 变量和组件样式
- `D:/code/gpt-remote/apps/operations-app/pubspec.yaml`：桌面端为 Flutter/Dart
