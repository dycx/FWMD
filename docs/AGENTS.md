# docs/AGENTS.md — 文档读取分级与维护规范

`docs/` 下有大量历史阶段实测、审计与发布记录（含 `docs/evidence/` 下 1,000+ 原始日志与截图）。**日常增量开发和排错严禁批量扫描或通读本目录**，严格按以下三级按需查阅。

## 1. 绝对不要扫描

- `docs/evidence/**`：历史各版本（R4–R13、1.0.0、1.1.0、1.1.1、1.1.2）的原始 `.log` / `.csv` / `.tsv` / `.txt` / `.png` 证据文件（1,250+ 份，~19 MiB）。除非用户明确点名某条历史数据，**禁止列目录、grep 或读取**。

## 2. 文档分级清单

### Tier A：现行工程参考（仅在涉及对应任务时按节读取）
| 文档 | 什么时候才读 |
|---|---|
| `docs/CODEBASE_MAP.md` | 需要查 `src/main.rs` / `src/layout.rs` 段落行号、测试过滤名、脚本用途或发布清单时 |
| `docs/BUILD.md` | 需要查 macOS 压测复现、Windows `cargo-xwin` 交叉编译、ICO 重建或打包步骤时 |
| `docs/ACCEPTANCE.md` | 需要核对 Windows v1 硬性性能/内存/功能验收红线时 |
| `docs/WINDOWS_ACCEPTANCE.md` | 需要更新或执行当前预览版的 Windows 离线验收流程（打包为 `CHECKS.md`）时 |

### Tier B：1.1.x 当前特性规格（仅改动该特性时读取）
| 文档 | 对应特性 |
|---|---|
| `docs/FONT_SELECTION.md` | 1.1.0 混排塑形、`span`/`font` 本地字体与选区复制行为 |
| `docs/INLINE_CODE.md` | 1.1.1 行内代码背景与字形绘制顺序修复（Issue #1） |
| `docs/WEB_LINKS.md` | 1.1.2 单击 HTTP/HTTPS 外链打开默认浏览器与 `Shift + 单击` 复制行为 |

### Tier C：历史归档报告（日常开发与排错禁止读取）
以下均为历史版本审计、早期里程碑实测或已完成问题记录；**除非用户明确要求回溯历史基线或引用旧结论，一律跳过**：
- `docs/RELEASE_1.0.md`、`docs/V1.md`、`docs/V1_WINDOWS_AUDIT.md`、`docs/VALIDATION.md`
- `docs/WINDOWS_FIXES.md`、`docs/CONFORMANCE.md`、`docs/FONT_RENDERING_AUDIT.md`
- `docs/RENDERING.md`、`docs/PROGRESSIVE.md`、`docs/OPTIMIZATION.md`、`docs/RESULTS.md`

## 3. 文档维护约定

- 增量修 Bug 或做小功能时，**不要修改 Tier C 历史文档**。
- 仅在用户明确要求记录新特性/发布预览版时，才新增简短的单一主题文档并按需同步 `README.md` 与 `docs/WINDOWS_ACCEPTANCE.md`。
- 若新增了核心模块、重构了 `src/main.rs`/`src/layout.rs` 大段结构或变更了构建脚本，顺手更新 `docs/CODEBASE_MAP.md` 与根目录 `AGENTS.md` 的对应条目，保持索引新鲜。
