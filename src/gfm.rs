//! GFM literal links on plain Markdown text events only. Emit ordinary
//! link events with byte ranges, so wrapping and hit testing share one path.
use pulldown_cmark::{Event as E, LinkType, Tag as T, TagEnd as End};
use std::ops::Range;

fn local(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b".-_+".contains(&b)
}

fn url_end(s: &str, scheme: usize) -> Option<usize> {
    let host = &s[scheme..];
    let host_end = host
        .find(|c: char| {
            c.is_whitespace()
                || (c.is_ascii() && !c.is_ascii_alphanumeric() && !matches!(c, '.' | '-' | '_'))
        })
        .unwrap_or(host.len());
    let domain = host[..host_end].trim_end_matches('.');
    let mut parts = domain.rsplit('.');
    let last = parts.next()?;
    let prev = parts.next();
    if last.is_empty()
        || last.contains('_')
        || (scheme == 0 && prev.is_none())
        || prev.is_some_and(|x| x.is_empty() || x.contains('_'))
        || parts.any(|x| x.is_empty())
    {
        return None;
    }
    let mut end = s
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '\0'))
        .unwrap_or(s.len());
    end = s[..end]
        .trim_end_matches(['，', '。', '；', '：', '！', '？', '、', '）', '”', '’'])
        .len();
    let mut unmatched = s[..end].bytes().fold(0i32, |n, b| match b {
        b')' => n + 1,
        b'(' => n - 1,
        _ => n,
    });
    while end > scheme {
        match s.as_bytes()[end - 1] {
            b'?' | b'!' | b'.' | b',' | b':' | b'*' | b'_' | b'~' => end -= 1,
            b')' if unmatched > 0 => {
                end -= 1;
                unmatched -= 1;
            }
            b';' => {
                let n = s[..end - 1]
                    .bytes()
                    .rev()
                    .take_while(u8::is_ascii_alphabetic)
                    .count();
                if n == 0 || end < n + 2 || s.as_bytes()[end - 2 - n] != b'&' {
                    break;
                }
                end -= n + 2;
            }
            _ => break,
        }
    }
    (end > scheme).then_some(end)
}

fn address(s: &str) -> Option<usize> {
    let n = s.bytes().take_while(|b| local(*b)).count();
    let domain = s[n..].strip_prefix('@')?;
    let len = domain
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || b".-_".contains(b))
        .count();
    let host = domain[..len].trim_end_matches('.');
    if n == 0
        || !host.contains('.')
        || host.ends_with(['-', '_'])
        || host.split('.').any(str::is_empty)
        || domain[len..].starts_with(['@', '+'])
    {
        return None;
    }
    Some(n + 1 + host.len())
}

fn find(s: &str) -> Option<(Range<usize>, String)> {
    let bytes = s.as_bytes();
    for (i, c) in s.char_indices() {
        if !c.is_ascii() {
            continue;
        }
        let t = &s[i..];
        let prev = if i == 0 { None } else { Some(bytes[i - 1]) };
        if matches!(c, 'w' | 'W' | 'h' | 'H' | 'f' | 'F')
            && prev.is_none_or(|b| b.is_ascii_whitespace() || b"*_~(\"'".contains(&b))
            && let Some(prefix) = ["https://", "http://", "ftp://", "www."]
                .into_iter()
                .find(|p| t.get(..p.len()).is_some_and(|v| v.eq_ignore_ascii_case(p)))
            && let Some(end) = url_end(t, if prefix == "www." { 0 } else { prefix.len() })
        {
            let target = if prefix == "www." {
                format!("http://{}", &t[..end])
            } else {
                t[..end].into()
            };
            return Some((i..i + end, target));
        }
        if local(bytes[i]) && prev.is_none_or(|b| !local(b) && b != b'@') {
            let prefix = if t.starts_with("mailto:") {
                7
            } else if t.starts_with("xmpp:") {
                5
            } else {
                0
            };
            if let Some(n) = address(&t[prefix..]) {
                let mut end = n + prefix;
                if prefix == 5 && t[end..].starts_with('/') {
                    end += 1;
                    end += t[end..]
                        .bytes()
                        .take_while(u8::is_ascii_alphanumeric)
                        .count();
                }
                let url = if prefix == 0 {
                    format!("mailto:{}", &t[..end])
                } else {
                    t[..end].to_string()
                };
                return Some((i..i + end, url));
            }
        }
    }
    None
}

type Event<'a> = (E<'a>, Range<usize>);
pub fn links<'a>(
    src: &'a str,
    events: impl Iterator<Item = Event<'a>>,
    enabled: bool,
) -> impl Iterator<Item = Event<'a>> {
    let enabled = enabled
        && (src.contains('@')
            || src.contains("://")
            || src
                .as_bytes()
                .windows(4)
                .any(|s| s.eq_ignore_ascii_case(b"www.")));
    let mut input = events.peekable();
    let mut skip = 0usize;
    let mut anchor = 0usize;
    let mut code = 0usize;
    let mut remaining = 0..0;
    let mut queue = Vec::new();
    std::iter::from_fn(move || {
        loop {
            if let Some(item) = queue.pop() {
                return Some(item);
            }
            if !remaining.is_empty() {
                let range = remaining.clone();
                let Some((span, url)) = find(&src[range.clone()]) else {
                    remaining.start = remaining.end;
                    return Some((E::Text(src[range.clone()].into()), range));
                };
                let hit = range.start + span.start..range.start + span.end;
                remaining.start = hit.end;
                queue.push((E::End(End::Link), hit.clone()));
                queue.push((E::Text(src[hit.clone()].into()), hit.clone()));
                queue.push((
                    E::Start(T::Link {
                        link_type: LinkType::Autolink,
                        dest_url: url.into(),
                        title: "".into(),
                        id: "".into(),
                    }),
                    hit.clone(),
                ));
                if hit.start > range.start {
                    return Some((
                        E::Text(src[range.start..hit.start].into()),
                        range.start..hit.start,
                    ));
                }
                continue;
            }
            let (event, mut p) = input.next()?;
            // One HTML block can be delivered line by line. Borrow its
            // contiguous source span (including quoted attribute newlines).
            if let E::Html(s) = &event
                && src.get(p.clone()) == Some(&**s)
            {
                while let Some((E::Html(next), q)) = input.peek()
                    && q.start == p.end
                    && src.get(q.clone()) == Some(&**next)
                {
                    p.end = q.end;
                    input.next();
                }
                return Some((E::Html(src[p.clone()].into()), p));
            }
            if enabled {
                match &event {
                    E::Start(T::Link { .. } | T::Image { .. } | T::CodeBlock(_)) => skip += 1,
                    E::End(End::Link | End::Image | End::CodeBlock) => {
                        skip = skip.saturating_sub(1)
                    }
                    E::End(End::Paragraph | End::Heading(_) | End::Item) => {
                        anchor = 0;
                        code = 0;
                    }
                    E::InlineHtml(t) => {
                        if let Some((name, _, _)) = crate::html::tag(t) {
                            match name.to_ascii_lowercase().as_str() {
                                "a" => anchor += 1,
                                "/a" => anchor = anchor.saturating_sub(1),
                                "code" | "kbd" => code += 1,
                                "/code" | "/kbd" => code = code.saturating_sub(1),
                                _ => {}
                            }
                        }
                    }
                    E::Text(s)
                        if !s.is_empty()
                            && skip == 0
                            && anchor == 0
                            && code == 0
                            && src.get(p.clone()) == Some(&**s) =>
                    {
                        // Underscores inside a domain may be emitted as adjacent
                        // text events. Never join across an escape or formatted span.
                        while let Some((E::Text(next), q)) = input.peek()
                            && q.start == p.end
                            && src.get(q.clone()) == Some(&**next)
                        {
                            p.end = q.end;
                            input.next();
                        }
                        remaining = p;
                        continue;
                    }
                    _ => {}
                }
            }
            return Some((event, p));
        }
    })
}

#[test]
fn boundaries() {
    for (s, url) in [
        ("foo+bar@a.b.", "mailto:foo+bar@a.b"),
        ("(www.a.org/a(b)).", "http://www.a.org/a(b)"),
        ("https://a.b/x&copy;", "https://a.b/x"),
        ("ftp://x.org", "ftp://x.org"),
    ] {
        assert_eq!(find(s).unwrap().1, url);
    }
    for s in [
        "foo@a.b-",
        "a@.x",
        "a@b+c.d",
        "wordhttps://x.org",
        "www.foo_bar.net",
        "foo@bar",
    ] {
        assert!(find(s).is_none(), "{s}");
    }
}
