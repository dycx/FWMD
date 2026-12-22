# 墨阅 1.1 预览版 · 离线复测页

## 引用与列表

> 引用段落
> - 引用项一
> - 引用项二

> 引用背景应在本行结束。
- [x] 复选框在正文下方
- 普通列表回到左边距

## 地址与表格

单击前两处网址时，系统默认浏览器应打开对应网页。按住 Shift 单击可只复制网址。第三处邮箱地址只复制，不启动邮件程序。离线测试可在查找框中粘贴核对地址。

1. www.example.org。
2. (https://example.org/help(a))
3. reader+test@example.org

[Markdown 链接](https://example.org/a?x=1&y=2#part) 和 <a href="https://example.org/a?x=1&amp;y=2#part">HTML 链接</a> 指向相同页面。

| 语法 | 预期 |
| --- | ---: |
| `a\|b` | 一个单元格 |
| 自动链接 | www.example.org |

## 引用、脚注与 HTML

[ẞ] 与 [SS] 都应跳到上方章节。第一次出现的脚注[^second]先编号，另一个[^first]排第二。再点一次[^second]，编号相同。点击定义序号应返回首次引用。

这段有 <strong>加粗</strong>、<em>斜体</em>、<code>行内代码</code> 和 <span>普通文字</span>。

<script>这行标签按字面显示，不执行。</script>

> [!NOTE]
> 有引号的属性与 `<code>` 示例应保留各自的显示语义。

## 脚注原文

[^first]: 我是第二条引用。
[^second]: 我是第一条引用。

[SS]: #引用与列表
