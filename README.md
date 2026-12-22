# 墨阅 · MoRead

一款用 Rust 编写的 Windows 离线 Markdown 阅读器。双击单文件即可运行，适合浏览项目 README、技术手册和大型日志文档。打开和排版文档时只读原文，无需浏览器或本地服务。

**[下载 MoRead.exe](https://github.com/dycx/FWMD/releases/download/v1.0.0/MoRead.exe)**　·　[Windows 实机验收包](https://github.com/dycx/FWMD/releases/download/v1.0.0/MoRead-v1.0.0-Windows-x64-checks.zip)　·　[本版修复与实测](docs/RELEASE_1.0.md)　·　[构建指南](docs/BUILD.md)

**[v1.0.0 正式版](https://github.com/dycx/FWMD/releases/tag/v1.0.0)** 优化了文末引用的首屏显示和滚动换向，修复了大文件重载时跳段、跨行代码导致脚注错号的问题。日常阅读只需下载 `MoRead.exe`。

**[下载 1.1.2 预览版](https://raw.githubusercontent.com/dycx/FWMD/main/dist/preview/1.1.2/MoRead.exe)**　单击网页链接可用系统默认浏览器打开，**Shift + 单击**只复制地址。[链接行为及实测](docs/WEB_LINKS.md) · [验收包](https://raw.githubusercontent.com/dycx/FWMD/main/dist/preview/1.1.2/MoRead-v1.1.2-Windows-x64-checks.zip) · [SHA-256](dist/preview/1.1.2/SHA256SUMS.txt)

**[下载 1.1.1 预览版](https://github.com/dycx/FWMD/releases/download/v1.1.1/MoRead.exe)**　修复了行内代码字符右侧被遮挡的问题。按住鼠标左键拖选正文，再按 **Ctrl + C** 复制所见文字。[修复前后截图及实测](docs/INLINE_CODE.md) · [验收包](https://github.com/dycx/FWMD/releases/download/v1.1.1/MoRead-v1.1.1-Windows-x64-checks.zip) · [SHA-256](dist/preview/1.1.1/SHA256SUMS.txt)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/dark.png">
  <img alt="墨阅阅读窗口，左侧是文档大纲，右侧展示引用、任务列表、公式与代码" src="docs/light.png" width="100%">
</picture>

*Windows 10 / 11 x64 · 静态 CRT · 未签名。截图来自 macOS 开发环境，Windows 字体和窗口外观可能不同。*

## 开始阅读

1. 下载 [单文件程序](https://github.com/dycx/FWMD/releases/download/v1.0.0/MoRead.exe)，无需安装 WebView2 或另装 VC++ 运行库。
2. 打开程序，将一个或多个 UTF-8 Markdown 文件拖入窗口，或用 **Ctrl + O** 选择文件。
3. 在左侧大纲跳转章节。点击右上角主题图标可切换浅色、深色和跟随系统。

也可以从 PowerShell 打开多份文档。

```powershell
.\MoRead.exe .\README.md ".\docs\Getting Started.md"
```

<details>
<summary>验证下载文件</summary>

v1.0.0 的 EXE 为 14,855,680 字节（2026-12-20 本地 Windows 11 x64 重新构建，见[发布记录](docs/RELEASE_1.0.md)）。可用 PowerShell 核对 SHA-256。验收包的摘要也在[校验清单](dist/SHA256SUMS.txt)中。

```powershell
Get-FileHash .\MoRead.exe -Algorithm SHA256
```

```text
d3f5a0ea958c6397d51f44c879e28dd0bf550b7941a80808939c71991577a17c
```

</details>

## 功能与边界

- **阅读与定位**　多页签保留各自的阅读位置和搜索状态。支持大纲、标题锚点、原文查找、字号缩放和文件变更重载。
- **Markdown 排版**　支持多级标题、引用、列表、表格、任务、常见网址和邮箱识别、脚注往返、代码高亮与复制。支持常见 Mermaid 图表、行内和块级数学公式。复杂或超预算内容会回退到源码。
- **离线与只读**　只加载文档目录内受支持的相对路径图片。远程徽章使用替代文字。支持部分 HTML 标签的安全排版，不执行脚本。预览版可读取 `span` 和 `font` 指定的本地字体名，不下载字体。
- **链接**　文内锚点和脚注在当前文档跳转。1.1.2 预览版仅在单击 HTTP 或 HTTPS 链接时交给默认浏览器，拖选不会打开网页。邮箱、文件路径和其他协议只复制地址。1.0.0 至 1.1.1 版本单击外链只复制地址。
- **大文档**　按视口排版，页签共用受限缓存。会话索引可能写入系统临时目录，不改写用户文档。

| 文件大小 | 打开方式 |
|---|---|
| ≤ 16 MB | 一次读入单份原文，随即关闭文件句柄 |
| > 16 MB 且 ≤ 256 MB | 按页读取，优先显示首屏，后台继续建立索引 |
| > 256 MB | 自动转为带提示的分页纯文本预览 |

MB 按 1,000,000 字节计算。首屏引用依赖文末定义时，程序会尝试提前核实。遇到重名、复杂围栏等不确定情况时，仍需等待顺序索引确认。查找针对原文，可能命中阅读视图里隐藏的标签。

需要整段围栏代码时，请点代码块右上角的「复制」。长代码会分片显示。1.1 预览版可拖选一部分，复制保留代码缩进。没有选区时，Ctrl + C 复制顶部切片。

## 快捷键

| 操作 | Windows |
|---|---|
| 打开 / 关闭页签 | Ctrl + O / Ctrl + W |
| 切换到下一个 / 上一个页签 | Ctrl + Tab / Ctrl + Shift + Tab |
| 展开或收起大纲 | Ctrl + B |
| 打开 / 退出查找 | Ctrl + F / Esc |
| 下一处 / 上一处匹配 | Enter 或 F3 / 加按 Shift |
| 放大 / 缩小 / 重置 | Ctrl + 加号 / 减号 / 0 |
| 跳到文首 / 文末 | Home / End |
| 复制选区的可见文字（1.1 预览版），无选区时复制视口顶部切片原文 | Ctrl + C |
| 清除选区（1.1 预览版） | Esc 或单击空白处 |
| 在默认浏览器打开网页 / 只复制网址（1.1.2 预览版） | 单击 / Shift + 单击 |

## 验证与反馈

解压[验收包](https://github.com/dycx/FWMD/releases/download/v1.0.0/MoRead-v1.0.0-Windows-x64-checks.zip)，先打开 `acceptance.md` 检查引用、表格、链接和脚注，再按包内 `CHECKS.md` 运行 `.\acceptance.ps1`。包内工具离线生成测试文件，结果留在本地。普通阅读无需脚本。

[1.0.0 修复与验证](docs/RELEASE_1.0.md)记录这次 Windows 复测的环境、数据和未覆盖的场景。另见[功能与兼容性](docs/V1.md)、[原始实机审查](docs/V1_WINDOWS_AUDIT.md)、[规范差异](docs/CONFORMANCE.md)与[验收契约](docs/ACCEPTANCE.md)。复杂跨块嵌套、完整 HTML 布局、双向文字与部分图表仍有限制。

2026-12-21 的[字体渲染专项审查](docs/FONT_RENDERING_AUDIT.md)记录了 1.0.0 的问题和选中复制诉求。[1.1.0 预览版](https://github.com/dycx/FWMD/releases/tag/v1.1.0)的[字体与选区说明](docs/FONT_SELECTION.md)保留了原验证结果。最新预览版的[复测样例](docs/WINDOWS_ACCEPTANCE.md)可在解压后的目录中直接打开，包括 `fonts.md`、`selection.md` 和 `inline-code.md`。

遇到排版问题时，欢迎[提交 Issue](https://github.com/dycx/FWMD/issues/new)，附上最小复现文档、预期效果、截图、Windows 版本及显示缩放比例。公开提交前请移除敏感内容。

## 第三方许可

依赖许可文本位于 [licenses](licenses/)，Mermaid 渲染库的来源和修改记录见[说明](vendor/mermaid/FWMD.md)。项目原名 FWMD，仓库地址保持不变。
