//! Test-only comparison of HTML fragments. Keep token order, attributes,
//! inline whitespace, and preformatted text. This is not a browser DOM.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Token {
    Tag(String, Vec<(String, String)>),
    Text(String),
    Opaque(String),
}

fn decode(input: &str) -> String {
    let mut s = input;
    let mut out = String::new();
    while let Some((left, tail)) = s.split_once('&') {
        out.push_str(left);
        s = tail;
        if let Some((entity, rest)) = s.split_once(';') {
            let ch = match entity {
                "quot" => Some('"'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => entity
                    .strip_prefix('#')
                    .and_then(|n| {
                        if let Some(hex) = n.strip_prefix(['x', 'X']) {
                            u32::from_str_radix(hex, 16).ok()
                        } else {
                            n.parse().ok()
                        }
                    })
                    .and_then(char::from_u32),
            };
            if let Some(c) = ch {
                out.push(c);
                s = rest;
                continue;
            }
        }
        out.push('&');
    }
    out.push_str(s);
    out
}

fn attrs(mut s: &str) -> Option<Vec<(String, String)>> {
    let mut attrs = Vec::new();
    loop {
        s = s.trim_start();
        if s.is_empty() {
            break;
        }
        let n = s
            .find(|c: char| c.is_ascii_whitespace() || c == '=')
            .unwrap_or(s.len());
        if n == 0 {
            return None;
        }
        let mut name = s[..n].to_ascii_lowercase();
        s = s[n..].trim_start();
        let mut value = String::new();
        if let Some(t) = s.strip_prefix('=') {
            s = t.trim_start();
            let first = s.chars().next()?;
            if matches!(first, '"' | '\'') {
                let (v, rest) = s[1..].split_once(first)?;
                value = decode(v);
                s = rest;
            } else {
                let n = s.find(char::is_whitespace).unwrap_or(s.len());
                value = decode(&s[..n]);
                s = &s[n..];
            }
        }
        if name == "style"
            && let Some((property, v)) = value.trim_end_matches(';').split_once(':')
            && property.trim() == "text-align"
            && matches!(v.trim(), "center" | "left" | "right")
        {
            name = "align".into();
            value = v.trim().into();
        }
        if matches!(name.as_str(), "disabled" | "checked") {
            value.clear();
        }
        attrs.push((name, value));
    }
    attrs.sort();
    Some(attrs)
}

pub(super) fn tokens(mut s: &str) -> Vec<Token> {
    use Token::*;
    let mut out = Vec::new();
    let mut literal = 0usize;
    while !s.is_empty() {
        if s.starts_with("<!--") || s.starts_with("<?") || s.starts_with("<![CDATA[") {
            let stop = if s.starts_with("<!--") {
                "-->"
            } else if s.starts_with("<?") {
                "?>"
            } else {
                "]]>"
            };
            let n = s.find(stop).map_or(s.len(), |n| n + stop.len());
            out.push(Opaque(s[..n].into()));
            s = &s[n..];
            continue;
        }
        if let Some((key, a, rest)) = crate::html::tag(s)
            && !key.is_empty()
            && let Some(attrs) = attrs(a)
        {
            let mut name = key.to_ascii_lowercase();
            if name == "s" {
                name = "del".into();
            }
            if name == "/s" {
                name = "/del".into();
            }
            match name.as_str() {
                "pre" | "code" => literal += 1,
                "/pre" | "/code" => literal = literal.saturating_sub(1),
                _ => {}
            }
            if name == "/tbody"
                && attrs.is_empty()
                && matches!(out.last(),Some(Tag(k,v)) if k=="tbody" && v.is_empty())
            {
                out.pop();
            } else {
                out.push(Tag(name, attrs));
            }
            s = rest;
            continue;
        }
        let n = s
            .char_indices()
            .skip(1)
            .find(|(_, c)| *c == '<')
            .map_or(s.len(), |v| v.0);
        let t = &s[..n];
        if literal > 0 || !t.contains('\n') || !t.trim().is_empty() {
            out.push(Text(decode(t)));
        }
        s = &s[n..];
    }
    out
}

#[test]
fn equivalent_markup_keeps_meaningful_differences() {
    assert_eq!(tokens("<s>&quot;</s>\n<hr />"), tokens("<del>\"</del><hr>"));
    assert_eq!(
        tokens("<th a='1' align='left'>a</th><tbody>\n</tbody>"),
        tokens("<th style='text-align:left;' a=\"1\">a</th>")
    );
    for (a, b) in [
        ("<a href='a'>v</a>", "<a href='b'>v</a>"),
        ("<code>\n</code>", "<code></code>"),
        ("a b", "ab"),
        ("&amp;lt;", "&lt;"),
        ("<b>a</b>", "a"),
        ("<input checked>", "<input>"),
    ] {
        assert_ne!(tokens(a), tokens(b));
    }
}
