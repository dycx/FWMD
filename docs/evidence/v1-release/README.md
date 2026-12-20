# MoRead 1.0.0 验证数据

[结论、方法和限制](../../RELEASE_1.0.md) · [原实机报告](../../V1_WINDOWS_AUDIT.md)

> 2026-12-20：release 附件改用 Windows 11 x64 本地重新构建的 `MoRead.exe`（SHA-256 `d3f5a0ea…`）。本地重建版的构建信息与完整 Full 验收结果在 [local-windows11](local-windows11/)；本目录其余 `build.txt` 和测量记录仍对应同源码的 GitHub “交付版”构建 `5015f7cf…`。

| 目录 | 构建与内容 |
|---|---|
| `first-run` / `full` | 中间版首次 Full 与单列首个空窗后的复测。首轮失败记录保留在 `first-run/issues.txt`。 |
| `final` | 交付版 Full 自动测试结果。`first.log` 是本轮单独记录的首次启动。 |
| `window` | 交付版真实窗口截图。`capture.csv` 中的时间从进程启动前计至屏幕像素复制完成。`media-resumed.png` 记录了连续 12 次滚动后停手一秒的画面。 |
| `paired` | 三台 Windows 桌面上的原候选版 `previous` 和中间版 `current` 逐轮对照。 |
| `input` | 中间版使用固定 GDI 采样缓冲后的检测，第二台复现了一次 200 ms 空档。 |
| `final-input` / `settled` | 交付版在新虚机上的测试，以及启动阅读器前等待桌面空置 20 秒的独立复核。 |
| `mac` | 交替运行的两次比较分别是 `rc-final` 与 `rc-rc`、`ship-rc` 与 `ship-ship`。`rc` 代表中间版，`ship` 代表交付版。 |
| `local-windows11` | 2026-12-20 在 Windows 11 x64 本地重建的 release 附件：构建信息、`summary.csv`、无 `issues.txt`（通过）及 Full 原始日志。 |

Windows 各输入测试目录中的 `build.txt` 是该轮阅读器的 SHA-256。`reverse.csv` 与 `drag.csv` 从左到右依次记录输入时刻、输入值、采样时刻和观察到像素变化的时刻。三组时间序列共用同一计时起点，独立写入各列，行号不表示事件对应关系。

复核 [gaps.csv](gaps.csv) 时，先滤掉 `change_ms` 的空单元格，再依次相减。将间隔从小到大排序，取零起始下标 `floor(N × 0.95)` 和 `floor(N × 0.99)`。`gt16_67` 统计大于 1,000 / 60 ms 的间隔，`gt25` 统计大于 25 ms 的间隔。`firstTurn` 和 `maxTurn` 分别取首次和全部转向前后 45 ms 时段内相交间隔的最大值。输入、采样各自的最大间隔见最后两列。

文本数据统一保存为 UTF-8 和 LF。Full 保留机器信息、校验清单、启动与压力汇总、空闲汇总、文末定义日志及部分逐次明细。脚本仅在发现异常时生成 `issues.txt`。截图为原始 PNG。
