# 1.0.0 Windows 实机审查证据

对应的结论、方法与发布门槛见 [Windows 实机审查](../../V1_WINDOWS_AUDIT.md)。本目录保存
2026-12-20 在 Windows 11 专业版 10.0.26200 x64、单屏 3840×2160、150% 缩放下的原始结果和截图。

- `acceptance-full/`：提交自带 `acceptance.ps1 -Full` 的原始输出，包含 `issues.txt`、`summary.csv`、
  `idle.csv`、stress CSV 和各次 bench 日志。`issues.txt` 中只有五条 `bench-late-256-*`。
- `logs/`：默认/Full 验收控制台日志、PowerShell 5.1 日志、Windows 单元测试与本地语料日志、
  外部启动窗口计时、真实输入三轮汇总、只读/临时索引日志等。
- `real-input/`：三轮 `summary-v1-r*.csv` 和 12 份逐次屏幕更新 `frames.csv`。
- `startup/`：外部 250 ms 截止截图及约 500 ms 的 late-256 截图。
- `reload/`：分页文件切换到 50% 位置、切走切回、前插 5,000 段后自动重载的截图。
- 根目录的输入与截图：`footnote-code-large.md/.png`（流式脚注反例）、`gfm-links.md` 与
  `gfm-links-crop.png`、`ui-functional.md`。
- `ui-functional/`、`file-dialog/`、`drag-drop/`、`boundary/`、`scaling/`、`small-mermaid/`、
  `mixed-search/`、`file-cases/`：其余交互、边界、缩放、图表与搜索的截图证据。

本轮新增的临时测试脚本在审查机的 `runs/win-validation` 中，不随仓库分发；报告正文保留了输入、
参数和判据。仓库中的自动验收入口是 [acceptance.ps1](../../../scripts/acceptance.ps1) 和
[measure.ps1](../../../scripts/measure.ps1)。
