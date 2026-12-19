# 首屏优先和增量索引实测

本轮以[上一版 8c05d42](https://github.com/dycx/FWMD/tree/8c05d42e86af7f40913ddf55da06132832a17e1d)为基线。[R8 Windows 10/11 x64 EXE](https://github.com/dycx/FWMD/blob/14db590a535540b3b51f2c7549a50e32b0921c02/dist/FWMD.exe) 为 14,411,264 字节，SHA-256 为 `5713439db5285aa6e7d274c4aedd1978881ad139f4d416ea76911fb39566ac85`。macOS arm64 进行了实际窗口测试。Windows 仅完成静态 CRT 交叉编译、[PE 导入](evidence/progressive/r8-pe.log)和[四项资源](evidence/progressive/r8-resources.log)检查，尚未签名。WMI、实际冷启动、4K 及呈现帧率仍待 Windows 实测。

## 结果

初次定位的 256 MB 单次记录为 [615.80 ms](OPTIMIZATION.md)。这次用同一份旧二进制重新执行 5 次，基线中位数 635.22 ms。R8 为 72.50 ms，降低 88.6%。10 万行混合文档的中位数由 117.53 降到 74.43 ms，降低 36.7%。

每轮均重建 Release，交替启动两种文档各 5 次，分别统计中位数和最慢一次。另跑空窗口、small、20 页签及巨型块。物理客户区 1280 × 800。计时起点为 App 初始化，终点为首次含正文且通过引用检查的 present 返回。图表和图片可异步补齐。未包含创建进程、完整动态加载和最后的系统合成。基线在全量索引后才能提交首屏。R4 起，首屏和首次完整索引提交分开计时，滚动短测等到完整索引到位才开始。下表时间单位均为 ms。

| 版本与原始数据 | 256 MB 首屏中位 / 最慢 | 256 MB 完整索引提交中位 | 十万行首屏中位 / 最慢 | 十万行帧工作 P95 中位 |
|---|---:|---:|---:|---:|
| [基线](evidence/progressive/base-gui.log) | 635.22 / 676.95 | 635.22 | 117.53 / 141.77 | 2.393 |
| [R4 增量发布](evidence/progressive/r4-gui.log) | 128.81 / 142.32 | 842.51 | 125.52 / 136.04 | 2.438 |
| [R5 首次绘制取件](evidence/progressive/r5-gui.log) | 84.48 / 90.16 | 691.29 | 89.10 / 97.76 | 2.602 |
| [R6 媒体配额](evidence/progressive/r6-gui.log) | 77.42 / 131.33 | 641.50 | 81.71 / 92.16 | 2.419 |
| [R7 短行扫描](evidence/progressive/r7-gui.log) | 79.63 / 88.22 | 421.57 | 91.30 / 133.69 | 2.460 |
| [R8 等待引用时去重](evidence/progressive/r8-gui.log) | 72.50 / 72.87 | 398.86 | 74.43 / 76.19 | 2.393 |

### 十万行耗时回退

R4 的后台读取中位数 5.78 ms、索引 6.23 ms，文档就绪时刻 12.60 ms。原生窗口建好时刻 65.83 ms，首帧工作仅 1.97 ms，正文提交却在 125.52 ms。旧流程依赖窗口事件队列派发文档，窗口首次绘制可能先画加载提示。

R5 将就绪结果留在仅保留最新一份的槽中，窗口创建后及首次绘制前直接取件。后台仍发唤醒信号，界面线程不等待磁盘。首次窗口呈现前已有可用文档的测试不再提交加载提示。R5 的十万行窗口就绪中位时刻为 72.14 ms，文档提交中位数下降到 89.10 ms。R7 的十万行最慢一次达到 133.69 ms，其中窗口就绪时刻为 113.77 ms，文档已于 21.46 ms 就绪。R8 的十万行窗口就绪时刻中位数为 60.95 ms，读取 5.69 ms，索引 6.41 ms，后台于 12.68 ms 就绪，首次绘制耗时 2.04 ms。不同轮次存在窗口初始化波动，不能把全部变化归因于扫描器。各时标存在并行重叠，不能直接相加。

### 首屏语义和后台扫描

- Tier 2 从头只扫描一次。约 128,000 字节后首次尝试发布已完成的块，此后约每 16,000,000 字节更新一次。窗口可能跳过已过时的中间版本。最后一次保留完整索引。R7 短行语料的首次画面使用约 32.13 MB 已扫描内容，全文共有 398,393 个展示块。
- 发布时使用同一会话的追加式临时文件。行、目录和引用各有独立的限长读取窗口。扫描器继续保留未结束段落、列表、表格、代码围栏和注释状态。额外保留一个已输出的块给尾部前瞻。扩展索引时沿用当前顶部行和像素偏移，进度细线显示在标签栏下方。后台索引时的 End、滚动条定位及搜索在完成后按完整范围处理。非零锚点恢复和外部重载等待完整索引。
- 可见内容存在未解析的引用或脚注时，暂缓提交该帧，下一版索引到达时作废相应布局。避免把缺少文末定义的排版计作有效首屏。若定义非常晚或引用无效，首屏可能要等到 EOF。旧代际结果被丢弃，读取前校验版本。等待期间不会把未结束的代码块内容复制到剪贴板。
- R7 对可独立校验的磁盘页先做一次 UTF-8 校验。R8 将快速路径限于纯 ASCII 页，减少混合文本切到多字节字符时的重复校验。跨页汉字仍经拼接校验。已在段落内、以英文字母开头的普通行可以跳过块起始识别，仍按原有规则更新行内样式和切片边界。对同一文档分别用 256,000 与 32,761 字节的扫描页生成增量和整文索引，反向逐条比较块、目录、引用记录及高度树。现有测试未证明任意嵌套均与整文 CommonMark 一致，特别是超长跨多个切片的链接、复杂列表与 HTML。

### 两份独立的 256 MB 混合语法文档

原有 256 MB 压测文档以大量短行为主。新增两份各 256,000,000 字节、3,159,100 个 LF 的文档，正文相同，包含表格、长围栏、中文、公式、图片、Mermaid、参考链接及脚注。唯一的定义段分别置于首个十万行单元后与全文末尾。[生成器测试](evidence/progressive/extra-gen.log)核对了移动定义段后正文一致，[清单](evidence/progressive/manifest.tsv)记录字节数、行数和校验值。每组独立运行 3 次。

| 首屏中位数 ms | [旧版](evidence/progressive/base-forward.log) | [R7](evidence/progressive/r7-forward.log) | [R8](evidence/progressive/r8-forward.log) | R8 最慢 |
|---|---:|---:|---:|---:|
| mixed-256，定义在前段 | 185.48 | 73.40 | 72.49 | 74.79 |
| late-256，定义仅在末尾 | 183.96 | 202.85 | 187.50 | 189.04 |

R8 在视口已等待引用、同版本索引只增加正文而没有新增定义时跳过重复排版。日志中的 partial=true 表示前段定义已经到达且全文尚在扫描。末尾定义场景三次均为 partial=false，完整 734,016 个块到位后才计时，比基线慢 3.54 ms。该组不具备首屏提前提交的条件。

## 内存和媒体

以下为 macOS getrusage 的最大 RSS，单位 MiB。空窗短测只画一帧，不能代替可见空闲采样。大文件列取 5 次中最大值。20 页签短测和 200 次切换长测分开报告。

| 轮次 | macOS 字节 | Windows 字节 | 空窗短测 | 十万行 | 256 MB | 20 页签短测 | 阅读器测试 |
|---|---:|---:|---:|---:|---:|---:|---:|
| 基线 | 11,553,856 | 14,249,472 | 80.19 | 130.69 | 106.16 | 130.00 | 29 |
| R4 | 11,587,184 | [14,283,264](evidence/progressive/r4-win.log) | 80.13 | 127.86 | 106.92 | 129.70 | [31](evidence/progressive/r4-test.log) |
| R5 | 11,587,040 | [14,279,168](evidence/progressive/r5-win.log) | 80.28 | 130.05 | 106.77 | 126.09 | [32](evidence/progressive/r5-test.log) |
| R6 | 11,702,352 | [14,421,504](evidence/progressive/r6-win.log) | 80.05 | 129.86 | 106.33 | 123.81 | [35](evidence/progressive/r6-test.log) |
| R7 | 11,702,336 | [14,422,528](evidence/progressive/r7-win.log) | 80.52 | 127.14 | 106.39 | 125.05 | [36](evidence/progressive/r7-test.log) |
| R8 | 11,702,400 | [14,411,264](evidence/progressive/r8-win.log) | 79.91 | 129.67 | 109.14 | 126.17 | [36](evidence/progressive/r8-test.log) |

### 配额的实现范围

- [索引](../src/index.rs)的常驻准入上限为 999,999 B。后台构建预留 480 KiB，至多两份在用或待取的快照各预留 240 KiB。R8 分页预留峰值为 983,040 B。256 MB 短行样本完整索引的容器容量为 144,856 B。窗口最多装 1,024 条记录，逆序先读短尾页也不会让下一次读取把容量翻倍。
- R8 短行日志每次记录一次 denied，附加混合文档每次 4–5 次。快照没有剩余配额时跳过中间版本，所有测试文件都完成了最终索引。denied 是全局拒绝总数，不逐项标记拒绝来源。窗口消息只保留最新结果，关闭或切换后的旧结果不会替换新版本。
- [媒体工作区](../src/media.rs)继续占用 24 MiB 瞬时总池中的 16 MiB，直到回包转交缓存。解码输出硬上限 6 MiB，单张输出 RGBA 与单个中间图层各 ≤3 MiB。解码直接写入预先检查并可失败申请的数组，按区域平均生成预乘透明度缩略图，避免额外的全尺寸 RGBA 副本。SVG 事先检查图层、标记裁剪位图和单通道掩码的合计空间，借用已分配的 PixmapMut。过滤器、嵌套裁剪和无法可靠估算的特效会回退。
- [分配跟踪](../src/budget.rs)对同步媒体作业的 Rust 分配做线程内累计。扩容按新容量全计，释放不扣回。阶段之间检查余量，超额拒绝新缓冲或放弃结果。media_max_requested 表示单次作业累计请求的最大值，和同一时刻的存活字节不同。R8 短测及附加对照中最大为 12,633,264 B，未观测到 media_overruns 或 media_rejected。小文件的空闲测量只覆盖当时视口。
- **还没有对任意输入建立完整硬上限**。显式像素数组在申请前执行限额，PNG 等还使用编解码器的内建限制。外部库内部的不可失败分配在成功后才能计数，单次 Mermaid 布局、TeX、SVG 解析或图片解码可能先超出预算，随后才触发检查。此机制也未逐笔覆盖系统堆、映射、其他线程、字体和 Markdown 解析器。未通过让全局分配器返回空指针来制造进程中止。预留量、Rust 堆和进程 RSS 三种数据互有重叠，不能相加或代替 WMI。

### 最终长测及回归

- [5 页签](evidence/progressive/r8-5.log)、[10 页签](evidence/progressive/r8-10.log)、[20 页签](evidence/progressive/r8-20.log)各切换 200 次，峰值 RSS 依次为 121.70、121.11、121.03 MiB。每次均等正文提交后再切换。未覆盖连续抢占加载、每个页签使用不同搜索词的组合。
- [十万行十轮往返](evidence/progressive/r8-scroll.log)共 20,001 帧，44.562 秒，帧工作耗时 P50、P95、P99、最大值为 2.221、2.309、2.369、2.943 ms。上一版 P95 为 2.513 ms。峰值 RSS 为 150.69 MiB，上一版为 150.63 MiB。Rust 请求存活峰值为 36.58 MiB，受控资源预留峰值 52.61 MiB。LRU 峰值 16,777,216 B，淘汰 14,442 次，末帧持有 4,555,727 B。该测试自动定位，不等同于真实输入下的 60 fps。
- [可见空闲采样](evidence/progressive/r8-idle.log)每项 32 秒，取末 10 个 ps RSS 样本最大值。[空窗](evidence/progressive/r8-idle-blank.tsv) 94.84 MiB，[小文档](evidence/progressive/r8-idle-small.tsv) 102.55 MiB，[十万行](evidence/progressive/r8-idle-mixed-01.tsv) 118.23 MiB。前三轮报告分别为 95.09、102.89、115.17 MiB。十万行空闲 RSS 增加约 3.06 MiB，仍需跟踪。
- [单线程](evidence/progressive/r8-test.log)和[16 线程调度](evidence/progressive/r8-parallel.log)均通过 36 个阅读器测试。六类 Mermaid 的 flowchart、sequenceDiagram、stateDiagram、classDiagram、pie、gantt 依次为 1.148、0.840、0.512、0.568、2.318、1.128 ms。六个 TeX 例子均生成非空位图。文档内实际成功数按 Mermaid、行内公式、块公式、图片为 6、2、1、1，回退 1、1、0、0。位图回归没有逐像素证明所有排版正确。
- 另测 PNG、JPEG、WebP 解码，16 位灰度、透明度平均、像素上限、算术溢出、配额多一个字节时的分配拒绝、扫描中取消和文件截断。上游 951 条样例属于渲染烟测。CommonMark 组可见文本相同 569/652，表格组 9/9，与前三轮相同。

## 复现

按 [README](../README.md) 先生成 20 份主语料及 --large 边界文件，确保目标目录 runs/forward 为空或不存在。macOS 在仓库根目录执行下列命令。普通测试不依赖本机私有路径，完整测试需要已下载的锁定版本 Rust 依赖源码。

```sh
. scripts/env.sh
cargo build --locked --release --offline
cargo test --locked --release --offline -- --include-ignored --test-threads=1 --nocapture
cargo test --manifest-path tools/Cargo.toml --locked --offline
cargo run --manifest-path tools/Cargo.toml --release --locked --offline -- runs/forward 0 --progressive
scripts/first-screen.sh
scripts/forward-refs.sh
scripts/stress-macos.sh
scripts/idle-macos.sh
scripts/windows.sh --offline
```
