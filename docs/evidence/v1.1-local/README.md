# MoRead 1.1.0 · 本地 Windows 构建验证

2026-12-21，在 Windows 11 Pro 10.0.26200 x64、Intel Core Ultra 9 285K、
63.4 GiB 内存的物理机上，用 rustc/cargo 1.100.0 本地构建了提交 `b723be4`
（Cargo 版本 1.1.0）的 Windows x64 版本。目标为 `x86_64-pc-windows-msvc`，
静态 CRT，`/DEBUG:NONE`，路径重映射，构建参数与 1.0.0 本地发布版相同。

[改动与实测说明](../../FONT_SELECTION.md) · [字体渲染审查](../../FONT_RENDERING_AUDIT.md)

## 构建产物与摘要

| 文件 | 字节 | SHA-256 |
|---|---:|---|
| `MoRead.exe` | 14,880,256 | `ab8f037e6820c5f432fd427be211e41a86c2fec02167f31e7aecae67452f9422` |
| `MoRead-Corpus.exe` | 306,176 | `ac3addc027057141f58cdc42f06d7c373bbc3f8a5ad217f34613a89b3b5ca590` |
| `MoRead-v1.1.0-Windows-x64-checks.zip` | 6,096,401 | `34bdfb4c70e96d9cea995bc2faf38e488546989a2f05b2b7307484e8678c9beb` |

EXE 为 x64 GUI 子系统，静态 CRT，版本资源 ProductVersion/FileVersion 1.1.0，
无 VCRUNTIME/MSVCP/UCRT/WebView2 等导入，无延迟导入。验收包包含 8 个输入文件和
`SHA256SUMS.txt`；`acceptance.ps1 -VerifyOnly` 输出
`MoRead 1.1.0 - SHA-256 and PE checks OK`。

仓库早先的 `dist/preview/` 二进制来自 CI 交叉构建（EXE 14,864,896 字节，
SHA-256 `075b11894bcedf040dff253f1771cc08938b00c96bfc98070219706d83ea1a5f`）。
该 CI 构建的测量记录仍在 [`../v1.1-preview/`](../v1.1-preview/)；本报告只记录
本次本地重编后重新验证的结果。两者源码相同，二进制字节不同。

## 验证结果

- `cargo test --locked --release -- --test-threads=1`：**66 passed，0 failed，11 ignored**。
  设置 `MOREAD_MMD` 后 `cargo test --locked --release -- --ignored --test-threads=1`：
  **11 passed**。`tools/Cargo.toml` 的生成器测试：**3 passed**。日志：
  [默认测试](tests-default.log)、[ignored 测试](tests-ignored.log)、[生成器测试](tests-corpus.log)。
- 本地构建验收包在 Windows PowerShell 5.1 下运行 `acceptance.ps1 -Full`：
  **退出码 0，无 `issues.txt`**。136 个结果文件（含 `summary.csv`、`machine.csv`）在
  [`full/`](full/)，控制台日志在 [acceptance-full-ps51.log](acceptance-full-ps51.log)。
  本机 `bench-late-256` 五次 `first_ms` 为 58.15–61.69 ms，中位数 60.54 ms；
  三组 100k 行页签/滚动压力测试 `denied=0`。
- 真实输入/剪贴板测试 [scripts/check-selection.ps1](../../../scripts/check-selection.ps1)
  在真实 1920×1080、100% 缩放下 **18/18 通过**，报告在
  [`selection/verified.txt`](selection/verified.txt)，截图在当前目录 `selection/`。
  测试包含 23 种拉丁字体用的字距样本、前向/反向拖选、跨段、滚轮在顶部保留选区、
  Esc/空白清除、链接点击与拖选区分、表格 Tab、代码缩进、整块复制按钮、脚注/任务框、
  页签切换与文件重载。
- 本地构建在 1920×1080 的 100/125/150/175% 下重新做纯英文 vs 一个/两个汉字的
  `AV`×18 与 `fi`×22 度量，**86 个有效字体×缩放样本的额外字宽全部为 0 px**
  （175% 有 6 种宽字体样本在页面中换行，未计入）。数据见
  [`metric-1920x1080/metric-results.csv`](metric-1920x1080/metric-results.csv)，
  代表性截图见 [Times New Roman 100%](metric-1920x1080/metric-1920x1080-100-TimesNewRoman.png)
  和 [Segoe UI 100%](metric-1920x1080/metric-1920x1080-100-SegoeUI.png)；
  与 1.0.0 的 88/31 px 等差值对照，修复在工作路径上生效。
- 测试机的显示状态在每轮后都已恢复为 3840×2160、150%。

## 测试夹具备注

第一次和第二次运行原 `check-selection.ps1` 时，前一次在首次 Ctrl+C 处、后一次在反向
拖选处，在 1 秒轮询内读到空剪贴板（`observed 0`），其余已执行的检查通过。检查截图显示
选区高亮和文字内容正确。把测试夹具在放入 `untouched` 哨兵后等待 250 ms 再发送 Ctrl+C
后，整套 **18/18** 通过；该调整只涉及测试脚本的输入/剪贴板时序，未修改应用二进制。
应用在实际使用中仍应支持正常选择后手动 Ctrl+C。
