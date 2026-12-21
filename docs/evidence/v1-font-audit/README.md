# MoRead 1.0.0 字体渲染证据

[字体渲染专项审查](../../FONT_RENDERING_AUDIT.md) · [发布记录](../../RELEASE_1.0.md)

测试日期：2026-12-21（Asia/Shanghai）。对象为 MoRead 1.0.0，源码 `b114b4c`，发布提交 `b047f59`。

## 文件

| 文件 | 内容 |
|---|---|
| `display-matrix-states.csv` | 实际切换到的 17 个显示状态：分辨率、缩放百分比、当前模式、该模式的缩放范围、窗口实际 DPI、抓图数量 |
| `metric-results-1920x1080.csv` | 1920×1080 下 100/125/150/175% 的 23 种拉丁字体字宽差测量；175% 过宽的字体换行，未列入 |
| `mixed-1920x1080-100-SegoeUI.png` | 真实 1920×1080、100%、默认 Segoe UI，中英混排样例 |
| `mixed-1920x1080-100-TimesNewRoman.png` | 同上，替换为 Times New Roman |
| `mixed-1920x1080-125-TimesNewRoman.png` | Times New Roman，125% |
| `mixed-1920x1080-150-Calibri.png` | Calibri，150% |
| `mixed-3840x2160-200-Arial.png` | Arial，3840×2160、200%，大字号下的样例 |
| `metric-1920x1080-100-TimesNewRoman.png` | 字宽测量原文：纯英文 `AV`×18、加一个/两个 `中` 的同样英文串；同一字体下混排行明显更宽 |
| `css-font-family-ignored.png` | 文档内声明 Arial/Calibri/Times New Roman 等 7 种字体，全部渲染为同一 Segoe UI 面 |
| `missing-glyph-TrebuchetMS.png` | 4K/150% 纯英文字体样例；Trebuchet MS 的 `ẞ` 留空 |
| `missing-glyph-TrebuchetMS-crop.png` | 上一项中 `Straße ẞ.` 附近的放大裁切 |

## 显示状态

真实窗口 DPI 来自 `GetDpiForWindow`：

| 分辨率 | 测试缩放（实际窗口 DPI） |
|---|---|
| 1920×1080 | 100 (96)、125 (120)、150 (144)、175 (168) |
| 1600×900 | 100 (96)、125 (120)、150 (144) |
| 2560×1440 | 100 (96)、125 (120)、150 (144)、175 (168)、200 (192) |
| 3840×2160 | 100 (96)、125 (120)、150 (144)、175 (168)、200 (192) |

主矩阵共抓图 680 张：拉丁字体 23 种 ×17 状态 = 391；中文字体 9 种 ×17 = 153；
编程字体 8 种 ×17 = 136。逐张记录（`shots.csv`）和完整 PNG 目前保存在本机
`runs/v1-font-audit/display-matrix/`，未纳入仓库；本目录保留汇总状态、测量表和上表列出的代表截图。

1600×900 的 150% 状态中默认 1280×800 窗口与任务栏发生底部重叠，截图下缘被遮挡；
该状态不用于字体结论。其余状态的 `GetDpiForWindow` 均与预期一致，测试后恢复到
3840×2160、150%。

## 测量口径

`metric-results-1920x1080.csv` 的 `av_extra_px` 是同一字体同一字号下，`AV`×18
英文串在“前面加一个汉字”与“纯英文”相比的额外最右墨迹宽度，再减去由“一个中”
和“两个中”之间的宽度差测得的中文字宽。`fi_extra_px` 同理，原文是 `fi`×22。
正值表示混排英文比纯英文宽。该串是故意放大的压力样本；普通句子的差值较小。

## 复现线索

- 混排丢 shaping 的代码入口：[src/layout.rs](../../../src/layout.rs) 的 `text()`；HarfBuzz 分支只在整段全部字符 `< U+2E80` 时执行。
- 字体固定路径：[src/platform.rs](../../../src/platform.rs)；文档字体属性在 [src/html.rs](../../../src/html.rs) 中被忽略。
- 取字宽、缺字回退和合成斜体：[src/paint.rs](../../../src/paint.rs)。
