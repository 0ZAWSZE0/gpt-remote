# GPT Remote

自托管的 Codex Web 控制面：手机或浏览器通过局域网操作本机 Codex Host，直接桥接本机已运行的 ChatGPT/Codex 桌面 `codex app-server` 到 Web UI；桌面程序自行管理账户和登录，本项目不读取、不写入、也不执行任何 ChatGPT/OpenAI 登录。

- 桌面布局：Codex Desktop 风格三栏工作区。
- 手机布局：ChatGPT 风格单列时间线、抽屉导航和底部面板。
- 主题：自动跟随系统明暗主题。
- 架构：Gateway + 出站 Host Agent + 官方 app-server。
- 内容边界：Thread 内容只保存在 Host；Gateway 只保存 Host、Thread 摘要和 Lease 等控制元数据。
- 当前定位：单 Owner、多 Host、局域网 HTTP 首版，不包含公网穿透和 TLS。

## 架构

```text
Browser / Phone
      │ HTTP + WebSocket
      ▼
GPT Remote Gateway (Fastify + SQLite)
      │ WebSocket，由 Host Agent 主动外连
      ▼
GPT Remote Host Agent (Rust)
      │ stdio JSON-RPC
      ▼
Official `codex app-server`
```

Gateway 只转发能力白名单内的 app-server 方法。审批、用户输入和 Lease 都有独立的转发路径；账户登录、配置写入、插件安装、任意文件读写不会暴露给浏览器。

## 环境要求

- Windows 10/11
- Node.js 22+ 和 pnpm 11+
- Rust 1.100+
- Flutter 3.50.0 / Dart 3.14.0（通过 `scripts/flutter.ps1` 使用）
- ChatGPT/Codex 桌面程序已安装并可用；本项目通过官方 `codex app-server` 桥接，不要求也不执行 ChatGPT/OpenAI 登录
- 已验证版本：Codex `0.172.0`

## 快速开始

在仓库根目录执行：

```powershell
pnpm install
pnpm start
```

首次启动会构建共享协议和 Web 资源，然后启动 Gateway。终端会打印类似：

```text
LAN access: http://192.168.x.x:8787
```

1. 在 Gateway 所在电脑打开 **GPT Remote Operations**，进入 **服务 → 网页登录密码**；未设置时会自动生成强随机密码。当前密码由本机加密保存并默认回显，点眼睛可查看，点击保存即可更新。
2. 在手机或另一台电脑访问终端打印的 `LAN access` 地址并登录。WebUI 不再显示密码设置表单。
3. 新开一个 PowerShell，在 Codex Host 上启动 Agent：

```powershell
pnpm host-agent
```

4. Agent 首次启动会在日志中打印一次性 Host 入网码，例如 `enrollment_code=ABCD-EFGH`。
5. 在 Web 左侧 Host 菜单点击 `Add Host`，输入入网码。
6. Host 完成 Ed25519 challenge 后显示 Online，即可选择项目并发送第一条消息。

## Operations App 开发

Operations App、Service Supervisor 与 operations protocol 的开发说明见 `docs/operations-development.md`。Flutter 必须通过仓库内 wrapper 调用，不得依赖 PATH 中的环境版本。

当前 Windows 发布流程提供 per-user Inno Setup 安装包：

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/package-windows.ps1
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/install-windows.ps1 `
  -InstallerPath output/installer/GPT-Remote-Operations-0.1.0-x64.exe
```

安装包会注册当前用户 Supervisor 登录任务、Operations App 快捷方式和通知身份，无需管理员权限。卸载默认保留本地 Operations 数据：

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/uninstall-windows.ps1
```

正常升级备份只包含 Supervisor 状态、Host Agent identity、Desired State、任务状态和 Operations 自己的回滚记录，不读取或恢复 Gateway SQLite。只有安装器中显式确认的一次性 legacy migration 会以只读 SQLite backup 复制旧 Gateway 数据到新目标，并校验源数据库/WAL/SHM 未改变。

## 局域网访问

Gateway 启动后，在**管理员 PowerShell** 中用明确的本机局域网 IPv4 地址运行只读预检：

```powershell
pnpm lan:preflight -LanAddress 192.168.110.101
```

地址必须是实际连接局域网、网络配置为 `Private` 的适配器上的 RFC1918 地址。不要自动取第一个私网地址，因为 WSL、Hyper-V 和其他虚拟适配器也可能提供 `172.16.0.0/12` 地址。可先检查：

```powershell
Get-NetIPAddress -AddressFamily IPv4 |
  Where-Object AddressState -eq Preferred |
  Select-Object InterfaceAlias, IPAddress, PrefixLength
Get-NetConnectionProfile |
  Select-Object InterfaceAlias, NetworkCategory
```

预检只读，不会创建、删除或修改防火墙规则，也不会探测公网地址。它会验证：

- 目标地址属于 RFC1918 私网，且适配器为 `Up`、地址为 `Preferred`、网络配置为 `Private`。
- 当前 PowerShell 是否以管理员身份运行。
- TCP 监听端口是否覆盖目标地址或 `0.0.0.0`。
- 本机 `127.0.0.1` 和目标 LAN 地址的 `/api/health` 是否都返回 GPT Remote Gateway 健康响应。
- 是否只有一条启用、入站、允许、TCP/指定端口、仅 `Private` 配置文件的 `GPT Remote Gateway (TCP <port>)` 规则，并且本地/远程地址、远程端口、程序、服务、接口类型和接口别名过滤均为 `Any`。
- 该受管规则是否禁用 NAT 边缘穿越和阻止规则覆盖：`EdgeTraversalPolicy=Block`、`OverrideBlockRules=False`、`LocalOnlyMapping=False`、`LooseSourceMapping=False`。
- 有效 `ActiveStore` 规则中是否存在其他启用、入站、允许、TCP/指定端口且能作用于目标地址的规则，其配置文件包含 Public/`Any`，或启用了不安全的边缘穿越、阻止规则覆盖、松散源映射；这也包括不同名称的规则和 GPO 来源规则。

退出码为 `0` 表示全部通过，`1` 表示 LAN 就绪检查失败，`2` 表示参数或事实输入无效。失败时最后几行会列出最小修复命令；管理员权限、Gateway 启动和防火墙问题会分别报告。

防火墙规则由下面的命令创建或修复。该命令同样必须以管理员身份运行；若同名规则已存在但属性错误或重复，会先移除错误规则再创建一条精确的 `Private` 规则：

```powershell
pnpm firewall:lan
```

如需只查看修复决定而不修改防火墙，可运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\configure-firewall.ps1 -PlanOnly
```

该规则只允许 `Private` 配置文件的 TCP 8787 入站流量：

```text
GPT Remote Gateway (TCP 8787)
```

删除规则：

```powershell
pnpm firewall:lan:remove
```

请不要把 8787 直接映射到公网。当前首版使用 HTTP，适合可信局域网；远程访问需要后续的隧道、TLS 和额外安全设计。

## 常用命令

```powershell
# 开发模式：Gateway 8787 + Vite 5173
pnpm dev

# 构建全部包
pnpm build

# 完整重建并启动（Gateway/Web + Supervisor + Host Agent + Operations App）
pnpm rebuild:start

# 快速提交门禁：类型检查、单元测试、Rust 格式、PowerShell 语法、tracker
pnpm verify:precommit

# 完整发布门禁：额外运行真实 Chromium E2E 和双 PowerShell 引擎 LAN 测试
pnpm verify

# 单独运行 LAN 命令边界测试
pnpm test:lan

# 只启动已构建的 Gateway
pnpm --dir apps/gateway start

# 只启动 Host Agent
pnpm host-agent
```

开发 Web 时打开 `http://127.0.0.1:5173`；生产/局域网使用 Gateway 的 `8787` 端口。

## 重置 Owner 密码

正常修改路径是本机 **GPT Remote Operations → 服务 → 网页登录密码**。修改成功后会撤销所有已有 WebUI 会话；通常不再需要使用命令行。

兼容/恢复用交互式重置：

```powershell
pnpm reset-password
```

脚本会隐藏输入并要求二次确认，成功后撤销所有现有会话。脚本化场景可使用环境变量：

```powershell
$env:GPT_REMOTE_NEW_PASSWORD = "new-password-at-least-8-chars"
pnpm reset-password
```

## 配置

| 变量                        | 默认值                        | 说明                                |
| --------------------------- | ----------------------------- | ----------------------------------- |
| `GPT_REMOTE_HOST`           | `0.0.0.0`                     | Gateway 监听地址                    |
| `GPT_REMOTE_PORT`           | `8787`                        | Gateway 端口                        |
| `GPT_REMOTE_DATA_DIR`       | `apps/gateway/data`           | Gateway SQLite 与会话数据目录       |
| `GPT_REMOTE_WEB_DIST`       | `apps/web/dist`               | 已构建 Web 资源目录                 |
| `GPT_REMOTE_SESSION_DAYS`   | `30`                          | 滑动会话有效期                      |
| `GPT_REMOTE_GATEWAY_URL`    | `ws://127.0.0.1:8787/ws/host` | Host Agent 连接的 Gateway WebSocket |
| `GPT_REMOTE_AGENT_DATA_DIR` | 系统本地应用数据目录          | Host 身份、密钥和入网状态           |
| `GPT_REMOTE_HOST_NAME`      | 系统主机名                    | Web 中显示的 Host 名称              |
| `GPT_REMOTE_CODEX_PATH`     | `codex`                       | Codex CLI 可执行文件路径            |

Host 身份文件包含 Ed25519 私钥。迁移或备份 Host 时必须保护 `GPT_REMOTE_AGENT_DATA_DIR`。

## 测试与验收

单元/集成测试：

```powershell
pnpm test
```

覆盖范围包括：

- Owner 首次设置、密码登录、会话和登出。
- 能力白名单拒绝账户、配置、插件和任意文件方法。
- Host Ed25519 入网与签名认证。
- 单 Thread Driver Lease。
- 审批请求转发和 Web 审批结果映射。
- Timeline 增量合并与 Composer 行为。

Hermetic Chromium E2E 会先构建 Web Control Plane，再由测试 fixture 提供固定的 Owner、Host、Thread、事件和交互；它不需要 Owner 密码、运行中的 Gateway 或真实 Codex Host：

```powershell
pnpm --dir apps/web test:e2e
```

门禁包括：

- `1440x900` 桌面 dark/light Thread 和 Activity 面板。
- `390x844` 手机单列布局、Thread 导航、抽屉、设置底部面板、Activity 底部面板。
- 固定 fixture 的 streaming、approval presentation 和 completion notification。
- 登录与首次设置表单的 password-manager 语义检查。
- 每个测试都拒绝 console error/warning、page error、失败资源、HTTP 4xx/5xx 和 request failure。
- 缺失 fixture 或已提交 Golden 时直接失败；普通测试只比较，不自动更新。

只有明确需要更新 Golden 时才执行：

```powershell
pnpm --dir apps/web test:e2e:update
```

Golden 位于 `apps/web/e2e/__screenshots__/`。Hermetic Chromium E2E 属于 `pnpm verify`；真实 Codex Host 的 live smoke 不在本门禁内，也不是 `pnpm verify` 的一部分。

### Live Codex smoke

`pnpm live:smoke` 是显式选择加入的 live 验收命令，目标是真实 Gateway、在线 Host Agent 和 Host 上的官方 `codex app-server`。它先通过真实 Gateway 读取并确认预加载 Thread 可用，再通过 Web Control Plane 新建一个带唯一标记的 Thread，要求浏览器在 Turn 完成前观察到 `item/agentMessage/delta`，并最终看到完成通知。

运行前必须具备：

- 运行中的真实 Gateway。
- 一个处于 `online` 状态的已入网 Codex Host，且官方 app-server 可用。
- 该 Host 上一个已存在的 Thread ID。
- 仅通过环境变量提供的 Owner 密码。

```powershell
$env:GPT_REMOTE_LIVE_SMOKE = "1"
$env:GPT_REMOTE_LIVE_GATEWAY_URL = "http://127.0.0.1:8787"
$env:GPT_REMOTE_LIVE_THREAD_ID = "<preloaded-thread-id>"
# 从密码管理器注入 GPT_REMOTE_LIVE_OWNER_PASSWORD，不要把密码写在命令行或仓库中。
pnpm live:smoke
```

如果有多个在线 Host，另外设置 `GPT_REMOTE_LIVE_HOST_ID`。live smoke 不生成截图或 trace，并且输出会移除密码、会话、Thread ID 和唯一提示标记。退出状态明确区分：

- `0`：`LIVE SMOKE: PASS`。
- `1`：`LIVE SMOKE: FAIL`。
- `2`：`LIVE SMOKE: NOT RUN`，缺少或不可用的前置条件绝不会被报告为 PASS。

## 数据与恢复

- Gateway 数据库：`apps/gateway/data/gpt-remote.db`
- Gateway 临时测试数据：`.scratch/`
- Host Agent 默认数据目录由 `directories` 决定；测试脚本可使用 `GPT_REMOTE_AGENT_DATA_DIR`
- SQLite 使用 WAL 模式；备份时应同时处理 `gpt-remote.db`、`-wal` 和 `-shm`

## 当前限制

- 已提供 per-user Windows 安装包、Operations App 和 Supervisor 的 Windows 登录任务；尚未提供 tray 模式。
- 附件上传与 24 小时 Host 临时文件清理尚未完成；附件按钮会显示为未启用。
- 公网访问、TLS、内网穿透、Passkey、MFA、设备审批、PWA 和 Web Push 不在首版。
- 页面内完成/审批提示与标题徽标已提供；后台和锁屏通知未提供。
- Host 必须声明核心能力集合；缺失时会标记为 Incompatible 并拒绝执行。逐方法的 app-server 版本协商矩阵仍是后续工作。
- 手机真机验收需要由 Owner 在同一局域网设备上完成；仓库内的 Chromium 手机仿真不能替代真机证据。
- Windows release 仍保留 Ticket 16 的人工门禁：干净标准用户的 Windows 注销/重新登录、通知中心可见截图、真实 DPI/辅助功能审查、真实 ChatGPT/Codex 桌面 app-server 到 Web UI 的桥接 smoke、代码签名和 Owner 发布签署。

## 故障排查

### `codex` 找不到

确认：

```powershell
codex --version
codex app-server
```

若 Codex 不在 `PATH`：

```powershell
$env:GPT_REMOTE_CODEX_PATH = "C:\path\to\codex.exe"
pnpm host-agent
```

### 手机打不开

1. 确认手机与电脑在同一私有网络。
2. 以管理员身份运行 LAN 预检，并传入实际物理网卡的局域网 IP；不要使用手机上的 `127.0.0.1`，也不要直接选择 WSL/Hyper-V 地址。
3. 根据预检输出的 `Next:` 行启动 Gateway 或运行 `pnpm firewall:lan` 修复防火墙规则。
4. 重新运行预检，直到输出 `LAN readiness: READY`。

### Host 一直 Offline

检查 Host Agent 终端日志。常见原因：

- `GPT_REMOTE_GATEWAY_URL` 指向错误地址。
- Host 入网码过期或被重复使用。
- Gateway 重启期间 Agent 正在退避重连。
- Host Agent 数据目录中的身份与 Gateway 记录不匹配。

## 设计文档

- `GLOSSARY.md`
- `docs/adr/`
- `docs/design/ux-spec.md`
- `docs/acceptance.md`
- `docs/acceptance-report.md`
