# 构建与测试

## macOS 开发与测试

在 macOS 上安装 Xcode 命令行工具和 Rust stable，从仓库根目录执行。环境脚本优先选用工作区工具链，也支持已有的 rustup 安装。首次获取 Rust 依赖需要联网。

```sh
. scripts/env.sh
cargo build --release --locked
cargo test --release --locked
cargo test --manifest-path tools/Cargo.toml --locked
cargo run --manifest-path tools/Cargo.toml --locked --release -- corpus 20 --large
mkdir -p runs/html
unzip -p test_md.zip README.md > runs/html/fixture.md
cargo test --release --locked -- --include-ignored --nocapture
./target/release/moread corpus/mixed-01.md corpus/small.md
```

可用 `cargo run --manifest-path tools/Cargo.toml --locked --release -- corpus --verify` 逐项读取已生成的文件，检查字节数、LF、FNV-1a 和十万行文件范围。生成器拒绝覆盖非空目录。复用现有语料时跳过生成步骤，另存一份时更换输出路径。默认生成 5 份十万行文件，加 `--large` 还会生成九个大小边界文件，至少准备 1.5 GB 可用磁盘。生成器仅使用 Rust 标准库，含确定性 PNG、FNV-1a 清单和异常路径样例。完整测试读取本地 Cargo 缓存中锁定的 pulldown-cmark 测试语料，以及从仓库内 `test_md.zip` 解出的样本。解压仅用于开发回归，直接运行阅读器时打开解压后的 Markdown 文件。

```sh
scripts/bench.sh
scripts/first-screen.sh
scripts/stress-macos.sh
scripts/idle-macos.sh
```

首屏对照脚本需要完整的 20 份语料和 `--large` 边界样本。另用 `cargo run --release --manifest-path tools/Cargo.toml -- runs/forward 0 --progressive` 生成两份各 256 MB 的混合语法文档，输出目录需为空。详见[复现说明](PROGRESSIVE.md)。

上述 GUI 脚本实际启动窗口，结束后自动关闭。空闲探针使用 macOS 的 proc_pid_rusage 分阶段输出 resident 和 footprint 字节数。短测与长测会报告受控资源准入峰值、Rust 堆请求峰值、LRU 淘汰次数和帧缓冲字节数。各项统计有重叠，不能直接相加。滚动和页签脚本默认使用 `corpus/`。脚本和自动测量工具仅用于开发，正常阅读不会启动辅助进程。

## 可选的本地规范集

有配套的 Markdown Reader Comprehensive Rendering Test Corpus 时，从仓库根目录运行以下命令。将最后一个参数换成本地语料根目录，其中需有 `01_public_standards` 至 `05_stress_and_pathological` 五组数据。脚本读取现有文件，无需运行语料目录附带的脚本。

```sh
scripts/check-corpus.sh /path/to/mmd
```

[测试代码](../src/layout/corpus.rs)保留逐字节 HTML 与可见字形对比，另按数据集分别检查规范化标签、属性和正文，记录到 `runs/mmd/profile.tsv`。测试强制核对 652 条 CommonMark 结构、11 条 GFM 自动链接的实际点击目标和 1 条 tagfilter。详情见[1.0 验证范围](V1.md)。对目录下的 Markdown 文件进行双栏宽排版检查。差异明细保存在 `runs/mmd/diff.tsv`，深浅两套截图保存在同目录。这些文件可能包含原文，不会提交到 Git。外部规范集未随仓库分发。没有设置 `MOREAD_MMD` 时两项外部数据测试会跳过读取。独立测试脚本会检查数据路径，并单独启动流程图冷测进程。

## 交叉编译 Windows

首次准备工具链和 SDK 需要开发机联网。使用 cargo-xwin 前请确认 Microsoft SDK 的适用许可。

```sh
. scripts/env.sh
rustup target add x86_64-pc-windows-msvc
rustup component add llvm-tools
cargo install --locked cargo-xwin --version 0.25.0
cargo xwin cache xwin --xwin-arch x86_64
cargo fetch --locked --target x86_64-pc-windows-msvc
scripts/windows.sh --offline
```

构建产物为 `dist/preview/1.1.1/MoRead.exe`。脚本配置静态 CRT、验证 x64 GUI PE 和导入表，输出单个 EXE 和 SHA-256。编译器自带的 rust-lld 与 LLVM 工具可在此工程使用。build.rs 生成原生图标、版本信息、PerMonitorV2 清单、长路径声明和许可文本资源。Windows 端无构建依赖。软件未签名。

## 生成离线验收包

```sh
scripts/package-windows.sh --offline
(cd dist/preview/1.1.1 && shasum -a 256 -c SHA256SUMS.txt)
```

这个脚本重建阅读器和独立的 Rust 语料工具，验证 PE 架构、子系统、延迟导入与运行库，再用 `zip`、`unzip` 和 `shasum` 打包校验。输出在 `dist/preview/<版本号>/`，包含 `fonts.md`、`selection.md` 和 `inline-code.md` 三份复测样例。`dist/` 与 `dist/preview/` 根目录分别保留 1.0.0 和 1.1.0 的原始发布文件。固定归档文件时间，同一组输入可重复打包。重新链接 EXE 后须重新核对摘要。发布前将产品版本、清单、验收脚本与 README 同步，更新[Windows 离线指南](WINDOWS_ACCEPTANCE.md)。脚本不会创建标签或发布 Release。

应用内标识和 Windows 图标共用 [Rust 绘制函数](../src/icon.rs)。常规构建直接嵌入 [多尺寸 ICO](../assets/MoRead.ico)。修改图形后，在项目根目录执行以下命令重新生成，并检查各尺寸的像素是否一致。

```sh
mkdir -p runs
rustc --edition 2024 tools/icon.rs -o runs/icon
./runs/icon
cargo test --release --locked icon_frames_match_app
```

在生成十万行语料后，运行以下测试可在 `runs/quote/` 查看第 03419 节的四档缩放截图和图标预览。默认使用 `corpus/mixed-01.md`，可用环境变量 `MOREAD_MIXED` 指定同一生成器输出的其他路径。

```sh
cargo test --release --locked quote_ -- --include-ignored
cargo test --release --locked icon_preview -- --ignored
```

在 Windows 上启动程序并保持窗口可见。独立 PowerShell 采样器按 PID 读取 WMI，使用当前物理客户区尺寸。下面的 1234 是示例进程号。大文档测试移除 `-SmallDocument` 参数。采样器不修剪工作集。

```powershell
.\scripts\measure.ps1 -ReaderPid 1234 -Seconds 60 -SmallDocument -OutFile small.csv
```

## 实现位置与边界

- `src/source.rs` 分档读取。≤16 MB 单份不可变 Arc，≤256 MB 短句柄分页，更大文件呈现分页纯文本。用户 Markdown 不做文件映射。平台层只映射受信任的系统字体。
- `src/structure.rs`、`src/index.rs` 用 16 字节结构记录、会话临时文件、引用分桶、约 32 KiB 的粗粒度分组和 Fenwick 树定位。小文档可直接使用完整解析器的顶层区间，长文档使用流式结构状态和视口解析。
- `src/layout.rs`、`src/paint.rs` 负责排版与绘制。整形使用 HarfRust，中文以系统 CJK 字体和 Swash 字形掩码绘制。纯色、文字直接写入 softbuffer。前帧可用时对文本滚动执行原地拷贝与局部补绘，缓冲失效或带复杂媒体时重绘视口。
- `src/media.rs` 用一个按需线程串行处理 Mermaid、LaTeX、PNG、JPEG 和 WebP。只允许文档目录下的普通相对图片，拒绝链接、设备路径和 URL。SVG 禁止外部引用。图库使用内存 SVG 与 resvg/tiny-skia。
- `src/search.rs` 在后台按 UTF-8 原文精确查找，计算全部命中数，最多保存 32,768 个偏移。跨结果窗口时后台重扫。搜索可命中未在阅读视图中显示的源语法。
- `src/platform.rs` 处理字体、主题、系统窗口接口、文件身份和通知。notify 监听目录并防抖，原生流不可用时仅轮询打开文件的元数据。
- `vendor/mermaid` 基于 MIT 授权的 mermaid-rs-renderer 0.3.1，替换字体度量，禁用 CLI 和内置 PNG 路径。说明见 [第三方库修改说明](../vendor/mermaid/FWMD.md)。数学字体和依赖许可见 [licenses](../licenses/)。修改 Windows 依赖后可运行 `scripts/notices.sh` 更新汇总。
