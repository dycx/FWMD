# MoRead 1.1.1 · 本地 Windows 构建验证

2026-12-22，在 Windows 11 Pro 10.0.26200 x64、Intel Core Ultra 9 285K、63.4 GiB
内存的物理机上，用 rustc/cargo 1.100.0 本地构建提交 `f0d3c7f`（Cargo 版本 1.1.1）的
Windows x64 版本。目标 `x86_64-pc-windows-msvc`，静态 CRT、`/DEBUG:NONE`、路径重映射。

[行内代码修复说明](../../INLINE_CODE.md) · [1.1.0 字体与选区说明](../../FONT_SELECTION.md) ·
[字体渲染审查](../../FONT_RENDERING_AUDIT.md)

## 构建产物

| 文件 | 字节 | SHA-256 |
|---|---:|---|
| `MoRead.exe` | 14,883,328 | `ce0916f4f017e3fb9a8afd7ed27a5a6978ab33b8f30ee3db8fce24108b68b27e` |
| `MoRead-Corpus.exe` | 306,176 | `ac3addc027057141f58cdc42f06d7c373bbc3f8a5ad217f34613a89b3b5ca590` |
| `MoRead-v1.1.1-Windows-x64-checks.zip` | 6,099,531 | `9fdebb43632c888c571df226fa57766179a85b87dbbe505e0afa4604e7dfa075` |

EXE 为 x64 GUI 子系统，静态 CRT，ProductVersion/FileVersion 1.1.1，无延迟导入及 VC++/
WebView2 运行库。验收包包含 9 个输入文件和 `SHA256SUMS.txt`；从 ZIP 解压后运行
`acceptance.ps1 -VerifyOnly` 输出 `MoRead 1.1.1 - SHA-256 and PE checks OK`。

仓库中同提交的 CI 交叉编译预览为 14,867,968 字节（SHA-256
`2fdc4807df2df02c9bb42281381be899f8bcbe6ff8e902569cd3a363043a4c37`），验收包
6,125,721 字节（`ec6a8c6ba3b158811bb813a16fcf919aab15a27417a5c6764181159d05db2a93`）。
该 CI 构建的截图/性能数据仍在 [`../inline-code/`](../inline-code/)；本文只记录本地重编后
的验证。两者源码相同，二进制字节不同。

## 验证结果

- `cargo test --locked --release -- --test-threads=1`：**67 passed，0 failed，11 ignored**；
  设置 `MOREAD_MMD` 后运行 ignored：**11 passed**；生成器测试：**3 passed**。
  日志：[默认测试](tests-default.log)、[ignored](tests-ignored.log)、[生成器](tests-corpus.log)。
- 本地构建验收包在 Windows PowerShell 5.1 下运行 `acceptance.ps1 -Full`：**退出码 0，
  无 `issues.txt`**。136 个结果文件在 [`full/`](full/)，日志在
  [acceptance-full-ps51.log](acceptance-full-ps51.log)。`bench-late-256` 五次 `first_ms`
  为 56.94–60.04 ms，中位数 58.27 ms；三组 100k 行压力测试 `denied=0`。
- 在真实 1920×1080、100% 缩放下运行 `scripts/check-selection.ps1`：**退出码 0**。
  行内代码像素检查（[inline-code.txt](selection/inline-code.txt)）：
  **1.1.0 基线 `selectedInk=1066 lost=188`，本地 1.1.1 修复版 `selectedInk=1066 lost=0`**；
  原有 18 项真实输入/剪贴板检查（[verified.txt](selection/verified.txt)）全部通过。
  截图在 [`selection/`](selection/)，其中 [baseline-plain.png](selection/baseline-plain.png)
  与 [fixed-plain.png](selection/fixed-plain.png) 可直接比较第一行行内代码的右边缘。
- 这次测试的基线是 `dist/preview/MoRead.exe`（1.1.0 本地构建，14,880,256 字节，
  SHA-256 `ab8f037e6820c5f432fd427be211e41a86c2fec02167f31e7aecae67452f9422`），
  修复版是本次本地编译的 `kit/MoRead.exe`。

测试机显示状态在运行后恢复为 3840×2160、150%。完整命令见
[build-commands.txt](build-commands.txt)。
