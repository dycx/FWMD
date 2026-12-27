# AGENTS.md — MoRead (墨阅) 开发与排错规范

MoRead（墨阅）是一款用 Rust 2024 编写的 Windows x64 单文件、离线、只读 Markdown 阅读器（当前 `Cargo.toml` 版本 `1.1.2`；日常在 macOS arm64 开发与单元测试，Windows x64 交叉编译并在 Windows 上验收）。

## 1. 省额度铁律（增量开发与定位问题必守）

1. **禁止全仓盲扫**：不要执行 `find .`、`ls -R`、`tree` 或无路径限制的全仓 `rg`。定位代码时一律将搜索范围限定在 `src/`（涉及工具或脚本时再加 `tools/`、`scripts/`）。
2. **严禁扫描高噪声/大目录**：
   - `docs/evidence/`（1,250+ 份历史实测日志、CSV、TSV、PNG，~19 MiB）
   - `runs/`（本地运行产物，~3.3 GB）与 `corpus/`（大文件测试语料，~1.2 GB）
   - `dist/`（已构建 EXE/ZIP，~80 MB）、`vendor/`（vendored Mermaid 源码）、`licenses/`、`assets/`、`target/`、`.toolchain/`、`Cargo.lock`、`test_md.zip`
   - 根目录 `.ignore` 已对 `rg`/`fd` 屏蔽上述路径；除非任务明确要求，不要传 `--no-ignore` 或进入遍历。
3. **不要预读 `docs/` 历史文档**：`docs/` 中 17 份文档大多是历史版本审计、调优与发版记录。默认直接看 `src/`；只有在修改特定契约、构建流程或对应特性时，再按 `docs/AGENTS.md` 的分级按需读取单份文档。
4. **大文件按需切片阅读**：`src/main.rs`（~2270 行）和 `src/layout.rs`（~2247 行）包含核心逻辑与尾部大量内联测试。**禁止整文件从头通读**；先 `rg -n` 定位函数/结构体，再仅读取目标上下文（±60–100 行）。需要内部段落导航时，查看 `docs/CODEBASE_MAP.md`。
5. **最小化验证开销**：常规改动只运行定向 `cargo test --locked <filter>`；不要在每次小改后跑 `--release`、`--include-ignored`、生成 `corpus/`、执行 GUI 压测脚本或 Windows 打包，除非任务涉及性能/大文件边界/Windows 打包或用户明确要求。

## 2. 问题定位与增量开发路由表

收到需求或 Bug 后，直接按表切入对应文件，不要先读无关模块或文档：

| 现象 / 改动领域 | 首选文件 | 关键符号 / 定位点 |
|---|---|---|
| 窗口生命周期、多页签、快捷键、滚动、拖选交互、重载、命令行参数（`--bench`/`--stress`/`--idle-probe`） | `src/main.rs` | `Tab`, `Reader::draw`, `Mailbox`, `App`, `ApplicationHandler`, `main` |
| Markdown 块级/行内排版、引用、列表、表格、代码块、行内代码底色与绘制顺序、命中区域 | `src/layout.rs` | `Flow`, `row`, `Row`, `paint`（测试在 `mod regressions`） |
| 文本拖选、按住左键滚轮扩选、`Ctrl+C` 复制可见文字与限额 | `src/layout/selection.rs` | `Caret`, `Selection` |
| HTML 子集投影、`<span style>`/`<font face>`、`<a href>`、`tagfilter` | `src/html.rs` | `inline`, `Styles`, `Families`, `filtered`, `href` |
| GFM 裸网址 / 邮箱自动链接识别 | `src/gfm.rs` | `links` |
| 字体目录、字体名/中文别名映射、粗斜体变体 ID | `src/family.rs` | `named`, `id`, `native` |
| HarfRust 塑形、Swash 字形掩码、缺字回退、共享 LRU 缓存、softbuffer 绘制 | `src/paint.rs` | `Cache`, `Faces`, `Fonts`, `Canvas` |
| 顶部栏、页签条、大纲栏 UI、矢量图标与欢迎页 | `src/ui.rs`, `src/icon.rs` | `Strip`, `Action`, `Icon`, `raster` |
| 文件分档读取（Tier 1/2/3）、文件身份校验 | `src/source.rs` | `Stamp`, `Source`, `PAGE` |
| 流式结构扫描、增量快照、溢写索引、高度树、文末定义前瞻 | `src/structure.rs`, `src/index.rs`, `src/ahead.rs` | `Structure`, `Records`, `Tree`, `Doc`, `Footer` |
| 脚注按首次引用编号与往返跳转 | `src/notes.rs` | `Notes`, `Note` |
| `Ctrl+F` 后台 UTF-8 精确查找与热结果窗口 | `src/search.rs` | `Hits`, `find` |
| Mermaid / LaTeX / PNG / JPEG / WebP 后台线程解码与路径安全校验 | `src/media.rs`（仅改引擎才看 `vendor/mermaid/`） | `Worker`, `Job`, `local`, `render_inner` |
| 全局内存准入池、媒体单任务分配跟踪 | `src/budget.rs` | `Pool`, `Lease`, `JobBudget`, `LIMIT`, `reader_session` |
| OS 平台适配（Windows/macOS 字体路径、主题、剪贴板、`open_web`、文件监听） | `src/platform.rs` | `open_web`, `web_url`, `copy`, `font_path`, `Watch` |
| Windows EXE 资源嵌入（版本信息、PerMonitorV2 清单、ICO、许可文本） | `build.rs`, `MoRead.manifest` | `version_info`, `main` |
| CommonMark/GFM 一致性对照、测试语料生成器 | `src/layout/corpus.rs`, `tools/src/main.rs` | `local_corpus`, `examples` |

## 3. 不可破坏的核心红线

修改代码前先核对以下边界，避免引入返工：

- **离线与只读**：加载、排版、滚动期间绝不发起网络请求、不启子进程、不改写用户 Markdown 原文。仅在用户显式单击 HTTP/HTTPS 链接时通过 `platform::open_web`（Windows `ShellExecuteExW` / macOS `NSWorkspace`）交给系统默认浏览器；拖选与 `Shift + 单击` 不得打开浏览器，邮箱/文件路径/其他协议仅复制。
- **Windows 单文件零运行库依赖**：Release 产物必须为静态 CRT、x64 GUI 子系统单 EXE，不得引入 WebView2、VC++ Runtime、外部 DLL 或嵌入式浏览器。
- **三档读取与禁止用户文件 `mmap`**：`≤16,000,000 B` 一次读入 `Arc<[u8]>` 并立即关句柄；`16,000,001–256,000,000 B` 使用 64 KiB 短句柄分页与流式增量索引；`>256,000,000 B` 分页纯文本。绝不对用户文档使用 `mmap`（仅平台层映射受信任系统字体）。
- **严格内存准入（`src/budget.rs`）**：受控资源总上限 `88 MiB` + `4WH` 帧缓冲（`SOURCE 32 MiB`、`INDEX 12 MiB`、`PAGED_INDEX 999,999 B`、`CACHE 16 MiB` 含 `PAGES 4 MiB`、`SEARCH/QUEUES/DRAW` 各 `1 MiB`、`WORK 24 MiB` 含 `MEDIA_LIMIT 16 MiB`）。新增常驻缓存或工作缓冲必须走对应 `Pool` 准入，不能随页签数线性倍增。
- **媒体与 HTML 安全边界**：本地图片仅允许文档目录内正斜杠相对路径（PNG/JPEG/WebP），拒绝 `..`、绝对路径、符号链接/重解析点、UNC、设备路径与远程 URL；SVG 禁用外部引用；HTML 仅做轻量安全文本投影，无 DOM/脚本/外部样式。
- **选区复制有界**：只从连续浏览且仍在缓存中的块提取文字，上限 512 块与 1 MiB UTF-8；超限或块已淘汰时保持原剪贴板不变，不得为复制重开文件或扩大索引。
- **版本同步**：改动 `Cargo.toml` 版本号时，必须同步更新 `MoRead.manifest` 的 `version="X.Y.Z.0"`（`build.rs` 存在编译期断言）。
- **历史产物只读**：不要改动 `dist/`、`dist/preview/` 下已发布产物和 `docs/evidence/`，除非明确执行打包发布或录入新实测证据。

## 4. 推荐验证梯度

如使用工作区内置工具链，先在 shell 中执行 `. scripts/env.sh`：

1. **开发自测（默认，秒级）**：仅运行受影响模块测试，例如：
   - `cargo test --locked layout::regressions::`
   - `cargo test --locked layout::selection::`
   - `cargo test --locked platform::`
   - `cargo test --locked media::tests::`
2. **提交前默认回归**：
   - `cargo test --locked -- --test-threads=1`（使用全局预算池的测试共享 `budget::reader_session()`，单线程最稳）
   - 若改动了语料工具：`cargo test --manifest-path tools/Cargo.toml --locked`
3. **重型 / 跨平台 / 打包验证（仅按需）**：
   - 性能基准、256 MB 语料、`--include-ignored`、Windows 交叉编译（`scripts/windows.sh --offline`）与验收包打包（`scripts/package-windows.sh --offline`）见 `docs/CODEBASE_MAP.md` 与 `docs/BUILD.md`。

## 5. 延伸索引（按需阅读，勿预读）

- `docs/AGENTS.md`：`docs/` 全部文档分级（现行参考 vs 特性说明 vs 历史禁止读取清单）。
- `docs/CODEBASE_MAP.md`：`src/main.rs` 与 `src/layout.rs` 内部段落索引、全部 `src/` 模块一览、定向测试命令、脚本表与发布同步清单。
