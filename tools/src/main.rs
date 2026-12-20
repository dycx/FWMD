use std::{
    env,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::Path,
};

const GRAPHS:[&str;6]=[
"flowchart TD\n A[开始] --> B{通过?}\n B -->|是| C[完成]\n B -->|否| A",
"sequenceDiagram\n participant A as 客户端\n participant B as Server\n A->>B: 请求\n B-->>A: 完成",
"stateDiagram-v2\n [*] --> Ready\n Ready --> Busy\n Busy --> [*]",
"classDiagram\n Reader <|-- LocalReader\n Reader : +open()",
"pie title 阅读分布\n \"文档\" : 60\n \"代码\" : 40",
"gantt\n title 开发计划\n dateFormat YYYY-MM-DD\n section MVP\n Index :a1, 2026-01-01, 3d\n Render :after a1, 4d"];
fn intro(id: usize) -> String {
    let mut s = format!(
        r#"# MoRead · 阅读样本 {id:02}

[文末定义][end] 与脚注[^n]。**粗体**、*斜体*、~~删除~~、`inline`、[章节](#anchor)。

> 离线阅读 · 一段引用
>
> 第二段引用

- [x] 已完成
- [ ] 稍后阅读
  1. 嵌套列表
     - 子项

![测试图片](local.png)

行内 $E=mc^2$，$\alpha_i + \sqrt{{2}}$。

$$\frac{{1}}{{2}} + \sum_{{i=1}}^n i + \int_0^1 x^2 dx$$

```rust
fn main() {{
    println!("你好，世界");
}}
```

"#
    );
    for graph in GRAPHS {
        s.push_str(&format!("```mermaid\n{graph}\n```\n\n"));
    }
    s.push_str(
        "```mermaid\nunknownDiagram bad\n```\n\n$\\unsupported{X}$\n\n<script>never()</script>\n\n",
    );
    s
}
const END: &str =
    "\n## Anchor\n\n[end]: https://example.invalid/ \"文末定义\"\n\n[^n]: 脚注在文件末尾。\n";
const LINE:&str="视口排版与 UTF-8 中文混排验证。**Reading** English text, `code`, [跨块链接][end] 和 $x_i^2$，滚动时保持锚点。";
fn mixed(id: usize) -> String {
    let mut s = intro(id);
    s.push_str("\n## 长代码跨屏\n\n```rust\n/* comment begins\n");
    for i in 0..3000 {
        s.push_str(&format!("line {i:06} {}\n", LINE));
    }
    s.push_str("*/\nlet value = 42;\n```\n\n## 宽表\n\n|序号|A|B|C|D|E|F|G|H|I|J|K|\n|---:|---|---|---|---|---|---|---|---|---|---|---|\n");
    for i in 0..3000 {
        s.push_str(&format!("|{i}|中文|{}|C|D|E|F|G|H|I|J|K|\n", LINE));
    }
    s.push('\n');
    let count = 100000 - s.lines().count() - END.lines().count();
    for i in 0..count {
        match i % 25 {
            0 | 2 | 24 => s.push('\n'),
            1 => s.push_str(&format!(
                "{} 第 {:05} 节 · 文档 {id}\n",
                "#".repeat(1 + (i / 25) % 6),
                i / 25
            )),
            3 if i % 1000 == 3 => s.push_str("![局部图](local.png)\n"),
            3 => s.push_str("> 引用与任务列表 [链接][end]\n"),
            4 => s.push_str("- [x] 已阅读\n"),
            _ => s.push_str(&format!("- {id:02}-{i:06} {LINE}\n")),
        }
    }
    s.push_str(END);
    assert_eq!(s.lines().count(), 100000);
    assert!(
        (10_000_000..=16_000_000).contains(&s.len()),
        "{} bytes",
        s.len()
    );
    s
}
fn digest(mut h: u64, data: &[u8]) -> u64 {
    for &b in data {
        h = (h ^ b as u64).wrapping_mul(1099511628211)
    }
    h
}
fn emit(dir: &Path, out: &mut File, name: &str, chunk: &[u8], size: usize) -> io::Result<()> {
    let mut w = BufWriter::new(File::create_new(dir.join(name))?);
    let mut hash = 14695981039346656037;
    let mut lf = 0;
    for offset in (0..size).step_by(chunk.len().max(1)) {
        let b = &chunk[..(size - offset).min(chunk.len())];
        w.write_all(b)?;
        hash = digest(hash, b);
        lf += b.iter().filter(|&&a| a == 10).count();
    }
    w.flush()?;
    writeln!(out, "{name}\t{size}\t{lf}\t{hash:016x}")
}
// Same 256 MB mixed body in both cases. Move the only definitions
// between the first complete unit and EOF to exercise publication gating.
fn progressive(
    dir: &Path,
    manifest: &mut File,
    text: &str,
    size: usize,
    late: bool,
) -> io::Result<()> {
    let body = text.strip_suffix(END).unwrap().as_bytes();
    let name = if late { "late-256.md" } else { "mixed-256.md" };
    let mut writer = BufWriter::new(File::create_new(dir.join(name))?);
    let (mut hash, mut lines) = (14695981039346656037u64, 0);
    let mut append = |chunk: &[u8]| -> io::Result<()> {
        writer.write_all(chunk)?;
        hash = digest(hash, chunk);
        lines += chunk.iter().filter(|&&b| b == 10).count();
        Ok(())
    };
    let payload = size - END.len();
    for i in 0..payload / body.len() {
        append(body)?;
        if !late && i == 0 {
            append(END.as_bytes())?
        }
    }
    let filler = "\nordinary paragraph\n\n".repeat(1024);
    let mut tail = payload % body.len();
    while tail > 0 {
        let n = tail.min(filler.len());
        append(&filler.as_bytes()[..n])?;
        tail -= n;
    }
    if late {
        append(END.as_bytes())?
    }
    writer.flush()?;
    writeln!(manifest, "{name}\t{size}\t{lines}\t{hash:016x}")
}
// A deterministic RGB checkerboard, stored DEFLATE block.
fn png() -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8], v: &[u8]) {
        out.extend((v.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(v);
        let mut crc = !0u32;
        for b in kind.iter().chain(v) {
            crc ^= *b as u32;
            for _ in 0..8 {
                crc = (crc >> 1) ^ ((crc & 1).wrapping_neg() & 0xedb88320);
            }
        }
        out.extend((!crc).to_be_bytes());
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(
        &mut out,
        b"IHDR",
        &[0, 0, 0, 128, 0, 0, 0, 48, 8, 2, 0, 0, 0],
    );
    let mut d = vec![];
    for y in 0..48 {
        d.push(0);
        for x in 0..128 {
            d.extend(if (x / 16 + y / 16) % 2 == 0 {
                [34, 99, 153]
            } else {
                [117, 206, 192]
            })
        }
    }
    let n = d.len() as u16;
    let mut z = vec![120, 1, 1];
    z.extend(n.to_le_bytes());
    z.extend((!n).to_le_bytes());
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &d {
        a = (a + v as u32) % 65521;
        b = (b + a) % 65521
    }
    z.extend(d);
    z.extend(((b << 16) | a).to_be_bytes());
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}
fn verify(dir: &Path) -> io::Result<()> {
    use std::io::Read;
    let contents = fs::read_to_string(dir.join("manifest.tsv"))?;
    let mut rows = contents.lines();
    if rows.next() != Some("name\tbytes\tLF\tfnv1a64") || rows.clone().next().is_none() {
        return Err(io::Error::other("missing manifest rows"));
    }
    let mut seen = std::collections::HashSet::new();
    let mut buf = [0u8; 65536];
    for line in rows {
        let values: Vec<_> = line.split('\t').collect();
        let name = values[0];
        if values.len() != 4
            || name.is_empty()
            || name.starts_with('.')
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
            || !seen.insert(name)
        {
            return Err(io::Error::other("invalid manifest entry"));
        }
        let mut f = File::open(dir.join(name))?;
        let (mut hash, mut len, mut lf) = (14695981039346656037, 0, 0);
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash = digest(hash, &buf[..n]);
            len += n;
            lf += buf[..n].iter().filter(|&&v| v == 10).count();
        }
        if format!("{name}\t{len}\t{lf}\t{hash:016x}") != line
            || (name.starts_with("mixed-")
                && name != "mixed-256.md"
                && (lf != 100000 || !(10_000_000..=16_000_000).contains(&len)))
        {
            return Err(io::Error::other(format!("verification failed: {name}")));
        }
    }
    println!("verified_files={}", seen.len());
    Ok(())
}
#[test]
fn detect_changed_sample() {
    let dir = env::temp_dir().join(format!("moread-verify-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let manifest = dir.join("manifest.tsv");
    let mut out = File::create_new(&manifest).unwrap();
    writeln!(out, "name\tbytes\tLF\tfnv1a64").unwrap();
    emit(&dir, &mut out, "check.md", b"hello\n", 6).unwrap();
    drop(out);
    verify(&dir).unwrap();
    let sample = dir.join("check.md");
    fs::write(&sample, "other\n").unwrap();
    assert!(verify(&dir).is_err());
    fs::remove_file(sample).unwrap();
    fs::remove_file(manifest).unwrap();
    fs::remove_dir(dir).unwrap();
}
fn main() -> io::Result<()> {
    let a: Vec<_> = env::args().collect();
    let dir = Path::new(a.get(1).map(String::as_str).unwrap_or("corpus"));
    if a.get(2).is_some_and(|v| v == "--verify") {
        return verify(dir);
    }
    fs::create_dir_all(dir)?;
    if dir.read_dir()?.next().is_some() {
        return Err(io::Error::other("output directory is not empty"));
    }
    let mut out = File::create_new(dir.join("manifest.tsv"))?;
    writeln!(out, "name\tbytes\tLF\tfnv1a64")?;
    let mut save = |name: &str, v: &[u8]| emit(dir, &mut out, name, v, v.len());
    save("local.png", &png())?;
    save("acceptance.md", include_bytes!("../acceptance.md"))?;
    save("small.md", (intro(0) + END).as_bytes())?;
    save("plain.md", "普通文档\n\nOffline text.\n".as_bytes())?;
    for id in 1..=a
        .get(2)
        .map_or(Ok(5), |s| s.parse::<usize>())
        .expect("count")
    {
        save(&format!("mixed-{id:02}.md"), mixed(id).as_bytes())?;
    }
    save(
        "huge.md",
        format!(
            "**{}** [cross][end]\n\n{}{}",
            "跨页强调 abc\n".repeat(50000),
            "x".repeat(500000),
            END
        )
        .as_bytes(),
    )?;
    save(
        "boundary.md",
        format!("{}中\r\n{}\r\n", "x".repeat(65535), "y".repeat(65530)).as_bytes(),
    )?;
    save("unsafe.md",b"![parent](../outside.png)\n![remote](https://example.invalid/x)\n![file](file:///bad)\n![link](link.png)\n![bomb](bad.png)\n")?;
    save("bad.png", b"\x89PNG\r\n\x1a\nmalformed")?;
    save("invalid.md", b"a\xffb")?;
    save("empty.md", b"")?;
    if a.iter().any(|s| s == "--progressive") {
        let text = mixed(1);
        for late in [false, true] {
            progressive(dir, &mut out, &text, 256_000_000, late)?
        }
    }
    if a.iter().any(|s| s == "--large") {
        let block = format!("## Page\n\n{}\n\n", "abcdef\n".repeat(1100));
        for size in [
            15999999, 16000000, 16000001, 32000000, 64000000, 128000000, 255999999, 256000000,
            256000001,
        ] {
            emit(
                dir,
                &mut out,
                &format!("bytes-{size}.md"),
                block.as_bytes(),
                size,
            )?;
        }
    }
    Ok(())
}
#[test]
fn deterministic() {
    let s = mixed(1);
    assert_eq!(s, mixed(1));
    assert_eq!(s.matches("```mermaid").count(), 7);
    assert!(s.matches("# 第").count() > 3000);
    assert!(s.ends_with(END));
    assert_eq!(digest(14695981039346656037, b"a"), 0xaf63dc4c8601ec8c);
}

#[test]
fn same_body_only_definition_offsets_differ() {
    let dir = std::env::temp_dir().join(format!("moread-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut manifest = File::create_new(dir.join("test.tsv")).unwrap();
    let body = "text [ref][end]\n\n".to_owned() + END;
    for late in [true, false] {
        progressive(&dir, &mut manifest, &body, 2048, late).unwrap();
    }
    let early = fs::read_to_string(dir.join("mixed-256.md")).unwrap();
    let late = fs::read_to_string(dir.join("late-256.md")).unwrap();
    assert!(early.starts_with(&body));
    assert_eq!(early.len(), 2048);
    assert!(late.ends_with(END));
    assert_eq!(early.replace(END, ""), late.replace(END, ""));
    drop(manifest);
    for name in ["mixed-256.md", "late-256.md", "test.tsv"] {
        fs::remove_file(dir.join(name)).unwrap()
    }
    fs::remove_dir(dir).unwrap();
}
