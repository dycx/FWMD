//! A small subset of Markdown's HTML. No DOM, resource loading or script execution.
use pulldown_cmark::{Event, Parser};

/// Only an empty anchor on its own line can be removed from the block stream.
/// Keep the returned slice borrowed so the index can store its source range.
pub fn anchor(line: &str) -> Option<&str> {
    let s = line.trim_start_matches(' ');
    if line.len() - s.len() > 3
        || !s.get(..2)?.eq_ignore_ascii_case("<a")
        || !s[2..].starts_with([' ', '\t'])
    {
        return None;
    }
    let (key, rest) = s[2..].split_once('=')?;
    let key = key.trim();
    if !key.eq_ignore_ascii_case("name") && !key.eq_ignore_ascii_case("id") {
        return None;
    }
    let rest = rest.trim_start();
    let quote = rest.chars().next()?;
    if !matches!(quote, '"' | '\'') {
        return None;
    }
    let (id, tail) = rest[1..].split_once(quote)?;
    let close = tail.trim_start().strip_prefix('>')?.trim();
    (!id.is_empty()
        && !id.contains(['<', '>'])
        && !id.chars().any(char::is_whitespace)
        && close.eq_ignore_ascii_case("</a>"))
    .then_some(id)
}

#[derive(Clone, Copy)]
pub enum Inline {
    Break,
    Wrapper,
    Style(u8, bool),
}

/// Keep HTML styling separate from Markdown. An inner closing tag must
/// preserve styles contributed by its parent and by Markdown emphasis.
#[derive(Default)]
pub struct Styles {
    depth: [u16; 4],
    pub bits: u8,
    pub skip_until: Option<&'static str>,
}
impl Styles {
    pub fn apply(&mut self, bit: u8, closing: bool) {
        let depth = &mut self.depth[bit.trailing_zeros() as usize];
        if closing {
            *depth = depth.saturating_sub(1);
        } else {
            *depth = depth.saturating_add(1);
        }
        if *depth > 0 {
            self.bits |= bit;
        } else {
            self.bits &= !bit;
        }
    }
}

// These nine GFM tagfilter names are literal text, even if they
// include attributes. A similar prefix such as <scripture> is unrelated.
pub fn filtered(input: &str) -> bool {
    let Some(t) = input.strip_prefix('<') else {
        return false;
    };
    let t = t.strip_prefix('/').unwrap_or(t);
    let n = t.bytes().take_while(u8::is_ascii_alphabetic).count();
    n > 0
        && t.as_bytes()
            .get(n)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>' || t[n..].starts_with("/>"))
        && [
            "title",
            "textarea",
            "style",
            "xmp",
            "iframe",
            "noembed",
            "noframes",
            "script",
            "plaintext",
        ]
        .iter()
        .any(|v| t[..n].eq_ignore_ascii_case(v))
}
pub fn directive(s: &str) -> Option<&'static str> {
    if s.starts_with("<!--") {
        Some("-->")
    } else if s.starts_with("<?") {
        Some("?>")
    } else if s.starts_with("<![CDATA[") {
        Some("]]>")
    } else if s.starts_with("<!") && s.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic) {
        Some(">")
    } else {
        None
    }
}

pub fn wrapper(key: &str) -> bool {
    let key = key.strip_prefix('/').unwrap_or(key);
    key.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub fn projection(input: &str) -> Option<Inline> {
    if directive(input).is_some() {
        return Some(Inline::Wrapper);
    }
    if filtered(input) {
        return None;
    }
    let (key, _, _) = tag(input)?;
    inline(input)
        .or_else(|| (wrapper(key) && !key.eq_ignore_ascii_case("img")).then_some(Inline::Wrapper))
}

/// Use only for HTML events. Escapes and code examples stay literal.
pub fn inline(input: &str) -> Option<Inline> {
    if input.starts_with("<!--") && input.ends_with("-->") {
        return Some(Inline::Wrapper);
    }
    let (key, attrs, rest) = tag(input)?;
    if !rest.is_empty() {
        return None;
    }
    let end = key.starts_with('/');
    let name = key.strip_prefix('/').unwrap_or(key);
    let bit = match name.to_ascii_lowercase().as_str() {
        "br" if !end => return Some(Inline::Break),
        "code" | "kbd" => 2,
        "b" | "strong" => 1,
        "i" | "em" => 4,
        "s" | "del" | "strike" => 8,
        "span" | "font" | "ins" | "u" | "small" | "mark" => return Some(Inline::Wrapper),
        "a" if attrs.trim().is_empty()
            || attrs
                .trim_start()
                .split_once('=')
                .is_some_and(|(k, _)| k.trim_end().eq_ignore_ascii_case("href")) =>
        {
            return Some(Inline::Wrapper);
        }
        _ => return None,
    };
    if input.ends_with("/>") {
        Some(Inline::Wrapper)
    } else {
        Some(Inline::Style(bit, end))
    }
}

// Split an inert HTML fragment without interpreting the attribute values.
// A link destination is only text here. Dispatch is gated by a user click.
pub fn tag(input: &str) -> Option<(&str, &str, &str)> {
    let input = input.strip_prefix('<')?;
    let mut quoted = None;
    for (i, ch) in input.char_indices() {
        if let Some(q) = quoted {
            if ch == q {
                quoted = None;
            }
        } else if matches!(ch, '"' | '\'') {
            quoted = Some(ch);
        } else if ch == '>' {
            let tag = input[..i].trim_end_matches('/');
            let split = tag.find(char::is_whitespace).unwrap_or(tag.len());
            return Some((&tag[..split], &tag[split..], &input[i + 1..]));
        }
    }
    None
}
fn attribute<'a>(mut attrs: &'a str, name: &str) -> Option<&'a str> {
    while !attrs.trim_start().is_empty() {
        let a = attrs.trim_start();
        let i = a.find(|c: char| c.is_whitespace() || c == '=')?;
        if i == 0 {
            return None;
        }
        let key = &a[..i];
        attrs = a[i..].trim_start();
        let Some(value) = attrs.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let (v, rest) = if let Some(q @ ('\'' | '"')) = value.chars().next() {
            value[1..].split_once(q)?
        } else {
            value.split_at(value.find(char::is_whitespace).unwrap_or(value.len()))
        };
        if key.eq_ignore_ascii_case(name) {
            return Some(v);
        }
        attrs = rest;
    }
    None
}
pub fn alt(attributes: &str) -> Option<&str> {
    attribute(attributes, "alt")
}
pub fn href(attributes: &str) -> Option<String> {
    let raw = attribute(attributes, "href")?.trim();
    (!raw.is_empty() && raw.len() <= 8192 && !raw.contains('\0')).then(|| raw.replace("&amp;", "&"))
}

#[derive(Default)]
pub struct Families {
    stack: Vec<Option<u8>>,
    overflow: usize,
}
impl Families {
    pub fn update(&mut self, tag_text: &str, fonts: &mut crate::paint::Fonts) -> Option<u8> {
        let (key, attrs, _) = tag(tag_text)?;
        let name = key.trim_start_matches('/');
        if name.eq_ignore_ascii_case("font") || name.eq_ignore_ascii_case("span") {
            if key.starts_with('/') {
                if self.overflow != 0 {
                    self.overflow -= 1;
                } else {
                    self.stack.pop();
                }
            } else if !tag_text.ends_with("/>") {
                if self.stack.len() >= 32 {
                    self.overflow += 1;
                } else {
                    let css = attribute(attrs, "style").and_then(|s| {
                        s.rsplit(';').find_map(|pair| {
                            let (k, v) = pair.split_once(':')?;
                            k.trim().eq_ignore_ascii_case("font-family").then_some(v)
                        })
                    });
                    let value = css.or_else(|| {
                        if name.eq_ignore_ascii_case("font") {
                            attribute(attrs, "face")
                        } else {
                            None
                        }
                    });
                    let family = value.and_then(|s| {
                        s.split(',')
                            .take(8)
                            .filter_map(crate::family::named)
                            .find(|&i| fonts.available(i))
                    });
                    self.stack
                        .push(family.or_else(|| self.stack.last().copied().flatten()));
                }
            }
        }
        self.stack.last().copied().flatten()
    }
}

pub fn cjk(c: char) -> bool {
    matches!(c as u32,0x3040..=0x30ff|0x3400..=0x9fff|0xac00..=0xd7af|0xf900..=0xfaff)
}

// Only recover simple failed emphasis around punctuation beside CJK.
// Called on a literal asterisk event, never on a code or HTML event.
pub fn emphasis(t: &str, at: usize) -> Option<(std::ops::Range<usize>, usize)> {
    let left = t[..at].chars().next_back();
    if matches!(left, Some('*' | '\\')) {
        return None;
    }
    let tail = &t[at..];
    if !tail.starts_with('*') {
        return None;
    }
    let n = if tail.starts_with("**") { 2 } else { 1 };
    let start = at + n;
    let i = t[start..].find('*')?;
    let end = start + i;
    let after = t.get(end + n..)?;
    if i == 0 || !t[end..].starts_with(&tail[..n]) || after.starts_with('*') {
        return None;
    }
    let text = &t[start..end];
    if text.contains([
        '\n', '\r', '\x60', '\\', '&', '[', ']', '<', '>', '$', '~', '_',
    ]) {
        return None;
    }
    let first = text.chars().next()?;
    let last = text.chars().next_back()?;
    let punct = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
    if first.is_whitespace()
        || last.is_whitespace()
        || !(left.is_some_and(cjk) && punct(first)
            || after.chars().next().is_some_and(cjk) && punct(last))
    {
        return None;
    }
    Some((start..end, n))
}

/// Use the same entity decoding and tag rules for the bounded outline label.
/// Ordinary headings need no parser on the window's repaint path.
pub fn title(raw: &str) -> String {
    let line = raw.lines().next().unwrap_or("");
    if !line.contains(['<', '&', '\x60', '[', '*', '_', '~', '\\']) {
        return line.trim_matches('#').trim().to_owned();
    }
    let mut out = String::with_capacity(line.len());
    let mut consumed = 0;
    for (event, p) in Parser::new_ext(line, crate::layout::OPTIONS).into_offset_iter() {
        if p.end <= consumed {
            continue;
        }
        if let Event::Text(ref s) = event
            && s.as_ref() == "*"
            && let Some((r, n)) = emphasis(line, p.start)
        {
            consumed = r.end + n;
            out.push_str(&line[r]);
            continue;
        }
        match event {
            Event::InlineHtml(s) => match projection(&s) {
                Some(Inline::Break) => out.push(' '),
                Some(_) => {}
                None => out.push_str(&s),
            },
            Event::Text(s)
            | Event::Code(s)
            | Event::Html(s)
            | Event::InlineMath(s)
            | Event::DisplayMath(s) => out.push_str(&s),
            Event::FootnoteReference(s) => {
                out.push('[');
                out.push_str(&s);
                out.push(']');
            }
            _ => {}
        }
    }
    out
}
