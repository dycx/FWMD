# 墨阅 MoRead 1.0.0 · Windows x64

[下载单文件](https://github.com/dycx/FWMD/releases/download/v1.0.0/MoRead.exe) · [可选验收包](https://github.com/dycx/FWMD/releases/download/v1.0.0/MoRead-v1.0.0-Windows-x64-checks.zip) · [SHA-256](../dist/SHA256SUMS.txt) · [功能边界](V1.md)

Windows 10 / 11 x64，静态 CRT，未签名。程序只读打开原文，日常阅读只需 14,855,680 字节的 `MoRead.exe`。验收包内的程序与单文件逐字节一致。PowerShell 校验通过，改动测试文档后的校验按预期失败。

2026-12-20 的 release 附件由当前 Windows 11 x64 本地环境重新构建：`MoRead.exe` SHA-256 为 `d3f5a0ea958c6397d51f44c879e28dd0bf550b7941a80808939c71991577a17c`，配套验收包 SHA-256 为 `7cefd5677fd1d79ab13b387c9ad78f5a85392a50b50b3141cd1577f591751dd4`，包含同一本地 EXE 和本地编译的语料生成器。本地构建通过 `cargo test --release --locked`（61 + 11 项）与 `acceptance.ps1 -Full`（退出码 0，无 `issues.txt`；[结果与构建信息](evidence/v1-release/local-windows11/)）。

下文及 `docs/evidence/v1-release` 中的实测数据（`build.txt` 等）对应同一源码的 GitHub 构建，源代码 [`b114b4c`](https://github.com/dycx/FWMD/commit/b114b4c687f4269b502ff71cefd88f9e303a11e0)，SHA-256 为 `5015f7cf4c0f542e2c7e8ab31516f004bcb6b708b55915f9ee6fa31491e85f0f`；下文称它为“交付版”（第一次修复后的 `04dba9a7…` 称为中间版）。本地发布附件与交付版的源代码和验收脚本相同，仅构建环境不同。

本次只处理[实机审查](V1_WINDOWS_AUDIT.md)中的四项阻断。原始数据来自 Windows 11、150% 缩放的 `ef892af`。本次复测在 GitHub 托管的 Windows Server 2025 x64 可交互桌面进行，系统 10.0.26100，PowerShell 5.1，100% 缩放，客户区 1280 × 800 物理像素。除注明的同机对照外，两批结果受硬件和环境差异影响。

## 1. 文末定义与首屏

分页文件先提交已完整解析的前缀。文末的短定义组可提前核实时，阅读器用固定缓冲检查此前的同名定义风险和围栏状态，让首屏先用已确认的链接和脚注。最多检查末尾 64 KiB 内的 32 个定义。遇到歧义会继续等待顺序索引，后台仍完成全局索引。

| 256 MB 文末定义样本 | 五次内部首屏耗时，ms | 中位数 | 结果 |
|---|---|---:|---|
| 原实机审查 | 336.12 / 342.67 / 343.66 / 347.80 / 342.89 | 342.89 | 5 次超限 |
| [中间版，直接跑 Full](evidence/v1-release/first-run/summary.csv) | 92.01 / 90.95 / 503.92 / 88.07 / 98.19 | 92.01 | 1 次超限 |
| [中间版，单列首次空窗后跑 Full](evidence/v1-release/full/summary.csv) | 98.79 / 97.23 / 94.54 / 95.12 / 97.82 | 97.23 | 5 次均低于 300 ms |
| [交付版，单列首次空窗后跑 Full](evidence/v1-release/final/summary.csv) | 100.61 / 90.51 / 93.24 / 94.48 / 98.72 | 94.48 | 5 次均低于 300 ms |

[首次运行](https://github.com/dycx/FWMD/actions/runs/50575977597)退出码 1。[三条失败记录](evidence/v1-release/first-run/issues.txt)还包括空窗首帧工作时间 209.45 ms 和 `mixed-256` 一次 335.47 ms。两个大文件慢样本在提交前已分别等待约 502 和 332 ms，具体外因尚未确定。

[复跑](https://github.com/dycx/FWMD/actions/runs/50576945761)在另一台新虚机单列了[首次空窗](evidence/v1-release/full/first.log)，随后用相同 EXE 和原版 `acceptance.ps1 -Full` 完成 30 次启动、12 组空闲采样、12 组压力测试，退出码 0，脚本没有生成 `issues.txt`。首次空窗内部计时 228.50 ms，常规小文档首轮 160.44 ms，**未证明冷启动低于 100 ms**。十万行 `mixed-01` 首屏中位数 66.92 ms，最慢 67.89 ms。

[交付版 Full](https://github.com/dycx/FWMD/actions/runs/50582187808)使用同样的单列首次空窗流程，退出码 0，未生成 `issues.txt`。[单列首次空窗](evidence/v1-release/final/first.log)内部计时 249.76 ms。小文档五次首屏中位数 61.08 ms，首次为 174.17 ms，冷启动目标仍未达成。十万行首屏中位数 66.23 ms，最慢 71.19 ms。文末定义样本首屏最慢 100.61 ms，完整索引中位数 603.72 ms。

交付版另用独立进程从启动前计时，五次[屏幕截图](evidence/v1-release/window/)完成于 [231.78–247.08 ms](evidence/v1-release/window/capture.csv)。每张均可读到“文末定义”链接和脚注 1。该时间是这些轮次的可读上界。五次首段和正文上半部像素一致。

## 2. 滚轮换向和拖动折返

滚轮到顶后立即消除多余的位移，越界时重绘，避免复用错误的像素。拖动按物理坐标覆盖整条轨道，消除了两端按半个滑块高度截断的静止区。

[同机对照](https://github.com/dycx/FWMD/actions/runs/50577059741)在三个独立桌面上分别测两版 EXE。每项 60 秒、7,500 个 Win32 输入事件，滚轮每 250 ms 换向，拖动每 1.2 秒折返。使用相同的 11,837,491 字节 `mixed-01.md`。外部进程以 160 Hz 读取前台窗口客户区 760 × 500 正文像素，覆盖不同代码行的行号。使用不合并的鼠标移动输入。虚拟桌面整屏抓取只有约 28 Hz，因此采用窗口 GDI 表面。此方法不含 DWM 合成、显示器扫描和硬件输入延迟。

| 三轮，按 1 / 2 / 3 排列 | 原候选版 | 中间版 |
|---|---|---|
| 拖动全程超过 25 ms 的间隔数 | 36 / 48 / 47 | 1 / 0 / 0 |
| 拖动折返附近最大间隔，ms | 38.45 / 44.98 / 44.87 | 14.70 / 13.53 / 14.02 |
| 首次滚轮换向附近最大间隔，ms | 12.94 / 13.36 / 13.86 | 12.55 / 13.02 / 12.60 |

折返附近统计与转向前后 45 ms 相交的更新间隔。原实机的 131–138 ms 首次换向停顿在这里两版均未复现，无法归因到某一条改动。中间版同机对照中，另有一次拖动和两次滚轮间隔超过 25 ms，对应采样器自身的 20.71、30.97、23.72 ms 空档。原始时间戳全部保留。

[固定采样缓冲复测](https://github.com/dycx/FWMD/actions/runs/50580286946)在中间版发现一次 200.29 ms 首次反向停顿。此时输入和采样仍连续。[测试分支额外计时](https://github.com/dycx/FWMD/actions/runs/50580900000)观察到，滚轮连续输入时多张图表在相邻帧完成，逐次触发行布局失效。16 次短测没有复现相同级别的停顿，无法证明唯一根因。

交付版保留已缓存图表，正文滚动和拖动时暂缓新媒体任务，最后一次移动后等待 64 ms 再按最终视口加载。无需继续输入，[停手后的 Windows 截图](evidence/v1-release/window/media-resumed.png)中时序图和状态图已出现。

[交付版第一轮三机验证](https://github.com/dycx/FWMD/actions/runs/50582187819)中，三次首次换向最大间隔 11.86 / 12.68 / 12.59 ms。三组拖动全程最大 13.03 / 14.24 / 14.16 ms。第 2、3 台的滚轮测试各有一次超过 25 ms，检查脚本如实报错。两次都发生在约 6.9 秒，更新间隔 32.41 / 28.87 ms，同时输入中断 31.42 / 27.96 ms，采样中断 29.62 / 26.87 ms。完整轨迹见 [final-input](evidence/v1-release/final-input/)。

[最终三机复核](https://github.com/dycx/FWMD/actions/runs/50582478771)让新桌面先空置 20 秒，再启动阅读器，未改 EXE、输入频率、测试时长、采样区域或阈值。三台均通过。每组实际采得 9,599 次样本、7,499 次正文变化。[原始数据](evidence/v1-release/settled/)与[逐轮间隔](evidence/v1-release/gaps.csv)包括异常值。

| 每组 60 秒，单位 ms | 第 1 台 | 第 2 台 | 第 3 台 |
|---|---:|---:|---:|
| 首次滚轮反向附近最大间隔 | 12.01 | 12.01 | 12.43 |
| 滚轮全程最大间隔 | 13.08 | 20.61 | 17.95 |
| 拖动折返附近最大间隔 | 12.94 | 13.14 | 12.97 |
| 拖动全程最大间隔 | 12.94 | 16.24 | 13.60 |

六组共 44,988 个相邻更新间隔，超过 25 ms 的有 0 个。先前的首次长停顿和周期性折返停顿没有再出现。仍有 3 个滚轮间隔超过 16.67 ms，分别为 20.605、17.879、17.948 ms。对应区间内采样自身的最大间隔为 13.634、11.952、17.948 ms。受采样精度影响，无法推断每次物理刷新都呈现了新帧。

## 3. 分页重载与跨行代码

- **阅读位置**。在旧内容仍可读时保留最长 160 字节的可见段落样本。重载时依次查询原偏移和按长度变化预测的偏移，每次最多 256,000 字节。20.75 MB 文档切换页签后，[前插前](evidence/v1-release/window/return.png)和[前插后](evidence/v1-release/window/after.png)都从 `ROW 125171` 开始，正文像素一致。[查找 ADD](evidence/v1-release/window/inserted.png)确认新文件已生效，共 5,000 处。磁盘回归另验证 `ROW 125295` 前插再删除后保留 7 像素偏移。
- **脚注**。改为按有界连续内容块识别引用，跨行代码复用行内分隔符上下文。[139,562 字节反例](evidence/v1-release/window/note-large.png)与[小文件](evidence/v1-release/window/note-small.png)的脚注区域一致。`[^ghost]` 留在代码中，真实脚注显示为 1，定义为 `1. R`。两项均有 [Windows 窗口验证](https://github.com/dycx/FWMD/actions/runs/50582187807)及 Rust 回归。

## 4. 内存与持续滚动

[交付版空闲数据](evidence/v1-release/final/idle.csv)来自可见非最小化窗口，按 `Win32_PerfFormattedData_PerfProc_Process` 采集。每轮取最后 10 个样本的最大值，再取三轮最高值，单位为十进制 MB。未主动修剪工作集。

| 输入 | WorkingSetPrivate | PrivateBytes |
|---|---:|---:|
| 空窗 | 6.28 | 7.00 |
| 常规小文档 | 7.83 | 9.08 |
| 十万行 | 20.20 | 21.65 |
| 256 MB 边界文件 | 7.30 | 8.38 |

三组十万行往返压力测试各 20,001 帧。帧工作时间 p95 为 2.39 / 2.39 / 2.42 ms，最慢一帧 10.37 ms。约每秒采样的私有工作集最高 39.07 MB，私有提交最高 41.60 MB。缓存记账最高 16 MiB，分页索引最高 983,040 字节。内部工作计时和低频内存采样均有局限，不能据此保证每次呈现时间或第三方库任意瞬时分配上限。

## 5. 复现和后续项

- [数据和统计口径](evidence/v1-release/README.md)、[Windows 验收指南](WINDOWS_ACCEPTANCE.md)及[手动触发的 Windows 工作流](../.github/workflows/windows-v1.yml)。两个窗口测试脚本会操作鼠标或键盘，仅用于专用交互桌面。`window` 任务留存截图，需人工判读。`input` 的三个时间序列各自独立，`input_ms` 与 `value` 配对，`sample_ms` 和 `change_ms` 按各自次序读取。[逐轮统计](evidence/v1-release/gaps.csv)同时列出采样间隔、更新间隔和转向窗口的最大值。
- macOS 上按相同输入交替运行[原候选版](evidence/v1-release/mac/rc-final.log)和[中间版](evidence/v1-release/mac/rc-rc.log)各五次。文末定义首屏中位数从 191.93 降至 80.37 ms，完整索引从 191.93 增至 219.78 ms。十万行首屏从 77.39 变为 78.83 ms，普通 256 MB 边界文件从 77.59 变为 77.29 ms。十万行[滚动压测](evidence/v1-release/mac/rc-scroll.log)的帧工作 p95 为 2.30 ms，进程峰值 RSS 160.97 MiB。macOS RSS 只用于本地比较。
- [中间版](evidence/v1-release/mac/ship-rc.log)与[交付版](evidence/v1-release/mac/ship-ship.log)再次交替比较。文末定义首屏从 82.30 到 80.35 ms，十万行从 80.14 到 80.68 ms，256 MB 边界文件从 77.33 到 80.10 ms，早定义混合样本从 80.82 到 80.22 ms。交付版[滚动压测](evidence/v1-release/mac/ship-scroll.log)帧工作 p95 为 2.30 ms，峰值 RSS 156.03 MiB。5 / 10 / 20 页签切换 p95 为 3.46 / 3.51 / 3.43 ms。
- macOS 完整回归单线程和并行各 73 项通过，生成器 3 项通过。216 份文档与规范集的诊断计数保持不变。Windows 原生默认测试 61 项通过，11 项需要额外语料或环境的测试未运行。
- 后续保留带实体或强调的自动链接、Ctrl + C 的整块复制、脚注基线、冷机与高 DPI 跨屏、长期内存平台和硬件呈现复核。需要整段代码时使用代码块的「复制」按钮。更完整的差异和限制见[原审查](V1_WINDOWS_AUDIT.md)与[验收契约](ACCEPTANCE.md)。
