# FWMD

原生、只读、离线 Markdown 桌面阅读器。Windows 10/11 x64 单文件位于 [dist/FWMD.exe](dist/FWMD.exe)。当前为可运行的工程预览版。Windows 实机性能和完整 CommonMark/GFM 一致性尚未验收。详见[首屏优化与内存实测](docs/PROGRESSIVE.md)、[前三轮优化](docs/OPTIMIZATION.md)、[验收契约](docs/ACCEPTANCE.md)和[第一版里程碑记录](docs/RESULTS.md)。

![FWMD 浅色主题](docs/light.png)

[查看深色主题](docs/dark.png)

## 使用

将一个或多个 UTF-8 Markdown 文件拖到窗口，或运行 `FWMD.exe first.md second.md`。同一规范化路径会聚焦已有页签。系统字体按需使用，中文阅读需系统有相应的中文字体。阅读器不连接网络，不自动打开外链。点击外部链接复制地址，点击文内标题链接跳转。原始 HTML 以文字呈现。

| 操作 | Windows / macOS |
|---|---|
| 打开文件、关闭页签 | Ctrl 或 Cmd + O / W，关闭也可用中键 |
| 切换页签 | Ctrl + Tab，按 Shift 逆向切换 |
| 查找 | Ctrl 或 Cmd + F，输入区分大小写的原文，支持粘贴、退格及全选替换 |
| 前后跳转 | Enter 或 F3，按 Shift 反向，Esc 收起 |
| 大纲 | Ctrl 或 Cmd + B，点击标题定位，拖动分隔线调宽度 |
| 字号 | Ctrl 或 Cmd + 加号、减号、0、滚轮 |
| 复制 | 代码右上角复制按钮，Ctrl 或 Cmd + C 复制当前顶部块的原文 |
| 主题 | 右上角切换自动、深色和浅色 |

16 MB 以上、256 MB 以内的文档从头打开时，先显示已完成的段落，标签栏下方细线显示索引进度。首屏引用尚未解析时会等待相应定义。全文索引完成后可搜索、跳转到文末和复制完整代码块。

切离文档会休眠原文和索引，保留字节锚点、块内像素偏移、局部样本、搜索词和选中序号。重新激活时读取磁盘上的版本。弹出的文件对话框、剪贴板和主题使用系统接口。只读是指不写用户文档。临时结构索引可能占用系统临时目录，关闭会话后由临时文件机制回收。

## macOS 开发与测试

从仓库根目录执行。需要 Xcode 命令行工具和 Rust stable。本次构建使用工作区私有工具链，未修改用户的 shell 初始化文件。已有标准 rustup 安装时，环境脚本也可直接使用。

```sh
. scripts/env.sh
cargo build --release --locked
cargo test --release --locked
cargo test --manifest-path tools/Cargo.toml --locked
cargo run --manifest-path tools/Cargo.toml --locked --release -- corpus 20 --large
cargo test --release --locked -- --include-ignored --nocapture
./target/release/fwmd corpus/mixed-01.md corpus/small.md
```

项目工作区已生成 `corpus/`。生成器拒绝覆盖非空目录。复用现有语料时跳过生成步骤，另存一份时更换输出路径。默认生成 5 份十万行文件，加 `--large` 还会生成九个大小边界文件，至少准备 1.5 GB 可用磁盘。生成器仅使用 Rust 标准库，含确定性 PNG、FNV-1a 清单和异常路径样例。完整测试读取本地 Cargo 缓存中锁定的 pulldown-cmark 测试语料。

```sh
scripts/bench.sh
scripts/first-screen.sh
scripts/stress-macos.sh
scripts/idle-macos.sh
```

首屏对照脚本需要完整的 20 份语料和 `--large` 边界样本。另用 `cargo run --release --manifest-path tools/Cargo.toml -- runs/forward 0 --progressive` 生成两份各 256 MB 的混合语法文档，输出目录需为空。详见[复现说明](docs/PROGRESSIVE.md)。

上述 GUI 脚本实际启动窗口，结束后自动关闭。空闲探针使用 macOS 的 proc_pid_rusage 分阶段输出 resident 和 footprint 字节数。短测与长测会报告受控资源准入峰值、Rust 堆请求峰值、LRU 淘汰次数和帧缓冲字节数。各项统计有重叠，不能直接相加。滚动和页签脚本默认使用 `corpus/`。脚本和自动测量工具仅用于开发，正常阅读不会启动辅助进程。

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

脚本配置静态 CRT、验证 x64 GUI PE 和导入表，输出单个 EXE 和 SHA-256。编译器自带的 rust-lld 与 LLVM 工具可在此工程使用。build.rs 生成原生图标、PerMonitorV2 清单、长路径声明和许可文本资源。Windows 端无构建依赖。软件未签名。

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
- `vendor/mermaid` 基于 MIT 授权的 mermaid-rs-renderer 0.3.1，替换字体度量，禁用 CLI 和内置 PNG 路径。说明见 [FWMD.md](vendor/mermaid/FWMD.md)。数学字体和依赖许可见 [licenses](licenses/)。修改 Windows 依赖后可运行 `scripts/notices.sh` 更新汇总。
