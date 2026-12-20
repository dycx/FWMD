# 墨阅 · MoRead

一款用 Rust 编写的 Windows 离线 Markdown 阅读器。双击单文件即可运行，适合浏览项目 README、技术手册和大型日志文档。阅读器只读打开原文，不启动浏览器或本地服务。

**[下载 MoRead.exe](https://github.com/dycx/FWMD/raw/main/dist/MoRead.exe)**　·　[Windows 实机验收包](https://github.com/dycx/FWMD/raw/main/dist/MoRead-v1.0.0-Windows-x64-checks.zip)　·　[功能边界与实测](docs/V1.md)　·　[构建指南](docs/BUILD.md)

**v1.0.0 已构建，Windows 实机审查发现 4 项阻断；修复并复测后可发布正式版。** 详见 [Windows 实机审查](docs/V1_WINDOWS_AUDIT.md)。上方仍是待修复构建；日常试用只需 EXE。[已发布版本](https://github.com/dycx/FWMD/releases)仍保留 v0.1.0。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/dark.png">
  <img alt="墨阅阅读窗口，左侧是文档大纲，右侧展示引用、任务列表、公式与代码" src="docs/light.png" width="100%">
</picture>

*Windows 10 / 11 x64 · 静态 CRT · 未签名。截图来自 macOS 开发环境，Windows 字体和窗口外观可能不同。*

## 开始阅读

1. 下载 [单文件程序](https://github.com/dycx/FWMD/raw/main/dist/MoRead.exe)，无需安装 WebView2 或另装 VC++ 运行库。
2. 打开程序，将一个或多个 UTF-8 Markdown 文件拖入窗口，或用 **Ctrl + O** 选择文件。
3. 在左侧大纲跳转章节。点击右上角主题图标可切换浅色、深色和跟随系统。

也可以从 PowerShell 打开多份文档。

```powershell
.\MoRead.exe .\README.md ".\docs\Getting Started.md"
```

<details>
<summary>验证下载文件</summary>

v1.0.0 的 EXE 为 14,811,648 字节。可用 PowerShell 核对 SHA-256。验收包的摘要也在[校验清单](dist/SHA256SUMS.txt)中。

```powershell
Get-FileHash .\MoRead.exe -Algorithm SHA256
```

```text
6e4e22c5bca1126df00cb5a9987d6fa580bce9630c5abe1f8c9728325fbdd987
```

</details>

## 功能与边界

- **阅读与定位**　多页签保留各自的阅读位置和搜索状态。支持大纲、标题锚点、原文查找、字号缩放和文件变更重载。
- **Markdown 排版**　支持多级标题、引用、列表、表格、任务、常见网址和邮箱识别、脚注往返、代码高亮与复制。支持常见 Mermaid 图表、行内和块级数学公式。复杂或超预算内容会回退到源码。
- **离线与只读**　只加载文档目录内受支持的相对路径图片。远程徽章使用替代文字。点击外链仅复制地址，点击文内链接跳转。支持部分 HTML 标签的安全排版，不执行脚本或样式。
- **大文档**　按视口排版，页签共用受限缓存。会话索引可能写入系统临时目录，不改写用户文档。

| 文件大小 | 打开方式 |
|---|---|
| ≤ 16 MB | 一次读入单份原文，随即关闭文件句柄 |
| > 16 MB 且 ≤ 256 MB | 按页读取，优先显示首屏，后台继续建立索引 |
| > 256 MB | 自动转为带提示的分页纯文本预览 |

MB 按 1,000,000 字节计算。首屏依赖文末引用时，程序会等待定义到达。查找针对原文，可能命中阅读视图里隐藏的标签。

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
| 复制顶部内容块的原文 | Ctrl + C |

## 验证与反馈

解压[验收包](https://github.com/dycx/FWMD/raw/main/dist/MoRead-v1.0.0-Windows-x64-checks.zip)，先打开 `acceptance.md` 检查引用、表格、链接和脚注，再按[Windows 验收指南](docs/WINDOWS_ACCEPTANCE.md)运行 `.\acceptance.ps1`。包内工具离线生成测试文件，结果留在本地。普通阅读无需脚本。

[本版测试报告](docs/V1.md)分别列出解析差异、正文差异、macOS 对照和待测项目。[Windows 实机审查](docs/V1_WINDOWS_AUDIT.md)记录 2026-12-20 的四项阻断、复现证据和后续改进项；四项阻断修复并复测通过后即可发布正式版。复杂跨块嵌套、完整 HTML 布局、双向文字与部分图表仍有限制。历史 [Windows 实测](docs/VALIDATION.md)和[引用、图标复测](docs/WINDOWS_FIXES.md)对应旧构建。另见[差异归因](docs/CONFORMANCE.md)与[验收契约](docs/ACCEPTANCE.md)。

遇到排版问题时，欢迎[提交 Issue](https://github.com/dycx/FWMD/issues/new)，附上最小复现文档、预期效果、截图、Windows 版本及显示缩放比例。公开提交前请移除敏感内容。

## 第三方许可

依赖许可文本位于 [licenses](licenses/)，Mermaid 渲染库的来源和修改记录见[说明](vendor/mermaid/FWMD.md)。项目原名 FWMD，仓库地址保持不变。
