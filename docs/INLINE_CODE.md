# 墨阅 1.1.1 预览版 · 行内代码修复

[Issue #1](https://github.com/dycx/FWMD/issues/1) 报告单反引号内的字符缺少右侧笔画，拖选后完整显示。旧版逐字绘制底色和文字，下一字符的圆角底色向左延伸了两个像素，盖住了前一个字符的笔画。选中时跳过了这层底色，所以字形恢复完整。

[修复](../src/layout.rs)先画行内代码底色，再依次画搜索高亮、选区和文字。背景宽度使用排版时计算出的字形宽度，保留原有内边距。没有增加位图或更换字体。Windows x64 [预览文件与校验值](../dist/preview/1.1.1/)独立存放，保留已发布的 1.0.0 和 1.1.0 文件。

2026-12-22 的 Release 附件由当前 Windows 11 x64 环境按同一份源码本地重编：`MoRead.exe` 为 14,883,328 字节，SHA-256 为 `ce0916f4f017e3fb9a8afd7ed27a5a6978ab33b8f30ee3db8fce24108b68b27e`；验收包为 6,099,531 字节，SHA-256 为 `9fdebb43632c888c571df226fa57766179a85b87dbbe505e0afa4604e7dfa075`。本地重编版通过 `cargo test --locked --release`（67 + 11 项）、生成器 3 项、`acceptance.ps1 -Full`（退出码 0，无 `issues.txt`）以及 `scripts/check-selection.ps1`（18 项交互检查通过，行内代码截断像素从 188 降到 0）。下文的 Windows 截图与性能数据来自同提交的 CI 交叉编译预览（14,867,968 字节，SHA-256 `2fdc4807df2df02c9bb42281381be899f8bcbe6ff8e902569cd3a363043a4c37`）；本地重编后重新测得的像素数据见[本地验证记录](evidence/v1.1.1-local/README.md)。

## Windows 截图验证

在[托管 Windows 桌面](https://github.com/dycx/FWMD/actions/runs/51065379019)上，用相同的 [inline-code.md](../tests/inline-code.md) 比较 1.1.0 发布包与 1.1.1 预览包。桌面 1920 × 1080，客户区 1280 × 800，缩放 100%。图中第一行为 Markdown 行内代码，第二行为 HTML `<code>`。点击截图可放大。

| 1.1.0，选中前 | 1.1.1，选中前 |
|---|---|
| ![原版字符右侧缺笔](evidence/inline-code/baseline-plain.png) | ![修复版笔画完整](evidence/inline-code/fixed-plain.png) |
| [选中后](evidence/inline-code/baseline-selected.png) | [选中后](evidence/inline-code/fixed-selected.png) |

[测试脚本](../scripts/check-selection.ps1)先截图，再真实拖选第一行，统计选中后有笔画、选中前只有底色的像素。两版选中后均有 1,066 个字形像素，[未选中时缺失的数量](evidence/inline-code/inline-code.txt)从 **188 降至 0**。原有[18 项交互检查](evidence/inline-code/verified.txt)全部通过。该测试复现了遮挡现象，未覆盖报告机器的具体硬件和系统配置。

在 macOS 的 16 px 浅色测试中，旧版相同字符串丢失 203 个字形像素，修复后为 0。Rust 回归测试对照直接光栅化的笔画，覆盖 Markdown 与 HTML 行内代码、16/20/24/32 px、深浅两套主题、折行、全选和部分选中叠加搜索高亮。本地阅读器 79 项和语料生成器 3 项测试通过。外部规范集 1,559 个有效样例中，结构等价 1,479 个、正文匹配 1,490 个，与 1.1.0 一致。

## 性能对比

各平台同一轮内交替运行两版，每个样本各启动 5 次。下表为[进程内首屏时间](evidence/inline-code/launches.csv)中位数，单位为毫秒，顺序为 1.1.0 → 1.1.1。

| 平台 | 常规文档 | 十万行 | 256 MB 混排 | 256 MB 文末定义 |
|---|---:|---:|---:|---:|
| Windows x64 | 35.37 → 35.86 | 35.72 → 36.43 | 39.10 → 38.69 | 62.73 → 64.55 |
| macOS arm64 | 80.06 → 76.26 | 76.04 → 77.28 | 78.48 → 77.75 | 81.50 → 82.04 |

Windows 原生回归通过 67 项，默认忽略 11 项。另在[同一台性能测试机](evidence/inline-code/machine.csv)上运行两个版本，1.1.0 为原 Windows 本地构建，1.1.1 为交叉编译包。两版先各启动一次空窗口。1.1.1 在新虚机上先运行，首次空窗用时 221.07 ms，**冷启动仍未达到 100 ms 目标**。上表不包含这次空窗。验收包的[常规自动化子集](evidence/inline-code/summary.csv)通过，本轮未运行完整 `-Full` 或跨显示器测试。

常规文档空闲时，窗口可见且未最小化，客户区为 1280 × 800 物理像素。通过 `Win32_PerfFormattedData_PerfProc_Process` 每秒采样一次，共 32 次。取最后 10 次各自的最大值，对比 [1.1.0](evidence/inline-code/baseline-idle.csv) 与 [1.1.1](evidence/inline-code/idle-small-1.csv)，WorkingSetPrivate 从 7,872,512 增至 7,876,608 字节，PrivateBytes 从 9,158,656 降至 9,150,464 字节，均在约定预算内。空窗口和十万行样本另见[空闲采样汇总](evidence/inline-code/idle.csv)。

[macOS 十万行往返滚动](evidence/inline-code/stress-mac.csv)各 20,001 帧，P95 从 2.331 变为 2.326 ms，峰值 RSS 从 166,019,072 增至 166,281,216 字节。两版共享缓存峰值均为 16,777,213 字节。RSS 仅用于本机对照。
