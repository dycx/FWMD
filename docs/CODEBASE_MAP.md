# MoRead 代码与工具速查地图（按需查阅）

本文件用于替代“通读大文件 / 盲搜仓库”。涉及代码定位时，先查本表定位行号或符号，再只读目标片段。

## 1. 全仓模块一览

| 路径 | 约行数 | 职责 |
|---|---:|---|
| `src/main.rs` | ~2270 | 窗口事件循环、多页签状态、快捷键、滚动/拖动、点击路由、CLI 基准模式与集成测试 |
| `src/layout.rs` | ~2247 | Markdown 区块与行内排版（`Flow`）、行缓存构建（`row`）、绘制（`paint`）与回归测试 |
| `src/layout/selection.rs` | ~398 | 光标定位（`Caret`）、拖选/滚轮扩选状态（`Selection`）与可见文本提取 |
| `src/layout/corpus.rs` | ~379 | 外部 CommonMark/GFM 规范集与本地语料一致性测试框架（含 `corpus/equiv.rs` ~169 行） |
| `src/structure.rs` | ~720 | 流式 Markdown 结构扫描器（段落/围栏/列表/表格/注释/标题/引用定义/锚点） |
| `src/media.rs` | ~660 | 按需单线程媒体工作者：Mermaid/LaTeX/PNG/JPEG/WebP 渲染、像素限额与相对路径安全校验 |
| `src/index.rs` | ~604 | 16 字节 `Block` 记录、可溢写 `Records`、Fenwick 高度 `Tree`、`Doc` 增量发布与定位 |
| `src/paint.rs` | ~524 | 共享 LRU `Cache`、系统字体 `Faces`/`Fonts`、HarfRust 塑形、Swash 字形掩码、softbuffer `Canvas` |
| `src/ui.rs` | ~386 | 顶部工具/页签条（`Strip`）、按钮命中（`Action`）、矢量符号绘制与欢迎页 |
| `src/platform.rs` | ~371 | Windows/macOS 系统适配：主题、DPI、剪贴板、`web_url`/`open_web`、字体查找、`Watch` 文件监视 |
| `src/html.rs` | ~341 | 安全 HTML 子集解析：`Styles`、`Families`、`filtered`（tagfilter）、`href`/`alt`/锚点投影 |
| `src/budget.rs` | ~275 | 全局跨代内存准入池（`Pool`/`Lease`）、帧缓冲核算与媒体同步分配追踪（`JobBudget`） |
| `src/gfm.rs` | ~269 | 纯文本节点上的 GFM 裸网址/邮箱自动链接扫描（`links`） |
| `src/ahead.rs` | ~231 | 文末定义区保守前瞻（`Footer`），加速首屏引用解析同时不越权替代顺序扫描 |
| `src/source.rs` | ~229 | 三档只读文件源（`Stamp` / `Source`：`≤16 MB`、`16–256 MB`、`>256 MB`）与 64 KiB 分页读 |
| `src/family.rs` | ~210 | 内置字体目录、中英文别名解析（`named`）与 `(family, style) -> id` 稳定映射 |
| `src/notes.rs` | ~140 | 脚注编号叠层（按首次引用编号，上限 512 项 / 8 KiB 标签 / 24 KiB 总计） |
| `src/search.rs` | ~138 | 后台 UTF-8 精确查找（`find`/`Hits`），全量计数 + 32,768 偏移热窗口 |
| `src/icon.rs` | ~108 | 程序内与 Windows ICO 共用的纯 Rust 矢量书本图标光栅化（`raster`） |
| `build.rs` | ~118 | Windows 目标生成 `.res`：嵌入 `MoRead.manifest`、`VERSIONINFO`、多尺寸 ICO 与许可文本 |
| `tools/src/main.rs` | ~351 | 离线确定性测试语料生成器（`corpus` / `--large` / `--progressive` / `--verify`） |
| `tools/icon.rs` | ~50 | 调用 `src/icon.rs` 重新生成 `assets/MoRead.ico` 的独立小工具 |

## 2. 两大核心文件内部地图（先查再切片读取）

> 行号随增量修改会轻微漂移；优先用 `rg -n "<符号>" src/<file>` 精确定位。

### `src/main.rs`
- **状态与数据结构**（约 L41–L113）：`Tab`、`Reader`、`Reader::default`、`track_progress`
- **阅读器状态与主绘制**（约 L114–L491）：`Reader::save`、`restore_document`、`reset`、`draw`（含大纲、顶栏、正文、选区/链接收集、增量滚动复用）
- **跨线程交接与节流**（约 L494–L551）：`Timing`、`Mailbox`（丢弃旧代际）、`Msg`、`Motion`
- **应用状态与核心操作**（约 L552–L1080）：`App::new`、`adopt`、`watch`、`activate`、`open`、`close`、`drag`、`zoom`、搜索相关（`start_search`/`query`/`insert`/`go`/`dismiss`）、链接跳转/复制（`target`/`follow`）、键盘快捷键（`key`）
- **Winit 事件分发与帧收尾**（约 L1081–L1694）：`about_to_wait`、`resumed`、`user_event`、`window_event`（鼠标按下/拖动/释放、滚轮、缩放、拖拽文件、重绘）、`after_frame`（含基准统计）
- **程序入口与 CLI 参数**（约 L1696–L1749）：`sample`、`main`（解析 `--idle-probe` / `--stress` / `--bench`）
- **内联测试**（约 L1752–L2270）：`mod checks`、`mod stress_tests`（含 `#[ignore]`）、`mod more`、`mailbox_coalesces_and_discards_stale_generations`

### `src/layout.rs`
- **数据结构**（约 L1–L80）：`pub mod selection`、`OPTIONS`、`Mark`、`Slot`、`QuoteBand`、`Row`、`Flow<'a>`
- **行内与块级排版器 `impl Flow`**（约 L81–L874）：`media`、`wrap`、`text`、`code`、`link_regions`、`html_anchor`、`raw_html`、`list_marker`、`note`、`markdown`、`cell`、`markdown_part`
- **表格与单块布局入口**（约 L875–L1184）：`cells`、`pad`、`pub fn row`、`Row::has_media`、`Row::offset`
- **块绘制器**（约 L1185–L1375）：`pub fn paint`（先底色、再搜索高亮与选区、再文字字形）
- **内联测试与规范集**（约 L1378–L2247）：`mod corpus`、`mod regressions`（30+ 回归测试；末尾 `upstream` 为 `#[ignore]`）

## 3. 全局内存准入池（`src/budget.rs`）

总硬上限 `LIMIT = 88 MiB`（另加 `4 * W * H` 物理像素帧缓冲）：

| 池名 | 上限 | 用途 |
|---|---:|---|
| `SOURCE` | `32 MiB` | 原文（含重载双份瞬时） |
| `INDEX` | `12 MiB` | Tier 1 常规索引 |
| `PAGED_INDEX` | `999,999 B` | Tier 2 分页常驻索引 |
| `CACHE` | `16 MiB` | 跨页签共享 LRU（含 `PAGES` 子集 `4 MiB`） |
| `SEARCH` / `QUEUES` / `DRAW` | 各 `1 MiB` | 搜索热窗口 / 队列与页签 / 绘制工作区 |
| `WORK` | `24 MiB` | 解析与媒体瞬时工作区（其中 `MEDIA_LIMIT = 16 MiB`） |

## 4. 定向测试命令速查

```sh
# 必要时先加载工作区工具链
. scripts/env.sh

# 秒级定向测试（按改动模块任选）
cargo test --locked layout::regressions::
cargo test --locked layout::selection::
cargo test --locked media::tests::
cargo test --locked platform::
cargo test --locked index::
cargo test --locked budget::
cargo test --locked gfm::
cargo test --locked notes::
cargo test --locked icon::
cargo test --locked checks::
cargo test --locked more::

# 完整默认回归（不含 #[ignore] 的大语料/外部规范集测试）
cargo test --locked -- --test-threads=1

# 语料生成器测试
cargo test --manifest-path tools/Cargo.toml --locked
```

> `#[ignore]` 测试（仅在明确验证大语料、外部 `MOREAD_MMD` 或截图回归时加 `-- --include-ignored`）：`main::checks::snapshot`、`main::stress_tests::*`、`layout::regressions::upstream`、`layout::corpus::local_corpus` 等。

## 5. 脚本与 CI 速查

| 路径 | 用途 |
|---|---|
| `scripts/env.sh` | 启用 `.toolchain/` 内的 Rust / LLVM / `xwin` 路径 |
| `scripts/windows.sh --offline` | macOS 交叉编译 Windows x64 静态 CRT EXE 并校验 PE 导入表，输出至 `dist/preview/<ver>/MoRead.exe` |
| `scripts/package-windows.sh --offline` | 构建阅读器与语料工具、校验 PE 并打包 `MoRead-v<ver>-Windows-x64-checks.zip` 及 `SHA256SUMS.txt` |
| `scripts/notices.sh` | Windows 依赖变更后更新 `licenses/Windows-dependencies.txt` |
| `scripts/bench.sh` / `first-screen.sh` / `forward-refs.sh` | macOS GUI 首屏与前向引用基准（依赖 `corpus/` 或 `runs/forward`） |
| `scripts/idle-macos.sh` / `stress-macos.sh` | macOS 空闲 RSS/footprint 与 20,001 帧滚动/多页签压测 |
| `scripts/check-corpus.sh <mmd_dir>` | 运行可选的外部 CommonMark/GFM 规范集对照 |
| `scripts/acceptance.ps1` / `measure.ps1` | Windows 离线验收脚本与外部 WMI 内存采样器（会打入验收包） |
| `scripts/check-selection.ps1` / `check-window.ps1` / `compare-preview.ps1` / `turns.ps1` | 专用隔离 Windows 桌面（GitHub Actions hosted runner）交互/性能自动化脚本 |
| `.github/workflows/windows-selection.yml` | 手动触发的 Windows 1.1.x 原生回归 + 选区/外链桌面交互 + 性能对比工作流 |
| `.github/workflows/windows-v1.yml` | 手动触发的 Windows 1.0 全量验收工作流 |

## 6. 预览版 / 正式版发布同步清单（仅发版时执行）

1. 同步版本号：`Cargo.toml`（`version = "X.Y.Z"`）与 `MoRead.manifest`（`version="X.Y.Z.0"`），否则 `build.rs` 断言失败。
2. 如改动 Windows 依赖：运行 `scripts/notices.sh`；如改动 `src/icon.rs`：重编 `tools/icon.rs` 更新 `assets/MoRead.ico` 并跑 `cargo test --release --locked icon_frames_match_app`。
3. 如涉及新复测样本：维护 `tests/*.md` 与 `scripts/package-windows.sh` 中的打包列表，并同步 `docs/WINDOWS_ACCEPTANCE.md`、`README.md` 与 `.github/workflows/windows-selection.yml` 路径。
4. 离线构建与校验：`scripts/package-windows.sh --offline` 后在 `dist/preview/<ver>/` 执行 `shasum -a 256 -c SHA256SUMS.txt`。
