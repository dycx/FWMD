# MoRead 1.1.2 · 本地 Windows 构建验证

2026-12-22，在 Windows 11 Pro 10.0.26200 x64、Intel Core Ultra 9 285K、63.4 GiB
内存的物理机上，用 rustc/cargo 1.100.0 本地构建提交 `deb5fb2`（Cargo 版本 1.1.2）的
Windows x64 版本。目标 `x86_64-pc-windows-msvc`，静态 CRT、`/DEBUG:NONE`、路径重映射。

[网页链接说明](../../WEB_LINKS.md) · [1.1.1 本地验证](../v1.1.1-local/README.md) ·
[1.1.0 字体与选区说明](../../FONT_SELECTION.md)

## 构建产物

| 文件 | 字节 | SHA-256 |
|---|---:|---|
| `MoRead.exe` | 15,123,456 | `0a1eff3fa4f52b5554b1f326f132dd5f56853308618d16b2521d1a95ce6f9380` |
| `MoRead-Corpus.exe` | 306,688 | `9eee6e40444691fab270b216e0805b419ecf991a466fec0262e0103354174807` |
| `MoRead-v1.1.2-Windows-x64-checks.zip` | 6,206,234 | `99dc866ee828539ba5cf80a8a6e9afd652cae2b7d421851355a45bf3614ce8b2` |

EXE 为 x64 GUI 子系统，静态 CRT，ProductVersion/FileVersion 1.1.2，无延迟导入及 VC++/
WebView2 运行库。验收包包含 9 个输入文件和 `SHA256SUMS.txt`；解压后运行
`acceptance.ps1 -VerifyOnly` 输出 `MoRead 1.1.2 - SHA-256 and PE checks OK`。

仓库中同提交的 CI 交叉编译预览原来为 15,109,632 字节（SHA-256
`4e0d2d4bdc7efb5c272bd2d837e9adaf80e59d01c8d12b0352aa568f26d5c459`），验收包
6,233,141 字节（`c385688ff326c608b733ead2e726a5888f5ae5737d9397df290400a560514ae8`）。
该 CI 构建的测量记录在 [`../web-links/`](../web-links/)；本文只记录本地重编后的验证。
两者源码相同，二进制字节不同。

## 验证结果

- `cargo test --locked --release -- --test-threads=1`：**69 passed，0 failed，11 ignored**；
  设置 `MOREAD_MMD` 后运行 ignored：**11 passed**；生成器测试：**3 passed**。
  日志：[默认测试](tests-default.log)、[ignored](tests-ignored.log)、[生成器](tests-corpus.log)。
- 本地构建验收包在 Windows PowerShell 5.1 下运行 `acceptance.ps1 -Full`：**退出码 0，
  无 `issues.txt`**。136 个结果文件在 [`full/`](full/)，日志在
  [acceptance-full-ps51.log](acceptance-full-ps51.log)。`bench-late-256` 五次 `first_ms`
  为 56.46–59.97 ms，中位数 58.80 ms；三组 100k 行压力测试 `denied=0`。
- 在真实 1920×1080、100% 缩放下运行 `scripts/check-selection.ps1` 的**非浏览器部分**：
  **23/23 项通过**（[verified.txt](selection/verified.txt)），包含拖选、反向、跨段、
  表格、代码按钮、脚注、页签切换与重载、链接拖选、三种 Web 链接的 Shift+单击复制
  及邮箱只复制。行内代码像素检查（[inline-code.txt](selection/inline-code.txt)）：
  1.1.0 基线 `selectedInk=1066 lost=188`，本地 1.1.2 修复版 `selectedInk=1066 lost=0`。
  截图在 [`selection/`](selection/)。
- 按用户指示，**本次本地验证跳过“单击网页链接后默认浏览器访问测试地址”一项**；
  `verified.txt` 的 23 行不包含该第 24 项，也不把该跳转作为本地发布依据。该功能的
  CI 验证记录保留在[网页链接说明](../../WEB_LINKS.md)及 [`../web-links/`](../web-links/)。
- 这次测试的基线是 `dist/preview/MoRead.exe`（1.1.0 本地构建，14,880,256 字节，
  SHA-256 `ab8f037e6820c5f432fd427be211e41a86c2fec02167f31e7aecae67452f9422`），
  修复版是本次本地编译的 `kit/MoRead.exe`。

测试机显示状态在运行后恢复为 3840×2160、150%。完整命令见
[build-commands.txt](build-commands.txt)。
