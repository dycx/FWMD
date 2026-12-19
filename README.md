# 墨阅 · MoRead

一款用 Rust 编写的 Windows 离线 Markdown 阅读器。双击单文件即可运行，适合浏览项目 README、技术手册和大型日志文档。阅读器只读打开原文，不启动浏览器或本地服务。

**[下载 MoRead.exe](https://github.com/dycx/FWMD/releases/latest/download/MoRead.exe)**　·　[深色预览](docs/dark.png)　·　[渲染与性能实测](docs/RENDERING.md)　·　[构建指南](docs/BUILD.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/dark.png">
  <img alt="墨阅阅读窗口，左侧是文档大纲，右侧展示引用、任务列表、公式与代码" src="docs/light.png" width="100%">
</picture>

*预览版 0.1.0 · Windows 10 / 11 x64 · 静态 CRT · 未签名。截图来自 macOS 开发环境，Windows 字体和窗口外观可能不同。*

## 开始阅读

1. 下载 [单文件程序](https://github.com/dycx/FWMD/releases/latest/download/MoRead.exe)，无需安装 WebView2 或另装 VC++ 运行库。
2. 打开程序，将一个或多个 UTF-8 Markdown 文件拖入窗口，或用 **Ctrl + O** 选择文件。
3. 在左侧大纲跳转章节。点击右上角主题图标可切换浅色、深色和跟随系统。

也可以从 PowerShell 打开多份文档。

```powershell
.\MoRead.exe .\README.md ".\docs\Getting Started.md"
```

<details>
<summary>验证下载文件</summary>

当前文件大小为 14,450,176 字节。可用 PowerShell 核对 SHA-256。

```powershell
Get-FileHash .\MoRead.exe -Algorithm SHA256
```

```text
769390263654e99b9625b423846978dc0cb94c26a258b3930b38d0f1c20ce91b
```

</details>

## 功能与边界

- **阅读与定位**　多页签保留各自的阅读位置和搜索状态。支持大纲、标题锚点、原文查找、字号缩放和文件变更重载。
- **Markdown 排版**　支持多级标题、引用、列表、表格、任务、脚注、代码高亮与复制。支持常见 Mermaid 图表、行内和块级数学公式。复杂或超预算内容会回退到源码。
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

当前仍为工程预览版。[Windows 实机报告](docs/VALIDATION.md)记录了 v0.1.0 的性能和已知问题。[后续修复与复测](docs/WINDOWS_FIXES.md)给出了引用列表重叠的前后截图、图标预览及开发版测试结果。完整 CommonMark / GFM 一致性、复杂嵌套、HTML 合并单元格、双向文字与部分图表仍有限制。

另见[一致性差异根因分析](docs/CONFORMANCE.md)、[渲染测试与已知差异](docs/RENDERING.md)、[验收契约](docs/ACCEPTANCE.md)和[开发指南](docs/BUILD.md)。

遇到排版问题时，欢迎[提交 Issue](https://github.com/dycx/FWMD/issues/new)，附上最小复现文档、预期效果、截图、Windows 版本及显示缩放比例。公开提交前请移除敏感内容。

## 第三方许可

依赖许可文本位于 [licenses](licenses/)，Mermaid 渲染库的来源和修改记录见[说明](vendor/mermaid/FWMD.md)。项目原名 FWMD，仓库地址保持不变。
