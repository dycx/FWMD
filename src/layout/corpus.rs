//! Local-only checks. The external datasets and failure details stay outside git.
use super::{
    regressions::{indexed, visible},
    *,
};
use crate::{Reader, Tab, checks::snapshot_views, source::Source};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '•')
        .collect()
}

// Diagnostic text projection, deliberately not a browser or HTML renderer.
// Ignore tags and their quoted attributes, then decode one layer of common entities.
fn reference_text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    let mut quote = None;
    for c in html.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if c == '<' {
            tag = true
        } else if tag && matches!(c, '"' | '\'') {
            quote = Some(c)
        } else if tag && c == '>' {
            tag = false
        } else if !tag {
            out.push(c)
        }
    }
    normalize(
        &out.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&"),
    )
}

fn pairs(file: &Path) -> Vec<(String, String)> {
    let input = fs::read_to_string(file).unwrap().replace("\r\n", "\n");
    if file.extension().unwrap() == "json" {
        let rows: Vec<serde_json::Value> = serde_json::from_str(&input).unwrap();
        return rows
            .iter()
            .map(|r| {
                (
                    r["markdown"].as_str().unwrap().to_owned(),
                    r["html"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
    }
    let gfm = file
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("cmark-");
    let mut cases = vec![];
    let mut lines = input.lines();
    while let Some(line) = lines.next() {
        if if gfm {
            !line.starts_with("\x60\x60\x60") || !line.contains(" example")
        } else {
            line != "."
        } {
            continue;
        }
        let close = if gfm {
            line.split_whitespace().next().unwrap()
        } else {
            "."
        };
        let mut until = |stop: &str| {
            let mut val = String::new();
            for s in lines.by_ref() {
                if s == stop {
                    return val.replace('→', "\t");
                }
                val.push_str(s);
                val.push('\n');
            }
            panic!("unterminated example in {file:?}")
        };
        cases.push((until("."), until(close)));
    }
    cases
}

fn examples(root: &Path, fonts: &mut Fonts) {
    let mut diag = fs::File::create("runs/mmd/diff.tsv").unwrap();
    let mut total = 0;
    for name in [
        "commonmark-0.31.2-spec.json",
        "cmark-gfm-spec.txt",
        "cmark-gfm-extensions.txt",
        "cmark-gfm-regression.txt",
        "markdown-it-commonmark_extras.txt",
        "markdown-it-linkify.txt",
        "markdown-it-normalize.txt",
        "markdown-it-smartquotes.txt",
        "markdown-it-strikethrough.txt",
        "markdown-it-tables.txt",
    ] {
        let cases = pairs(&root.join(name));
        let mut html_matches = 0;
        let mut visible_matches = 0;
        for (i, (md, html)) in cases.iter().enumerate() {
            let mut actual_html = String::new();
            pulldown_cmark::html::push_html(&mut actual_html, Parser::new_ext(md, OPTIONS));
            html_matches += usize::from(actual_html == *html);
            let expected = reference_text(html);
            let mut actual = String::new();
            let mut d = indexed(md);
            fonts.cache.reset(true);
            for j in 0..d.total {
                let r = row(&mut d, j, fonts, 16, 750);
                assert!(r.h > 0, "{name} case {} row {j}", i + 1);
                actual.push_str(&normalize(&visible(&r)));
            }
            if expected == actual {
                visible_matches += 1;
            } else {
                writeln!(diag, "{name}\t{}\t{md:?}\t{expected:?}\t{actual:?}", i + 1).unwrap();
            }
        }
        println!(
            "suite={name} examples={} parser_html={html_matches} glyph_text={visible_matches}",
            cases.len()
        );
        total += cases.len();
    }
    assert_eq!(total, 1562);
}

fn documents(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let e = entry.unwrap();
        let p = e.path();
        let ty = e.file_type().unwrap();
        if ty.is_dir() {
            documents(&p, files)
        } else if ty.is_file() && p.extension().is_some_and(|ext| ext == "md") {
            files.push(p)
        }
    }
}

#[test]
#[ignore = "set MOREAD_MMD to the root of the local standards corpus"]
fn local_corpus() {
    let Some(base) = std::env::var_os("MOREAD_MMD") else {
        return;
    };
    let _session = crate::budget::reader_session();
    fs::create_dir_all("runs/mmd").unwrap();
    let root = PathBuf::from(base);
    let mut files = vec![];
    documents(&root, &mut files);
    files.sort();
    let mut fonts = Fonts::new();
    examples(&root.join("01_public_standards"), &mut fonts);
    let mut rows = 0;
    for path in &files {
        let mut doc = Doc::new(Source::open(path).unwrap(), || false).unwrap();
        let mut max_h = 0;
        let mut overflow = 0;
        for width in [900, 340] {
            fonts.cache.reset(true);
            for i in 0..doc.total {
                let r = row(&mut doc, i, &mut fonts, 16, width);
                assert!(r.h > 0, "{path:?} row {i}");
                rows += 1;
                max_h = max_h.max(r.h);
                if r.glyphs.iter().any(|g| g.x < 0 || g.x >= width) {
                    overflow += 1;
                }
            }
        }
        println!(
            "document={} rows={} max_h={max_h} out_of_bounds={overflow}",
            path.file_name().unwrap().to_string_lossy(),
            doc.total
        );
        assert_eq!(overflow, 0, "glyph origin outside column in {path:?}");
    }
    println!("documents={} layouts={rows}", files.len());
    drop(fonts);
    let mut r = Reader::default();
    snapshot_views(
        &mut r,
        "runs/mmd/empty-light.png",
        "runs/mmd/empty-dark.png",
    );
    for id in ["17_", "13_", "14_", "07_", "11_", "15b_", "20_"] {
        let path = files
            .iter()
            .find(|p| p.file_name().unwrap().to_string_lossy().starts_with(id))
            .unwrap();
        r.tabs.push(Tab {
            name: path.file_name().unwrap().to_string_lossy().into_owned(),
            path: path.clone(),
            ..Default::default()
        });
        r.active = r.tabs.len() - 1;
        r.doc = Some(Doc::new(Source::open(path).unwrap(), || false).unwrap());
        snapshot_views(
            &mut r,
            &format!("runs/mmd/{id}light.png"),
            &format!("runs/mmd/{id}dark.png"),
        );
    }
}
