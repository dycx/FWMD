# CommonMark / GFM 一致性差异根因分析

- 基准提交：`b7cd91e`（R13）
- 分析日期：2026-12-19
- 数据源：[dycx/markdown-render-test-suite](https://github.com/dycx/markdown-render-test-suite) 的 `01_public_standards`
- 规模：CommonMark 0.31.2、cmark-gfm、markdown-it 共 10 个套件，1,562 例
- 当前结果：解析器 HTML 一致 1,353 / 1,562，可见字形文字一致 1,365 / 1,562
- 比较入口：[src/layout/corpus.rs](../src/layout/corpus.rs#L99-L143)

> 这两个数字是诊断项，不等于产品行为都错了，也不等于完整规范通过率。下面的拆分把测试口径、HTML 序列化、解析器能力和渲染器投影分别计数。

## 1. 结论摘要

一致性差异不是单一原因：

- **1,353 个解析器 HTML 一致数之外有 209 个差异**：其中约一半（103 个）只是 HTML 序列化形式不同；真正涉及语义或功能的约 106 个。
- **1,365 个可见文字一致数之外有 197 个差异**：其中 65 个是测试把渲染器生成的列表编号、任务框和分隔线算进了实际文字，66 个是未识别的 HTML 被原样显示为文字；来自解析器语义的可见差异是 59 个。
- **CommonMark 0.31.2 的解析器核心语义目前没有发现差异**。该套件的 22 个解析器 HTML 逐字节差异全部是 HTML 序列化差异；它的 58 个可见文字差异则来自生成标记、原样 HTML 和个别图片/引用标签处理。
- 主要产品缺口是 **GFM 自动链接、GFM tagfilter、脚注语法和渲染约定**；markdown-it 的智能引号、URL normalize、linkify 等属于额外特性，不应和 CommonMark/GFM 核心指标混在一起判断。
- 合并两套比较口径的冲突、禁用样例和几处测试假设后，如果只按本文的“语义等价”归一化，解析器 HTML 会从 1,353 提高到约 **1,456**，可见文字会从 1,365 提高到约 **1,430**。这仍不是完整规范通过。

## 2. 分析方法

1. 对当前构建运行原有 `local_corpus` 测试，得到 1,562 例的预期 HTML、解析器实际 HTML，以及产品排版后的字形文字。
2. 在分析中额外导出每例的解析器 HTML 差异；可见文字差异使用测试生成的逐例预期/实际文本。
3. 按套件和例号把两份差异关联起来，再按以下规则归类：
   - 字形侧：删除只有渲染器才会生成的标记（有序列表编号、`☑`/`☐`、分隔线）后，如果实际文字与预期一致，就归入测试口径差异；
   - 解析器 HTML 侧：忽略格式性空白和属性顺序，统一实体转义、`<hr>`/`<hr />`、`<s>`/`<del>` 等表示，并忽略空 `<tbody>` 后，如果 DOM 语义相同，就归入序列化差异。
4. 逐例明细未随仓库提交。原始对照入口在 [src/layout/corpus.rs](../src/layout/corpus.rs#L13-L143)，官方语料、仓库说明和本地验证目录中保留了运行记录。

### 2.1 解析器 HTML 的等价归一化规则

以下差异算作“序列化或等价表示”，不算解析语义失败：

- 文本节点中的 HTML 实体写法不同，例如 `&quot;` 与 `"`；
- 开始标签之间的格式性换行和空白；
- 属性顺序、空格和自闭合写法；
- 表格对齐使用 `align="center"` 还是 `style="text-align: center"`；
- 空 `<tbody></tbody>` 是否输出；
- 删除线的 `<s>` 与 `<del>` 标签写法；
- 空元素是否写成 `<hr />`。

按这个口径，解析器 HTML 的 209 个差异分为 103 个等价差异和 106 个语义/功能差异。

## 3. 可见文字差异（197）

| 归类 | 数量 | 主要来源 |
|---|---:|---|
| 测试口径：生成标记未计入预期文字 | 65 | 有序列表编号、任务复选框、分隔线 |
| 渲染：原生 HTML 被原样显示 | 66 | `div`、`script`、`style`、处理指令、CDATA、缺少 `>` 的标签等 |
| 解析：语义/功能差异 | 59 | 智能引号、表格、linkify、URL normalize、脚注、删除线等 |
| 引用标签跨分块解析 | 3 | `ẞ`/`SS` 等 Unicode 大小写折叠和 NBSP 标签 |
| 图片占位文字 | 3 | 无 `alt` 的 `<img>` 显示“图片” |
| 表格单元格渲染 | 1 | markdown-it tables 第 27 例 |

分套件如下：

| 套件 | 可见差异 | 主要构成 |
|---|---:|---|
| commonmark-0.31.2-spec | 58 | 27 个生成标记、29 个原样 HTML、1 个图片占位、1 个引用标签 |
| cmark-gfm-spec | 59 | 29 个生成标记、28 个原样 HTML、1 个解析语义、1 个图片占位 |
| cmark-gfm-extensions | 8 | 3 个生成标记、5 个解析语义 |
| cmark-gfm-regression | 11 | 7 个解析语义、4 个原样 HTML |
| markdown-it-commonmark_extras | 15 | 6 个生成标记、5 个原样 HTML、1 个解析语义、1 个图片、2 个引用标签 |
| markdown-it-linkify | 6 | 解析语义 |
| markdown-it-normalize | 6 | 解析语义 |
| markdown-it-smartquotes | 16 | 解析语义（智能引号） |
| markdown-it-strikethrough | 7 | 解析语义 |
| markdown-it-tables | 11 | 10 个解析语义、1 个表格渲染 |

### 3.1 测试口径造成的 65 项（不是产品错误）

[src/layout/corpus.rs](../src/layout/corpus.rs#L13-L15) 只从实际字形中删除空白和 `•`；[src/layout.rs](../src/layout.rs#L1118-L1120) 的 `visible()` 则返回全部字形。于是：

- 有序列表生成的 `1.`、`2.` 等编号被计入实际文字，但预期 HTML 的文字节点里没有这些编号（浏览器由 CSS 生成序号）；
- 任务列表的 `☑`/`☐` 同理；
- 分隔线渲染成 `─────────────────`，也会被计入。

这些属于列表编号、任务框和分隔线，归因于比较器没有建模渲染器的生成标记。它们不需要改变产品行为。

### 3.2 原样显示 HTML 标签的 66 项

[src/layout.rs](../src/layout.rs#L249-L329) 的 `raw_html` 只处理一部分标签。未知标签、处理指令、CDATA 和不能形成完整标签的 HTML 会走到：

```rust
_ => self.text(&s[..s.len() - rest.len()], self.color, self.style),
```

例如 CommonMark 里的 `<div id="foo" ...>`、`<script>`、`<style>`、`<textarea>`、`<xmp>`、`<?php ...?>`、`<![CDATA[...]]>` 会直接出现在可见文字里；预期比较器只做去标签，因而不计入这些字符。这类差异集中在：

- CommonMark：29 项；
- cmark-gfm spec：28 项；
- cmark-gfm regression：4 项；
- markdown-it commonmark_extras：5 项。

这既可能是“对不支持的 HTML 显示原文”的安全策略，也可能是尚未完成的 HTML 投影。它是不是缺陷取决于产品预期：如果读取器要模拟浏览器的可见文本，就应该隐藏标签；如果要对不支持的结构显示原文，就需要在测试口径中明示这一策略。当前文档 [RENDERING.md](RENDERING.md) 已说明 HTML 只支持部分文字投影。

### 3.3 解析语义造成的 59 项

其中 46 项来自 markdown-it 专项：

- smartquotes：16
- tables：10
- strikethrough：7
- linkify：6
- normalize：6
- commonmark_extras：1

另外 13 项来自 cmark-gfm 套件：

- cmark-gfm spec：1（tagfilter）
- cmark-gfm extensions：5
- cmark-gfm regression：7

这批差异与下面的解析器缺口有关。脚注尤其有两个独立来源：解析层使用旧脚注语法；渲染层还在 [src/layout.rs](../src/layout.rs#L599-L604) 把引用固定显示成 `[label]`，而不是规范 HTML 中的上标数字。因此只升级解析器也不足以消除脚注字形差异。

### 3.4 其余 7 项

- **引用标签 3 项**：`[ẞ]` 与 `[SS]: /url`、带组合点的 Unicode 标签、包含 NBSP 的标签。跨分块渲染调用 [src/structure.rs](../src/structure.rs#L658-L679) 的 `definition()`，其回退匹配用 `to_uppercase()` 和 `split_whitespace()`，与 CommonMark 要求的 Unicode case fold/空白处理不一致；结果出现一边已解析成链接却显示方括号，或一边本应是字面方括号却被解析掉。
- **图片占位 3 项**：[src/layout.rs](../src/layout.rs#L292) 对没有 `alt` 的 HTML `<img>` 使用“图片”兜底；部分 Markdown 图片的 `alt` 文字也会进入字形，但预期 HTML 去标签后没有这些文字。
- **表格单元格 1 项**：markdown-it tables 第 27 例，转义管道符在代码单元格中呈现不一致。

## 4. 解析器 HTML 差异（209）

| 套件 | HTML 差异 | 等价差异 | 语义/功能差异 |
|---|---:|---:|---:|
| commonmark-0.31.2-spec | 22 | 22 | 0 |
| cmark-gfm-spec | 52 | 30 | 22 |
| cmark-gfm-extensions | 26 | 16 | 10 |
| cmark-gfm-regression | 8 | 0 | 8 |
| markdown-it-commonmark_extras | 15 | 10 | 5 |
| markdown-it-linkify | 13 | 0 | 13 |
| markdown-it-normalize | 13 | 0 | 13 |
| markdown-it-smartquotes | 19 | 3 | 16 |
| markdown-it-strikethrough | 11 | 4 | 7 |
| markdown-it-tables | 30 | 18 | 12 |
| **合计** | **209** | **103** | **106** |

这 106 个语义/功能差异可分为：

- **66 个 markdown-it 专项**：smartquotes 16、linkify 13、normalize 13、strikethrough 7、tables 12、commonmark_extras 5。
- **40 个 cmark-gfm 系列**：cmark-gfm spec 22、extensions 10、regression 8。

### 4.1 CommonMark 0.31.2 没有发现解析器语义失败

CommonMark 套件的 22 个解析器 HTML 差异全部属于第 2.1 节的序列化等价项。例如：

- 文本中的引号写成 `&quot;` 或 `"`；
- `<li><div>` 与 `<li>\n<div>` 的换行；
- 属性/空元素的序列化形式。

因此，以 CommonMark 0.31.2 的 HTML DOM 语义看，当前 pulldown-cmark 配置在 652 例上没有发现解析器语义差异。CommonMark 的 58 个字形差异由生成标记、原样 HTML、图片占位和引用标签构成，不是 Markdown 解析错误。

### 4.2 cmark-gfm 的 40 个语义差异

其中 **9 个是两套官方样例自身冲突**。相同的 Markdown 在 CommonMark 0.31.2 套件与 cmark-gfm 套件中要求不同的 HTML。例如：

```markdown
__foo, __bar__, baz__
```

- CommonMark 0.31.2 期望 `<strong>foo, <strong>bar</strong>, baz</strong>`；
- cmark-gfm 样例期望 `<strong>foo, bar, baz</strong>`。

pulldown-cmark 输出与 CommonMark 0.31.2 一致。类似的嵌套强调样例还有 `**foo **bar****`、`****foo****` 等，共 9 例。一个解析器无法同时满足这两套冲突的预期，修哪一边属于基准选择问题。

扣除这 9 个冲突后还有 31 个 cmark-gfm 差异，集中在：

- **GFM 自动链接和邮箱地址**：cmark-gfm spec 中标为 `autolink` 的 11 个例子全部解析 HTML 不一致。这些例子的可见文字仍然一致，因为它们只是没有生成 `<a>` 标签，地址文本本身还在；所以它们不出现在可见文字差异里，但会影响链接交互。
- **GFM tagfilter**：例如 `<script>`、`<style>`、`<xmp>`、`<title>` 等不被转义为文本，而是原样保留，cmark-gfm 样例要求过滤。
- **脚注**：当前使用旧脚注语法，cmark-gfm 样例使用 GitHub 风格脚注；相关部分还受渲染层 `[label]` 显示方式影响。
- **表格和回归样例**：包含 HTML 表格对齐属性、表格边界、EOL/CR 处理和部分 HTML 块处理等。

### 4.3 markdown-it 专项的 66 个语义差异

这些大多是 markdown-it 扩展行为，不是 CommonMark/GFM 核心要求：

- **smartquotes**：`Options::ENABLE_SMART_PUNCTUATION` 没有被启用；
- **linkify**：pulldown-cmark 0.13.6 没有 linkify/GFM 自动链接字面量支持；
- **normalize**：markdown-it 会做百分号编码、国际化域名转 Unicode 等 URL 规范化，当前实现没有；
- **strikethrough**：markdown-it 对四重波浪线、嵌套删除线等有专门规则，pulldown-cmark 的 `<del>` 语义不同；
- **tables**：除 18 个序列化差异外，还有表格边界、空表头、列表与表格优先级等语义差异；
- **commonmark_extras**：代码围栏语言类名、智能引号、特殊图片换行、blockquote 规则等差异。

是否支持这些扩展应由产品范围决定。把它们和 CommonMark/GFM 核心一致性放在同一个通过率里，会掩盖真正的核心缺口。

## 5. 测试程序和环境问题

除了产品行为，比较程序本身也有几处会把结果算低：

1. **同一套选项跑全部套件**：`OPTIONS` 包含 GFM、表格、删除线、任务列表、旧脚注和数学，但没有按套件使用不同配置；markdown-it 的 smartquotes 开关未启用，linkify、normalize 也没有对应实现。这也是 66 个 markdown-it 语义差异的主要背景。
2. **cmark-gfm 的标签没有参与调度**：样例头包含 `autolink`、`table`、`disabled`、`tagfilter`、`footnotes` 等标签，但 `pairs()` 只看是否含 `example`，没有跳过 `disabled` 样例。cmark-gfm 中还有 `<IGNORE>` 期望输出，当前也会被计入失败。
3. **HTML 精确字节比较**：cmark-gfm 用 `align` 属性、cmark-gfm 表格有换行、pulldown-cmark 用 `style` 属性等，都被逐字节比较计为失败；这些多数不影响产品自己的排版。
4. **比较器不模拟浏览器/HTML 语义**：`reference_text()` 只是去标签并解码五种常见实体，既不会生成列表序号、任务框和分隔线，也不隐藏脚本/样式内容。它适合做粗略诊断，不适合单独作为完整一致性结论。

pulldown-cmark 0.13.6 的 `ENABLE_GFM` 只启用 blockquote alert；它不提供自动链接字面量和 tagfilter。这是库能力限制，不是参数没打开就能修好的。脚注方面，库中同时有旧的 `ENABLE_OLD_FOOTNOTES` 和新的、GitHub 兼容的 `ENABLE_FOOTNOTES`；当前代码选了前者。

## 6. 建议的处理顺序

### 6.1 先修正测量

1. 按套件配置解析选项，并把 CommonMark/GFM 核心套件和 markdown-it 扩展套件分开报告。
2. 跳过 `disabled` 样例和 `<IGNORE>` 结果。
3. 解析器 HTML 用结构化等价比较，不再逐字节比较。
4. 可见文字比较应把列表编号、任务框、分隔线算进去，或者明确从实际字形中区分并排除这些生成标记。
5. 明确原生 HTML 的产品策略：是浏览器式隐藏，还是显示原文；然后让预期文本和产品行为一致。

完成这些测量修正后，按本文规则估计解析器 HTML 可以到约 1,456/1,562，可见文字可以到约 1,430/1,562；后续再处理真正的功能缺口。

### 6.2 再补产品能力

优先级从高到低：

1. **原生 HTML 的投影策略**：决定是否继续隐藏/处理不支持的标签；这是最大的可见差异来源（66 项）。
2. **GFM 自动链接/邮箱和 tagfilter**：自动链接是明确的 GFM 能力缺口；tagfilter 影响原始 HTML 的安全渲染。
3. **脚注**：切换到 GFM 兼容的脚注语法，并统一渲染层的脚注显示；否则解析与字形两层都难以收敛。
4. **跨分块引用标签规范化**：让 `definition()` 的回退匹配遵循 CommonMark 的 Unicode case fold 和空白规则。
5. **表格及图片兜底细节**：处理表格单元格边界、无 `alt` 图片的占位文字策略。
6. **可选扩展**：智能引号、URL normalize、linkify 等由产品范围决定，作为独立功能项，不混入核心基线。

### 6.3 冲突样例

CommonMark 0.31.2 和 cmark-gfm 对嵌套强调的 9 个样例要求不同。需要选择目标规范版本，或对冲突样例保留两套预期并分别报告，不能把两者都作为同一个“必须通过”的集合。

## 7. 结论

- 当前“完整 CommonMark/GFM 一致性尚未达到”仍然成立，但 197/209 不是同等质量的 197/209 个产品缺陷：其中有测试口径和序列化噪声，有规范样例冲突，也有真正的 GFM/渲染缺口。
- **CommonMark 0.31.2 的解析器语义已基本对齐**；接下来的主要工作应放在 GFM 自动链接/tagfilter/脚注、原生 HTML 投影策略，以及引用标签规范化。
- 测试本身应先拆分核心/扩展、修正生成标记和 HTML 等价比较；否则后续每轮修复都很难判断收益来自产品改进还是口径变化。

本报告只做差异归因，不包含实现改动。

相关文档：[验收契约](ACCEPTANCE.md)、[渲染验证与性能记录](RENDERING.md)、[Windows 实机验证结果与问题清单](VALIDATION.md)、[Windows 修复跟进](WINDOWS_FIXES.md)、[构建与测试](BUILD.md)。
