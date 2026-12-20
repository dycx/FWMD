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

mod equiv;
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

fn pairs(file: &Path) -> Vec<(String, String, String)> {
    let input = fs::read_to_string(file).unwrap().replace("\r\n", "\n");
    if file.extension().unwrap() == "json" {
        let rows: Vec<serde_json::Value> = serde_json::from_str(&input).unwrap();
        return rows
            .iter()
            .map(|r| {
                (
                    r["markdown"].as_str().unwrap().to_owned(),
                    r["html"].as_str().unwrap().to_owned(),
                    String::new(),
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
        let tags = line.split_once(" example").map_or("", |(_, t)| t).trim();
        cases.push((until("."), until(close), tags.to_owned()));
    }
    cases
}

// Independent parser profiles. Reader output always uses product settings.
fn profile(name: &str, tags: &str) -> Options {
    if name.starts_with("commonmark-") {
        return Options::empty();
    }
    if name.starts_with("cmark-") && !name.contains("extensions") {
        return tags.split_whitespace().fold(Options::empty(), |o, t| {
            o | match t {
                "footnotes" => Options::ENABLE_FOOTNOTES,
                "table" => Options::ENABLE_TABLES,
                "strikethrough" => Options::ENABLE_STRIKETHROUGH,
                _ => Options::empty(),
            }
        });
    }
    if name.contains("extensions") {
        return Options::ENABLE_TABLES
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS;
    }
    if name.contains("commonmark_extras") {
        return Options::empty();
    }
    Options::ENABLE_SMART_PUNCTUATION | Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH
}

// The application paints literal text for filtered names. Only this
// test adapter serializes their leading angle bracket for cmark fixtures.
fn tagfilter(input: &str) -> String {
    let mut out = String::new();
    let mut pos = 0;
    for (at, _) in input.match_indices('<') {
        if html::filtered(&input[at..]) {
            out.push_str(&input[pos..at]);
            out.push_str("&lt;");
            pos = at + 1;
        }
    }
    out.push_str(&input[pos..]);
    out
}
fn profiled_html(md: &str, name: &str, tags: &str) -> String {
    let mut out = String::new();
    let parser = Parser::new_ext(md, profile(name, tags));
    let auto = tags.split_whitespace().any(|t| t == "autolink")
        || name.contains("extensions")
        || name.contains("linkify");
    let events = crate::gfm::links(md, parser.into_offset_iter(), auto);
    let filter = name.contains("extensions") || tags.split_whitespace().any(|v| v == "tagfilter");
    pulldown_cmark::html::push_html(
        &mut out,
        events.map(|(e, _)| match e {
            E::InlineHtml(s) if filter => E::InlineHtml(tagfilter(&s).into()),
            E::Html(s) if filter => E::Html(tagfilter(&s).into()),
            e => e,
        }),
    );
    out
}

fn body(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[test]
fn generated_markers_are_not_source_text() {
    let _session = crate::budget::reader_session();
    let mut d = indexed("1. 一\n2. 二\n\n- [ ] 待办\n\n原文 1. ☑ • ───\n");
    let mut f = Fonts::new();
    let mut t = String::new();
    for i in 0..d.total {
        t.extend(
            row(&mut d, i, &mut f, 16, 700)
                .glyphs
                .iter()
                .filter(|m| !m.generated)
                .map(|m| m.ch),
        );
    }
    assert_eq!(body(&t), "一二待办原文1.☑•───");
}
fn examples(root: &Path, fonts: &mut Fonts) {
    let mut profile_diff = fs::File::create("runs/mmd/profile.tsv").unwrap();
    let mut all = 0;
    let mut skipped = 0;
    let mut semantic = 0;
    let mut projected = 0;
    let mut legacy_html = 0;
    let mut legacy_text = 0;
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
        let mut covered = (0, 0);
        let mut html_matches = 0;
        let mut visible_matches = 0;
        let (mut used, mut equiv_count, mut text_count) = (0, 0, 0);
        for (i, (md, html, tags)) in cases.iter().enumerate() {
            let mut actual_html = String::new();
            pulldown_cmark::html::push_html(&mut actual_html, Parser::new_ext(md, OPTIONS));
            html_matches += usize::from(actual_html == *html);
            let expected = reference_text(html);
            let mut actual = String::new();
            let mut content = String::new();
            let mut targets = Vec::new();
            let mut d = indexed(md);
            fonts.cache.reset(true);
            for j in 0..d.total {
                let r = row(&mut d, j, fonts, 16, 750);
                assert!(r.h > 0, "{name} case {} row {j}", i + 1);
                actual.push_str(&normalize(&visible(&r)));
                targets.extend(r.links.iter().map(|l| l.3.clone()));
                content.extend(r.glyphs.iter().filter(|m| !m.generated).map(|m| m.ch));
            }
            if expected == actual {
                visible_matches += 1;
            } else {
                writeln!(diag, "{name}\t{}\t{md:?}\t{expected:?}\t{actual:?}", i + 1).unwrap();
            }
            // Keep the 1,562 legacy checks (including disabled examples)
            // above so a diagnostic change cannot masquerade as a fix.
            if tags.split_whitespace().any(|v| v == "disabled") || html.trim() == "<IGNORE>" {
                skipped += 1;
                continue;
            }
            used += 1;
            let expected_tokens = equiv::tokens(html);
            let reader_expected: String = expected_tokens
                .iter()
                .filter_map(|t| match t {
                    equiv::Token::Text(s) => Some(s.as_str()),
                    _ => None,
                })
                .collect();
            let compared = profiled_html(md, name, tags);
            let same = equiv::tokens(&compared) == expected_tokens;
            let text_ok = body(&content) == body(&reader_expected);
            if name == "cmark-gfm-spec.txt" && tags == "autolink" {
                covered.0 += 1;
                let hrefs: Vec<_> = expected_tokens
                    .iter()
                    .filter_map(|t| match t {
                        equiv::Token::Tag(k, attrs) if k == "a" => {
                            attrs.iter().find(|a| a.0 == "href").map(|a| a.1.clone())
                        }
                        _ => None,
                    })
                    .collect();
                assert!(same && text_ok, "autolink case {}", i + 1);
                assert_eq!(targets, hrefs, "hit targets case {}", i + 1);
            }
            if name == "cmark-gfm-spec.txt" && tags == "tagfilter" {
                covered.1 += 1;
                assert!(
                    same && text_ok && targets.is_empty(),
                    "filter case {}",
                    i + 1
                );
            }
            equiv_count += usize::from(same);
            text_count += usize::from(text_ok);
            if !same || !text_ok {
                writeln!(profile_diff,"{name}\t{}\t{tags}\t{same}\t{text_ok}\t{md:?}\t{html:?}\t{compared:?}\t{reader_expected:?}\t{content:?}",i+1).unwrap();
            }
        }
        if name == "cmark-gfm-spec.txt" {
            assert_eq!(covered, (11, 1));
        }
        if name.starts_with("commonmark-") {
            assert_eq!(equiv_count, 652);
        }
        all += used;
        semantic += equiv_count;
        projected += text_count;
        legacy_html += html_matches;
        legacy_text += visible_matches;
        println!("profile={name} active={used} equivalent={equiv_count} body={text_count}");
        println!(
            "suite={name} examples={} parser_html={html_matches} glyph_text={visible_matches}",
            cases.len()
        );
        total += cases.len();
    }
    println!("raw={total} parser_html={legacy_html} glyph_text={legacy_text}");
    println!("active={all} skipped={skipped} equivalent={semantic} body={projected}");
    assert_eq!((total, all, skipped), (1562, 1559, 3));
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
