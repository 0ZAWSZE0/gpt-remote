## Agent skills

### Issue tracker

Tracked local Markdown issue tracker in `docs/features/<feature>/`. Ignored runtime scratch belongs in `.scratch/`. See `docs/agents/issue-tracker.md`.

### Triage labels

Default canonical labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context documentation rooted at `GLOSSARY.md` and `docs/adr/`. See `docs/agents/domain.md`.

## 验收截图

每次完成代码、界面或配置修改后，在回复用户前必须启动或重启受影响程序，并提供真实运行截图供用户验收。自动测试、日志和构建结果可以补充证据，但不能替代运行截图。
截图引用规则：发送前确认截图文件存在且可读取。Markdown 图片统一使用正斜杠绝对路径，例如 `![验收截图](D:/code/gpt-remote/.scratch/screenshots/example.png)`。命令和 PowerShell 中可以使用 Windows 反斜杠路径；回复中的图片链接使用正斜杠，确保桌面端能够渲染。
