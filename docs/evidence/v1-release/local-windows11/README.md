# Windows 11 本地构建验收

此目录是 2026-12-20 在 Windows 11 x64 本地重新构建 release 附件后，与附件同源的本机验收记录。
构建命令、工具链和各文件 SHA-256 见 [local-build.txt](local-build.txt)。

- [summary.csv](summary.csv)：交付包 `acceptance.ps1 -Full` 的 30 次 bench、空闲、页签和滚动汇总。
- [SHA256SUMS.txt](SHA256SUMS.txt)：本轮验收包内六个输入文件的摘要；`MoRead.exe` 是本机构建的 `d3f5a0ea…`。
- [local-full-ps51.log](local-full-ps51.log)：Windows PowerShell 5.1 下 `acceptance.ps1 -Full` 的控制台日志，退出码 0。
- 本目录没有 `issues.txt`：Full 脚本未报告失败、缺样或超阈值项。

```text
bench-late-256 first_ms: 64.90 – 69.33 ms (5 runs)
stress p95 max: scroll 1.417 ms, tabs 2.819 ms
```

`cargo test --release --locked` 另在本机通过：61 项默认测试通过、11 项 ignored；设置 `MOREAD_MMD` 后 11 项 ignored 全部通过。
