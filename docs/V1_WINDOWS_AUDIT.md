# MoRead 1.0.0 · Windows x64 验收审查

审查日期：2026-12-20（Asia/Shanghai）。

对象：`ef892af Prepare MoRead 1.0.0 for Windows x64 acceptance`，提交中的
`dist/MoRead.exe`（14,811,648 B，SHA-256 `6e4e22c5bca1126df00cb5a9987d6fa580bce9630c5abe1f8c9728325fbdd987`）
及验收包内同一个 EXE。验收包 ZIP SHA-256 `48b5d8ea8c27aed2ac0ae98a4db82eb38707a40616d8cc488e891d1ccfb70e35`。
本轮没有修改仓库源码，也没有重新打包。本报告随后作为 1.0.0 的 Windows 发布依据提交；
完整历史验收契约与指南保留为长期质量目标。

## 结论

**当前构建不通过，不能直接发布 1.0.0 正式版；修复下面四项阻断并通过对应的 Windows 复测后，即可发布 1.0.0 正式版。**
这是 2026-12-20 确定的 1.0.0 发布门槛：本轮只把已复现的阻断问题作为发布前必须清零的项目；
其余非阻断问题、长时实机项和环境矩阵转为后续改进，不作为 1.0.0 的发布条件。

1. 提交自带的 `acceptance.ps1 -Full`（Windows PowerShell 5.1）退出码 **1**，`issues.txt` 有 **5** 项：
   `bench-late-256-1..5 internal startup threshold`。五次 `first_ms` 为 336.12、342.67、343.66、347.80、342.89 ms，全部超过 300 ms。
2. 真实输入仍存在阻断级画面停顿：快速反向 3/3 轮出现 **131.09 / 137.41 / 137.89 ms** 的外部可见更新间隔；滚动条拖动 3/3 轮有 **26–27** 个 >25 ms 间隔，最大 **56.69–63.02 ms**。旧版已知的首次换向 124.94 ms 间隔未被消除。
3. 分页大文件（>16,000,000 B）在文件变化后的活动页签重载会丢失阅读位置。实测前插 5,000 段后从 `ROW 125295` 跳到 `ROW 120054`。
4. 大文件（此例 139,562 B）中，跨行行内代码里的 `[^ghost]` 被误发现并编号，紧随代码段后的真实 `[^real]` 未被发现。小文件，同一 Markdown 正确。

另有非阻断问题、证据口径问题和未执行的长时/环境项，汇总在下文“后续改进项”，不阻断 1.0.0。

## 1. 阻断问题

### B1. `acceptance.ps1 -Full` 失败：late-256 首屏 5/5 超过 300 ms

- 结果目录：[results-20261220-095353-989-3208](evidence/v1-windows-audit/acceptance-full/)。`issues.txt` 只有这五行。
- `summary.csv` 的 `bench-late-256-*`：336.12 / 342.67 / 343.66 / 347.80 / 342.89 ms；中位 342.89 ms。其余五组 bench 的 `first_ms` 范围分别约为 32.17–41.73（blank）、35.04–36.47（small）、32.77–36.26（mixed-01）、32.20–36.93（bytes-256000000）、36.67–41.81（mixed-256）ms。
- 这不是仅内部分数：进程创建后约 256–276 ms 的外部屏幕截图仍是全白/尚无任何可读页面（[late-256 1](evidence/v1-windows-audit/startup/deadline-late-256-1.png)、[late-256 2](evidence/v1-windows-audit/startup/deadline-late-256-2.png)）；约 500 ms 时同一构建已经显示完整文档（[late-loaded.png](evidence/v1-windows-audit/startup/late-loaded.png)）。内部 `first_ms` 从应用初始化开始计，不包含进程创建，因此 336.12 ms 已足以判定外部也晚于 300 ms。
- 与“首屏引用或脚注未确认时等待后续索引”的设计一致：`late-256` 的引用/脚注定义在文末。但本轮未单独定位应改哪条等待路径；不能据此直接放宽 300 ms 门槛。
- 复现命令：在验收包目录用 Windows PowerShell 5.1 运行 `.\acceptance.ps1 -Full`；本次日志：[full-run-ps51.log](evidence/v1-windows-audit/logs/full-run-ps51.log)。默认模式（未包含 late-256）在 PowerShell 7.6.10 与 Windows PowerShell 5.1 都是退出码 0；Full 的其余自动项也通过。

### B2. 真实输入：快速反向仍有 ~131–138 ms 空洞，拖动转向有 ~56–63 ms 停顿

3 轮、每轮 4 组、每组 60 s；用 `run-real-input.ps1` 对 `dist/MoRead.exe` 和 1.0 生成的 `mixed-01.md`（11,837,491 B）发送真实 Win32 输入；外部 160 Hz 屏幕像素采样，区域 760×500，客户区 1280×800。输入为 125 次/秒 8 ms 定时滚轮（反向组每 250 ms 换向）、8 ms 步进拖动和随机点击。结果文件：[summary-v1-r1.csv](evidence/v1-windows-audit/real-input/summary-v1-r1.csv)、`v1-r2`、`v1-r3`；逐帧时间戳见同目录 `v1-r*-*.frames.csv`；汇总：[real-input-gaps.txt](evidence/v1-windows-audit/logs/real-input-gaps.txt)。

| 组 | 三轮最大外部可见更新间隔 | 其他 |
|---|---:|---|
| smooth | 20.88 / 16.01 / 18.84 ms | 各轮 7,500 输入事件，7,488–7,494 次可见更新；无 >25 ms 间隔 |
| reverse | **131.09 / 137.41 / 137.89 ms** | 每轮仅 1 个 >25 ms 间隔，都在测试启动约 0.69–0.70 s（首次快速换向后）；旧版 v0.1 为 124.94 ms @ 692.2 ms |
| drag | **62.67 / 63.02 / 56.69 ms** | 每轮 26/26/27 个 >25 ms 间隔；>50 ms 共 23/24/23 个，中位约 56.3 ms；约每 2.4 s 在拖动折返处重复 |
| random | 606.37 / 625.14 / 624.96 ms | 点击间隔 150–350 ms，间隔空闲是测试输入本身造成；三轮各 218 次可见更新、每轮约 438 次点击事件，无新增结论 |

快速反向的出现时刻和量级跨三轮重现（131.09 ms @ 692.36 ms；137.41 ms @ 698.64 ms；137.89 ms @ 704.61 ms），而同一轮 smooth 没有此类间隔，因此不能归因于采样器偶尔睡醒。拖动长间隔同样三轮稳定。它们违反“60 Hz 下每刷新周期一帧”“连续卡顿需定位”“如实记失败”的要求。旧文档也明确写着 124.9 ms 间隔仍未解释（`docs/WINDOWS_FIXES.md` §5–6、`docs/V1.md` 第 119 行）。本轮没有定位到代码根因，也没有独立 DWM 呈现时间戳；以上是外部屏幕更新观测，但已足以判失败。

### B3. 活动页签重载：分页大文件的位置恢复失效（M4-1）

输入为 20,750,000 B 的自建分页文档，250,000 段，每段唯一 `ROW NNNNNN`。启动两个页签，切回该页，滚动到 50%，截图显示 `ROW 125295`；Ctrl+Tab 切走保存状态，Ctrl+Tab 切回仍为 `ROW 125295`（[04-returned.png](evidence/v1-windows-audit/reload/04-returned.png)）。随后原子替换该文件、在开头前插 5,000 段；等待自动重载后的同一窗口显示 `ROW 120054` 起（[05-after-reload.png](evidence/v1-windows-audit/reload/05-after-reload.png)），不是原阅读位置附近。`01-loaded` 到 `05` 的整套截图在 [reload](evidence/v1-windows-audit/reload/) 目录。

期望：按 `docs/V1.md` 第 20 行，在前插后应在旧锚点附近最多 256,000 字节内匹配 160/32 字节样本并回到同一段附近。实际后退约 5,241 行，符合“样本为空后直接退回旧字节偏移”的表现。

根因位置：

- `src/main.rs:106–121` 的 `Reader::save()` 在 `Msg::Changed` 到来（`src/main.rs:968–988`，随后 `self.r.save()` 在 983）后读取旧 `doc.src` 的 160 字节样本；文件已被替换时 `src/paint.rs` 的 `checked()` 失败，`unwrap_or_default()` 把 `t.sample` 清空。
- `src/main.rs:123–142` 的 `restore_document()` 因样本为空跳过模糊匹配，只使用旧绝对字节偏移。
- 该路径只会在 Tier 2/分页 `Source` 上触发；小型内存源不走这个读取。现有 `distinct_tab_positions_queries_and_changed_text` 测试直接用小型临时文件调用 `restore_document`，没有覆盖活动分页重载，所以全量自动项未发现。
- 复现使用本轮在本机 `runs/win-validation` 中编写、未提交的临时脚本；步骤与输入见本节。

建议修复时保留变更前的有效上下文样本（或给分页源提供不经过“新文件戳校验”的旧样本读取），不要用失败读取覆盖有效样本，并新增一个 Tier 2 真文件的“前插后活动重载”回归测试。修复后继续核对截断、后台更新和删除恢复。

### B4. 流式大文件：跨行代码段后的脚注错号，真实引用丢失（M2-1）

复现文件：[footnote-code-large.md](evidence/v1-windows-audit/footnote-code-large.md)，139,562 B：

```markdown
`[^ghost]
close` [^real]

[^ghost]: G
[^real]: R

---
...
```

实际（[footnote-code-large.png](evidence/v1-windows-audit/footnote-code-large.png)）：代码段内容本身正确显示为 `` `[^ghost] close` ``，但代码里的 ghost 被当作脚注并让定义显示为 `1. G`；紧接代码后的 `[^real]` 仍为普通文字，定义仍为 `[^real] R`。期望 ghost 留在代码中、real 显示为编号 1 并定义成 `1. R`。相同输入的小文件（[footnote-code-small.png](evidence/v1-windows-audit/footnote-code-small.png)，非流式）显示正确，所以不是 Markdown 文本本身或小文件路径的问题。

根因位置：`src/structure.rs:383–386` 在调用 `Notes::references`（旧脚注模式，`src/notes.rs:75–84`）时使用**当前行之前**的 `inline >> 6` 反引号状态，之后才在 `src/structure.rs:403` 用 `delimiters(inline, line)` 更新。跨行代码段第一行使后一行被门禁跳过，而第一行中的 ghost 已被旧模式发现。上一版只测试了 `[` 与 `^` 跨页，没有覆盖跨行代码围栏状态。建议让脚注候选扫描使用与行内解析一致的最新状态，并加一个 >100 KB 的回归用例。

## 2. 非阻断问题（后续改进，不阻断 1.0.0）

### L1. GFM 自动链接在 Markdown 实体或强调处断开

[gfm-links-crop.png](evidence/v1-windows-audit/gfm-links-crop.png)（输入 [gfm-links.md](evidence/v1-windows-audit/gfm-links.md)）显示：

- `https://example.com/foo&amp;bar` 只给 `https://example.com/foo` 加了链接下划线，`&bar` 为普通文字；点击复制得到的也只是前缀。
- `https://example.com/foo*bar*baz` 只有前缀成为链接，`bar` 被 Markdown 解析成斜体，后半段不链接。
- `http://localhost`、`https://foo` 以及引号后的 URL 会被识别；与严格 GFM 边界不完全一致。

`docs/V1.md` 第 61 行已声明没有实现完整的 markdown-it 网址规范化与插件语义，官方 GFM 11 条 autolink 和 1 条 tagfilter 的硬断言仍通过；因此按当前合同这属于**已声明的功能边界，不是新增阻断项**。它是实际可用性问题（带实体的查询串等常见输入只复制半截），下一轮如果改动 `src/gfm.rs` 的文本事件路径，可一并覆盖。

### L2. Ctrl+C 复制顶部围栏代码块不完整；代码块“复制”按钮正确

在 [ui-functional.md](evidence/v1-windows-audit/ui-functional.md) 首块是围栏代码块。Ctrl+C 把打开围栏（三个反引号加 text）、`COPY-THIS-EXACTLY-12345` 和一个换行复制出来，但不含结束围栏，也不含后续代码行。代码块右上角“复制”按钮则逐字得到 `COPY-THIS-EXACTLY-12345\n`，外部 Markdown 链接复制得到完整 `https://example.org/functional`。证据：[copy-test-run.log](evidence/v1-windows-audit/logs/copy-test-run.log) 与 [ui-functional-run.log](evidence/v1-windows-audit/logs/ui-functional-run.log)。

`README.md:69` 写“复制顶部内容块的原文”，`docs/V1.md:12` 写“Ctrl+C 复制顶部内容块的源码”；对一个围栏代码块而言现在既不是完整代码内容，也不是完整源码块。按 `src/main.rs:892–898` 它只取 `block(self.first).len` 的首行片段。属于低/中优先级行为与文案不一致；`M2-3 的代码复制逐字比对`由专门的“复制”按钮通过。建议明确快捷键语义或修正。

### L3. “脚注上标”的说法比实现更强

`docs/V1.md:15` 与验收页把脚注引用称为“上标”。`src/layout.rs:395–412` 只把字号缩为 3/4（最小 8），没有提升基线；截图中的引用编号是较小的同基线数字。功能性的编号/往返链接测试通过，故这是文案/视觉措辞问题，不是编号正确性问题。若要求真正的上标，需要增加 y 偏移。

## 3. 测试与证据口径问题（后续改进；不是运行缺陷，但会影响“已通过”的含义）

1. **行内空白没有完全保留。** `src/layout/corpus/equiv.rs:138–147` 丢弃“含换行且 trim 后为空”的文本事件，不论它是否位于行内标签之间。因此 `tokens("<em>a</em>\n<em>b</em>")` 与 `tokens("<em>a</em><em>b</em>")` 相等，与 `docs/V1.md:44` 的“保留……行内空白”相反，可能漏报换行/间距回归。未定位到当前统计中已经误判的具体样例。
2. **markdown-it 的解析配置与文档不一致。** `src/layout/corpus.rs:103–127` 的 fallback 对除 `commonmark_extras` 之外的 markdown-it 套件全部打开 smart punctuation、tables、strikethrough；`docs/V1.md:61` 说“智能引号仅用于相应测试配置”。linkify/normalize/strikethrough/tables 的诊断数字因此不是各自规范的独立 profile，不能用于证明产品差异全部归因于产品代码。
3. **“结构”数字不是阅读器结构。** `src/layout/corpus.rs:144–146, 248–249` 用独立的 pulldown HTML 序列化器 `profiled_html()` 计算结构相等；真实阅读器取到的只有字形字符与链接目标（`221–226` 行）。所以“分规范标签与属性匹配 1,479”只能当作独立解析器/诊断统计，不能证明阅读器真的绘制了标签层次、样式、列表或表格结构；改动阅读器样式而字形不变时该数字不会变化。`正文取真实阅读器布局` 这一条仍然成立，但只比较字符，不含字重/颜色/字号属性。
4. 自动断言里 CommonMark 结构数量 652 与 GFM 的 11 autolink + 1 tagfilter 是硬断言；其他结构/正文计数是诊断值，不是全部硬通过项。本轮没有发现这些诊断值被单独拿来作发布承诺，但报告中应写清楚。

## 4. 本轮通过 / 已覆盖的事项

- **构建与静态检查**：本地 x64 静态 CRT Release 构建成功（14,817,792 B，SHA-256 `ff53e8...`，[v1-build.log](evidence/v1-windows-audit/logs/v1-build.log)）。对 `dist/MoRead.exe` 的独立 PE 解析显示 64 位、16 个数据目录、无延迟导入；普通导入为 KERNEL32、bcryptprimitives、user32、gdi32、shell32、advapi32、ole32、ntdll、api-ms-win-core-synch-l1-2-0、dwmapi、imm32、uxtheme — 均为系统组件，无 VCRUNTIME/UCRT，也无网络 API。
- **测试**：默认测试 56 passed、11 ignored；显式运行 ignored 11/11 passed，共 67/67（[v1-default-tests.log](evidence/v1-windows-audit/logs/v1-default-tests.log)、[v1-ignored-tests.log](evidence/v1-windows-audit/logs/v1-ignored-tests.log)）。macOS 侧多一个 macOS-only 测试，所以 68 与 Windows 67 的差异不是缺失。官方语料：216 文档、21,992 块次、out_of_bounds=0；分组诊断与 V1 表一致（结构 1479/1559、正文 1490/1559；[local-corpus-official.log](evidence/v1-windows-audit/logs/local-corpus-official.log)）。
- **验收包**：`-VerifyOnly` 在 PowerShell 7.6.10 和 Windows PowerShell 5.1 都通过；包内/独立 EXE 哈希一致。
- **默认自动验收**：PowerShell 7.6.10 与 5.1 均退出码 0、无 issues（[default-run.log](evidence/v1-windows-audit/logs/default-run.log)、[default-run-ps51.log](evidence/v1-windows-audit/logs/default-run-ps51.log)）。**Full 只通过到除 late-256 外的项目**：其余 bench、空窗/小文件/十万行/256 MB 三轮 WMI 空闲、5/10/20 页签各 200 次（每轮 201 帧）和 20,001 帧滚动均无 issues；各轮 stress denied=0；p95 最大约 0.88 ms（滚动）、2.79 ms（页签），p99 最大约 1.19 ms（滚动）、2.98 ms（页签），最大单帧 5.73 ms。三轮空闲 PWS 峰值：blank 6.41–6.48 MB、small 7.12–7.17 MB、mixed-01 19.46–19.52 MB、bytes-256M 7.27–7.34 MB。
- **外部启动**：对 blank / small / mixed-01 / bytes-256M / late-256 各 5 次外部单调计时（[startup-timing-window.csv](evidence/v1-windows-audit/logs/startup-timing-window.csv)）：窗口可见 31.42–38.98 ms、主窗口 WM_NULL 应答 47.14–58.26 ms，全部 <100 ms。250 ms 外部屏幕截图显示 small、mixed-01、mixed-256、bytes-256M 已经可读（[startup-deadline](evidence/v1-windows-audit/startup/)），late-256 在 256–276 ms 仍为空白。没有 DWM 呈现时间戳，不能把窗口应答当作首屏可读；此处与内部 `first_ms` 对照使用。
- **UI 冒烟**（[ui-functional](evidence/v1-windows-audit/ui-functional/)）：Ctrl+F 查询、1/5 计数、Enter 下一处、Esc 关闭、Ctrl+加号两次放大、Ctrl+0 复位、主题三态循环、Ctrl+B 大纲开关、Ctrl+W 关闭唯一页签后回到欢迎页、链接复制、代码复制按钮，均正常。Ctrl+C 代码块问题见 L2。
- **文件对话框/拖放**：Ctrl+O 原生对话框用 UI Automation 操作，单位置路径带空格成功打开；文件名框输入两个带引号路径的原生多选成功（[file-dialog](evidence/v1-windows-audit/file-dialog/)）。从 Explorer 以真实鼠标拖 `drag-drop-test.md` 到窗口后加载成功（[drag-drop](evidence/v1-windows-audit/drag-drop/)）。同文件不同大小写路径作为两参数启动只保留一个页签；带空格、中文、emoji 文件名、574 字符长路径、多个文件参数均可打开。emoji 文件名在页签里显示缺字方框，属于 V1 已列字库缺字限制。
- **边界与降级**：用 1.0 Full 语料逐个打开 `bytes-15999999/16000000/16000001/255999999/256000000/256000001.md`、`huge.md`、`boundary.md`、`unsafe.md`，全部能稳定显示（[tests/boundary](evidence/v1-windows-audit/boundary/)）。`bytes-256000001` 显示黄色“文件超过 256 MB，已启用分页文本预览”，源码按纯文本显示且无崩溃；小于等于 256 MB 的边界文件保留 Markdown 渲染。`unsafe.md` 的图片全部回退为“图片不可用”。空文件、无效 UTF-8、不存在路径、目录参数分别给出空白/“文件不是有效的 UTF-8”/系统找不到文件/拒绝访问，不崩溃（[tests/file-cases](evidence/v1-windows-audit/file-cases/)）。
- **阅读器布局与文本**：100k 行文档搜索 `01-003419` 落到第 03419 节，引用内列表、任务复选框、引用后列表和脚注背景显示正常，无重叠；快速拖动后视图回到顶部也未发现残影（[mixed-search](evidence/v1-windows-audit/mixed-search/)）。中文查找 `中文混排` 显示 1/77364，可到 2/77364；搜索前后和匹配高亮正常。这覆盖了 03419 旧问题的渲染回归与搜索定位，但不是逐像素与原 R13 帧的比较。
- **Mermaid/公式**（[small-mermaid](evidence/v1-windows-audit/small-mermaid/)）：在 150% 下滚动查看了 `small.md` 的 flowchart、sequence、state、class、pie、gantt 六类图与中文标签（含 `阅读分布` 饼图），有正常图形；`unknownDiagram` 显示“无法绘制，显示源码”和源码；`\unsupported{X}` 保留字面；`<script>` 不执行。上一屏的行内/块级公式与本地棋盘图片可见。没有对复杂语法、节点边界/重叠做逐项几何检查。
- **分辨率/缩放**：同一份 `tools/acceptance.md` 在 Windows 显示缩放 150% 下设置客户区 1280×800（已有）、1920×1080、2560×1440、3840×2160，均能排版/截屏（[scaling](evidence/v1-windows-audit/scaling/)）。3840×2160 时窗口外框在 3840×2160 屏幕上向右/下分别超出 11/45 px，不能算“整窗完全在屏内可见”的 4K 复核；另 100/125/200% 与跨屏未执行。
- **离线/只读/临时索引**（[offline-temp-test.log](evidence/v1-windows-audit/logs/offline-temp-test.log)）：对 16,000,001 B 文件运行 3 秒并持续查：`Win32_Process` 无子进程；`Get-NetTCPConnection`/`Get-NetUDPEndpoint` 无连接；加载的模块无 ws2_32/winhttp/wininet 等网络 DLL（静态导入亦无）；进程退出后 `%TEMP%` 从运行中的 `.tmpaPCTnB`、`.tmpyBl4CK` 两个文件清空；源文档 SHA-256、大小、mtime 前后完全一致。未单独断开整机网络，但进程没有网络导入/加载/连接，离线能力结论不受影响。

## 5. 后续改进项（不阻断 1.0.0）

下列环境项、长时实机项和仅在其它环境成立的检查没有在本轮执行。它们不计为通过，也不作为
1.0.0 的发布门槛，转为后续改进与长期验收目标。

- **5 次冷机首次启动**：当前系统自 2026-12-13 启动，已运行约 167 小时，不是冷机；本轮只有预热 5 次的窗口/应答与 250 ms 外部截图。冷机首启不通过本轮任何样本推定。
- **Windows 10、干净 Windows 11、无 VC++ Runtime 的干净机器**：均未执行。当前只有 Windows 11 专业版 10.0.26200 x64（当前机），PE 静态 CRT/仅系统导入通过，但不能替代干净目标机实机安装/启动。
- **100%/125%/200% 缩放与跨屏/多显示器**：未执行。需改变系统缩放并重新登录/多显示器；当前单屏 150%，只在 150% 下测了上述客户区尺寸（包括 3840×2160 的越界窗口注意项）。
- **完整 10 轮往返的第 2–3 vs 9–10 轮内存平台、10/50/90/100% 位置内存曲线**：本轮没有独立采样。Full 的 3 轮 20,001 帧滚动（14.7 s 一轮，WMI 约每秒 1 次）提供帧工作耗时与峰值，但不是该合同项，不能当作通过。连续 60 秒真实输入也主要覆盖输入路径，不替代 10 轮平台。
- **20 页签各设不同搜索词/位置并检查前后各 20 次稳定中位数、关闭取消/重新打开、≤1 px 恢复偏差**：Windows 1.0 本轮未做完整实机版本；Full 只有同构 20 页签快速/等加载切换压测（每轮 201 帧）和内部状态测试。已确认 2 页签切换、保存/回翻、跨页搜索、中英文查询，但不等价于该项。
- **DWM/PresentMon 呈现时间戳**：之前尝试无法跟踪本应用的 GDI/softbuffer 呈现，本轮未取得独立 DWM 帧时间戳；外部 160 Hz 屏幕像素采样和窗口应答用于真实输入/启动判断。
- **整机断网**：未执行；用 PE 导入、已加载模块、进程/连接观察和临时文件/只读检查代替。应用层离线结论为通过，字面“禁用整机网络”环境项未单独做。
- **任务栏/Alt+Tab 图标与 1.0 的 10 档图标**：本轮没有重做这些视觉检查；已有 R13 图标和 V1 资源检查记录不等同于本轮 1.0 的完整复核。1.0 的标题栏/窗口图标在截图中可见。

## 6. 阻断修复与发布判定

1. 修 late-256 首屏等待（不要仅改阈值）；复跑 `acceptance.ps1 -Full` 直到 exit 0，并保留 Full 的 issues/summary。
2. 修真实反向和拖动转向的长更新间隔；用外部 160 Hz 屏幕采样复测，成功标准按 60 Hz 连续呈现，不只看平均 `change_hz`。
3. 修活动分页重载的上下文样本保存/恢复，新增盘上 >16 MB 的真文件回归。
4. 修流式脚注反引号状态使用顺序，新增 >100 KB 跨行代码 + 脚注回归。

**这四项阻断修复并通过对应的 Windows 复测后，即可发布 1.0.0 正式版。** 第 5 节的
冷机、干净环境、其它缩放/跨屏、10 轮内存平台、页签长期状态恢复和完整断网等，以及
GFM 实体/强调链接、Ctrl+C 围栏代码块语义、上标文案和测试证据口径问题，均为后续改进项，
不阻断 1.0.0。完整 [验收契约](ACCEPTANCE.md) 与历史清单保留为长期质量目标。

## 7. 证据入口

- 完整自动验收原始输出（Full，含 issues/summary/idle/stress）：[acceptance-full](evidence/v1-windows-audit/acceptance-full/)；默认模式与 Full 日志及外部启动计时：[logs](evidence/v1-windows-audit/logs/)。
- 三轮真实输入统计与轨迹：[real-input-gaps.txt](evidence/v1-windows-audit/logs/real-input-gaps.txt)、[real-input](evidence/v1-windows-audit/real-input/)（3 份 summary 和 12 份 frames）。
- 阻断反例：[脚注大文件](evidence/v1-windows-audit/footnote-code-large.png)、[重载前](evidence/v1-windows-audit/reload/04-returned.png)与[重载后](evidence/v1-windows-audit/reload/05-after-reload.png)、[GFM 实体链接](evidence/v1-windows-audit/gfm-links-crop.png)、[late-256 首屏 250 ms 仍空白](evidence/v1-windows-audit/startup/deadline-late-256-1.png)。
- 其它实机截图：[UI 冒烟](evidence/v1-windows-audit/ui-functional/)、[文件对话框](evidence/v1-windows-audit/file-dialog/)、[拖放](evidence/v1-windows-audit/drag-drop/)、[边界文件](evidence/v1-windows-audit/boundary/)、[客户区尺寸](evidence/v1-windows-audit/scaling/)、[Mermaid](evidence/v1-windows-audit/small-mermaid/)、[03419 与中文查找](evidence/v1-windows-audit/mixed-search/)、[异常文件](evidence/v1-windows-audit/file-cases/)。
- 本轮新增的临时测试脚本保留在本机 `runs/win-validation`，未提交；仓库自带自动验收脚本 [acceptance.ps1](../scripts/acceptance.ps1)、[measure.ps1](../scripts/measure.ps1) 与生成器仍在 `scripts/`、`tools/`。报告中的输入、参数和判据可供复现。
