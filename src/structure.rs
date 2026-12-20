use crate::{
    index::{Block, Records},
    source::{Source, scan},
};
use std::io;
pub const SLICE: u16 = 17;
pub const ORDERED: u16 = 18;
const ANCHOR: u16 = 19;
pub const RULE: u16 = 20;
pub const INDENTED: u16 = 21;

// Recognize only a closed, key-bearing front matter header within a single
// bounded prefix. An ordinary opening thematic break remains a rule.
fn prologue(src: &Source) -> io::Result<usize> {
    let n = src.stamp.len.min(8192) as usize;
    let page;
    let bytes = if let Some(data) = &src.data {
        &data[..n]
    } else {
        page = src.read(0, n)?;
        &page[..]
    };
    let bom = if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        3
    } else {
        0
    };
    let mut lines = bytes[bom..].split_inclusive(|b| *b == 10);
    let Some(first) = lines.next() else {
        return Ok(bom);
    };
    if first != b"---\n" && first != b"---\r\n" {
        return Ok(bom);
    }
    let mut at = bom + first.len();
    let mut key = false;
    for line in lines {
        at += line.len();
        if line.trim_ascii_end() == b"---" {
            if key && (line.ends_with(b"\n") || at as u64 == src.stamp.len) {
                return Ok(at);
            }
            break;
        }
        if !key && !line.trim_ascii().is_empty() {
            key = line.iter().position(|&c| c == b':').is_some_and(|i| {
                i > 0
                    && line[..i]
                        .iter()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            });
            if !key {
                break;
            }
        }
    }
    Ok(bom)
}

// Shared by the scanner and highlighter. Delimiters in strings or single-line
// comments cannot start a multiline comment on the next virtual row.
pub fn literal(s: &str, comment: &mut bool) -> Option<(usize, u8)> {
    if *comment || s.starts_with("/*") {
        let from = if *comment { 0 } else { 2 };
        let end = s[from..].find("*/").map(|i| from + i + 2);
        *comment = end.is_none();
        return Some((end.unwrap_or(s.len()), 3));
    }
    if s.starts_with("//") || s.starts_with('#') || s.starts_with("-- ") {
        return Some((s.find('\n').unwrap_or(s.len()), 3));
    }
    let quote = s.as_bytes()[0];
    if !matches!(quote, 34 | 39 | 96) {
        return None;
    }
    let mut escaped = false;
    for (i, b) in s.bytes().enumerate().skip(1) {
        if b == 10 || (b == quote && !escaped) {
            return Some((i + 1, 7));
        }
        escaped = b == 92 && !escaped;
    }
    Some((s.len(), 7))
}
fn scan_comments(mut line: &str, comment: &mut bool) {
    while !line.is_empty() {
        if let Some((n, _)) = literal(line, comment) {
            line = &line[n..];
        } else if let Some(i) = line.as_bytes()[1..]
            .iter()
            .position(|&b| matches!(b, 35 | 34 | 39 | 96 | 47 | 45))
        {
            line = &line[i + 1..]
        } else {
            break;
        }
    }
}
// Carry emphasis and code delimiters when a long paragraph has to be virtualized.
fn delimiters(mut state: u32, t: &str) -> u32 {
    let b = t.as_bytes();
    let mut k = 0;
    while k < b.len() {
        if b[k] == 92 && state >> 6 == 0 {
            k += 2;
            continue;
        }
        let c = b[k];
        if c == 96 {
            let run = b[k..].iter().take_while(|&&v| v == 96).count();
            let open = state >> 6;
            if open == 0 && run < 1024 {
                state |= (run as u32) << 6
            } else if open == run as u32 {
                state &= 63
            }
            k += run;
            continue;
        }
        if state >> 6 == 0 && matches!(c, 42 | 95 | 126) {
            if b.get(k + 1) == Some(&c) {
                state ^= if c == 126 {
                    4
                } else if c == 95 {
                    16
                } else {
                    1
                };
                k += 2;
                continue;
            }
            if c != 126
                && !(k > 0
                    && b[k - 1].is_ascii_alphanumeric()
                    && b.get(k + 1).is_some_and(u8::is_ascii_alphanumeric))
            {
                state ^= if c == 95 { 32 } else { 2 };
            }
        }
        k += 1;
    }
    state
}
pub const CODE: u16 = 10;
pub const HEADER: u16 = 11;
pub const CELL: u16 = 12;
pub const ALT: u16 = 13;
pub const CONT: u16 = 14;
pub const FOOT: u16 = 15;
pub const IN_COMMENT: u16 = 16;
pub struct Structure {
    pub notes: crate::notes::Notes,
    pub toc: Records,
    pub refs: Records,
    pub rows: Records,
    pub groups: Vec<usize>,
    pub estimates: Vec<i64>,
}
pub(crate) fn hash(s: &str) -> u32 {
    // Match pulldown-cmark's UniCase label lookup. NBSP is content.
    let mut state = 2166136261u32;
    for word in s.split_ascii_whitespace() {
        for b in unicase::UniCase::new(word)
            .to_folded_case()
            .bytes()
            .chain([0])
        {
            state = (state ^ b as u32).wrapping_mul(16777619);
        }
    }
    state
}
impl Structure {
    // Share the bounded reference table and its session spill file. Only
    // store the ID's byte range, never a copy of the name or the document.
    fn anchor(&mut self, at: u32, line: &str) -> io::Result<bool> {
        let Some(id) = crate::html::anchor(line) else {
            return Ok(false);
        };
        self.refs.reference(Block {
            at: at + (id.as_ptr() as usize - line.as_ptr() as usize) as u32,
            len: id.len() as u32,
            aux: hash(id),
            kind: ANCHOR,
            ..Default::default()
        })?;
        Ok(true)
    }
    fn push(&mut self, b: Block) -> io::Result<()> {
        if b.len == 0 {
            return Ok(());
        }
        let group = b.at as usize / 32768;
        while self.groups.len() <= group {
            self.groups.push(self.rows.n);
            self.estimates.push(0)
        }
        *self.estimates.last_mut().unwrap() += b.lines.max(1) as i64;
        if (1..=6).contains(&b.kind) {
            self.toc.push(Block {
                aux: self.rows.n as u32,
                ..b
            })?;
        }
        self.rows.push(b)
    }
    // Small bounded inputs can use the parser's native top-level intervals, including
    // multi-line definitions and loose lists. Large blocks go through the streaming path.
    fn exact(&mut self, text: &str, base: u32) -> io::Result<bool> {
        use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};
        let parser = Parser::new_ext(text, crate::layout::OPTIONS);
        for (label, def) in parser.reference_definitions().iter() {
            if def.span.len() > 8192 {
                return Ok(false);
            }
            self.refs.reference(Block {
                at: base + def.span.start as u32,
                len: def.span.len() as u32,
                aux: hash(label),
                ..Default::default()
            })?;
        }
        let mut depth = 0;
        for (event, range) in parser.into_offset_iter() {
            if let Event::FootnoteReference(ref label) = event {
                self.notes.record(label, base + range.start as u32, false);
            }
            if matches!(event, Event::End(_)) {
                depth -= 1;
                continue;
            }
            let root = depth == 0;
            if matches!(event, Event::Start(_)) {
                depth += 1;
            }
            if !root {
                continue;
            }
            let raw = &text[range.clone()];
            if raw.len() > 8192 || raw.lines().count() > 100 {
                return Ok(false);
            }
            let mut b = Block {
                at: base + range.start as u32,
                len: range.len() as u32,
                lines: raw.lines().count() as u16,
                ..Default::default()
            };
            match event {
                Event::Rule => b.kind = RULE,
                Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => b.kind = INDENTED,
                Event::Start(Tag::Heading { level, .. }) => b.kind = level as u16,
                Event::Start(Tag::Paragraph) if raw.starts_with('<') => {
                    // Adjacent aliases are one paragraph in CommonMark. Keep
                    // any text following its leading anchor-only lines.
                    for line in raw.split_inclusive('\n') {
                        if !self.anchor(b.at, line)? {
                            break;
                        }
                        b.at += line.len() as u32;
                        b.len -= line.len() as u32;
                        b.lines -= 1;
                    }
                }
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))) => {
                    let marker = raw.trim_start().as_bytes().first().copied().unwrap_or(0);
                    let n = raw
                        .trim_start()
                        .bytes()
                        .take_while(|&v| v == marker)
                        .count();
                    let end = raw.trim_end_matches(['\n', '\r']);
                    if let Some((_, closing)) = end.rsplit_once('\n')
                        && closing.len() - closing.trim_start_matches(' ').len() < 4
                        && closing.trim().len() >= n
                        && closing.trim().bytes().all(|v| v == marker)
                    {
                        b.len = (end.len() - closing.len()) as u32;
                    }
                    b.kind = CODE;
                    b.aux = b.at;
                }
                Event::Start(Tag::Table(_)) => {
                    let mut lines = raw.split_inclusive('\n');
                    let n = lines.next().unwrap_or("").len() + lines.next().unwrap_or("").len();
                    self.push(Block {
                        kind: HEADER,
                        len: n as u32,
                        lines: 1,
                        ..b
                    })?;
                    let mut pos = b.at + n as u32;
                    for (k, line) in lines.enumerate() {
                        self.push(Block {
                            kind: if k % 2 == 0 { CELL } else { ALT },
                            at: pos,
                            aux: b.at,
                            len: line.len() as u32,
                            lines: 1,
                        })?;
                        pos += line.len() as u32
                    }
                    continue;
                }
                Event::Start(Tag::FootnoteDefinition(name)) => {
                    self.notes.record(&name, b.at, true);
                    b.kind = FOOT;
                    b.aux = hash(&format!("^{name}"));
                    self.refs.reference(b)?;
                }
                _ => {}
            }
            self.push(b)?;
        }
        self.rows.seal()?;
        self.refs.seal()?;
        self.toc.seal()?;
        Ok(true)
    }
    // Parse a complete bounded block, not its component lines. Opening and
    // closing backtick runs can surround some candidates but not others.
    fn finish(&mut self, src: &Source, b: Block, has_notes: &mut bool) -> io::Result<()> {
        if std::mem::take(has_notes) && b.len > 0 {
            let bytes = src.read(b.at as u64, b.len as usize)?;
            let text = std::str::from_utf8(&bytes).map_err(|_| io::Error::other("无效 UTF-8"))?;
            if b.kind == SLICE {
                let mut padded = crate::layout::pad(b.aux & 65535, true);
                let n = padded.len();
                padded.push_str(text);
                padded.push_str(&crate::layout::pad(b.aux >> 16, false));
                self.notes.references(&padded, b.at, n);
            } else {
                self.notes.references(text, b.at, 0)
            }
        }
        self.push(b)
    }
    pub fn build(
        src: &Source,
        cancel: &impl Fn() -> bool,
        previews: bool,
        mut publish: impl FnMut(&mut Self, u64) -> io::Result<()>,
    ) -> io::Result<Self> {
        let big = src.stamp.tier() > 1;
        let start = prologue(src)?;
        let mut s = Self {
            notes: Default::default(),
            toc: Records::new(if big { 4096 } else { 16384 }),
            refs: Records::new(4096),
            rows: Records::new(if big { 4096 } else { 131072 }),
            groups: vec![],
            estimates: vec![],
        };
        if let Some(bytes) = &src.data
            && bytes.len() <= 100000
            // Bound native parser node pressure on punctuation-only inputs.
            && (bytes.len()<=8192 || bytes.iter().filter(|b| b.is_ascii_punctuation() || **b==10).take(8193).count()<=8192)
            && let Ok(text) = std::str::from_utf8(bytes)
        {
            if s.exact(&text[start..], start as u32)? {
                return Ok(s);
            }
            s = Self {
                notes: Default::default(),
                toc: Records::new(16384),
                refs: Records::new(4096),
                rows: Records::new(131072),
                groups: vec![],
                estimates: vec![],
            };
        }
        let mut next = if previews { 128_000u64 } else { u64::MAX };
        let mut cur = Block::default();
        let mut fence = None;
        let mut table = None;
        let mut inline = 0;
        let mut comment = false;
        let mut row_comment = false;
        let mut paragraph = false;
        let mut has_notes = false;
        let mut previous_fragment = false;
        let mut pending_def = None::<Block>;
        let mut ordered = None::<(u8, u32)>;
        scan(
            src,
            |offset, line, possible_notes| {
                if offset >= next && s.rows.n >= 2 {
                    publish(&mut s, offset)?;
                    next = offset + 16_000_000;
                }
                let skip = start.saturating_sub(offset as usize);
                if skip >= line.len() {
                    return Ok(());
                }
                let offset = offset + skip as u64;
                let line = &line[skip..];
                let continuation = previous_fragment;
                previous_fragment =
                    !line.ends_with('\n') && offset + (line.len() as u64) < src.stamp.len;
                let at = offset as u32;
                let len = line.len() as u32;
                let candidate = possible_notes && fence.is_none() && line.contains("[^");
                // ASCII alphabetic starts cannot introduce a block marker,
                // a definition, a delimiter row, or a blank. Keep the same
                // inline state and split limits as the general path.
                if paragraph
                    && cur.lines > 0
                    && cur.lines < 100
                    && cur.len + len <= 8192
                    && !continuation
                    && !previous_fragment
                    && fence.is_none()
                    && table.is_none()
                    && pending_def.is_none()
                    && line.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                {
                    ordered = None;
                    has_notes |= candidate;
                    inline = delimiters(inline, line);
                    cur.lines += 1;
                    cur.len += len;
                    return Ok(());
                }
                let t = line.trim_end_matches(['\r', '\n']);
                let trim = t.trim_start_matches(' ');
                let ch = trim.as_bytes().first().copied().unwrap_or(0);
                let marks = trim.bytes().take_while(|&c| c == ch).count();
                let delim = !continuation
                    && !previous_fragment
                    && matches!(ch, b'~' | 96)
                    && marks >= 3
                    && t.len() - trim.len() <= 3
                    && (fence.is_some() || ch != 96 || !trim[marks..].as_bytes().contains(&96));
                if let Some((c, n, op)) = fence {
                    let closing = delim && ch == c && marks >= n && trim[marks..].trim().is_empty();
                    if cur.len + len > 8192 || cur.lines >= 32 || closing {
                        if cur.len > 0 {
                            s.finish(src, cur, &mut has_notes)?;
                        }
                        cur = Block {
                            at,
                            kind: if comment { IN_COMMENT } else { CONT },
                            aux: op,
                            ..Default::default()
                        };
                        row_comment = comment;
                    }
                    if closing {
                        fence = None;
                        cur = Block::default();
                        return Ok(());
                    }
                    if comment || line.contains('/') {
                        scan_comments(line, &mut comment)
                    }
                    cur.kind = if cur.kind == CODE {
                        CODE
                    } else if row_comment {
                        IN_COMMENT
                    } else {
                        CONT
                    };
                    cur.len += len;
                    cur.lines += 1;
                    return Ok(());
                }
                if let Some(mut b) = pending_def.take() {
                    if b.len + len <= 8192 && !trim.is_empty() {
                        let raw = src.read(b.at as u64, (b.len + len) as usize)?;
                        let joined = std::str::from_utf8(&raw).unwrap_or_default();
                        let parser = pulldown_cmark::Parser::new(joined);
                        if let Some((label, def)) = parser.reference_definitions().iter().next()
                            && def.span.start < b.len as usize
                        {
                            b.len += len;
                            b.aux = hash(label);
                            s.refs.reference(b)?;
                            return Ok(());
                        }
                    }
                    cur = b;
                    paragraph = true;
                    inline = 0;
                }
                let ordinal = (!continuation && trim.len() == t.len())
                    .then(|| {
                        let n = trim.bytes().take_while(u8::is_ascii_digit).count();
                        if !(1..=9).contains(&n)
                            || !trim[n..].starts_with(". ") && !trim[n..].starts_with(") ")
                        {
                            return None;
                        }
                        let marker = trim.as_bytes()[n];
                        let number = match ordered {
                            Some((m, v)) if m == marker => v,
                            _ => trim[..n].parse::<u32>().ok()?,
                        };
                        ordered = Some((marker, number.saturating_add(1)));
                        Some(number)
                    })
                    .flatten();
                if ordinal.is_none() && !continuation && trim.len() == t.len() && !trim.is_empty() {
                    ordered = None
                }
                if let Some((head, odd)) = table {
                    if t.contains('|') && !t.trim().is_empty() && !delim {
                        if candidate {
                            s.notes.references(line, at, 0);
                        }
                        s.push(Block {
                            at,
                            len,
                            kind: if odd { ALT } else { CELL },
                            aux: head,
                            lines: 1,
                        })?;
                        table = Some((head, !odd));
                        return Ok(());
                    }
                    table = None;
                }
                if delim {
                    s.finish(src, cur, &mut has_notes)?;
                    cur = Block {
                        at,
                        len,
                        kind: CODE,
                        aux: at,
                        lines: 1,
                    };
                    fence = Some((ch, marks, at));
                    comment = false;
                    row_comment = false;
                    paragraph = false;
                    return Ok(());
                }
                if ch == b'<'
                    && !continuation
                    && !previous_fragment
                    && cur.len == 0
                    && s.anchor(at, line)?
                {
                    paragraph = false;
                    return Ok(());
                }
                if !continuation && trim.is_empty() {
                    s.finish(src, cur, &mut has_notes)?;
                    cur = Block::default();
                    paragraph = false;
                    return Ok(());
                }
                if !continuation
                    && cur.lines == 1
                    && t.contains('|')
                    && t.contains('-')
                    && trim.trim_matches('|').split('|').all(|v| {
                        let x = v.trim().trim_matches(':');
                        !x.is_empty() && x.bytes().all(|c| c == b'-')
                    })
                {
                    cur.kind = HEADER;
                    cur.len += len;
                    table = Some((cur.at, false));
                    s.finish(src, cur, &mut has_notes)?;
                    cur = Block::default();
                    return Ok(());
                }
                if !continuation
                    && cur.lines > 0
                    && paragraph
                    && matches!(ch, b'=' | b'-')
                    && marks == trim.trim_end().len()
                {
                    cur.kind = if ch == b'=' { 1 } else { 2 };
                    cur.len += len;
                    s.finish(src, cur, &mut has_notes)?;
                    cur = Block::default();
                    paragraph = false;
                    return Ok(());
                }
                if !continuation
                    && ch == b'#'
                    && marks <= 6
                    && trim[marks..].chars().next().is_none_or(char::is_whitespace)
                    && t.len() - trim.len() <= 3
                {
                    s.finish(src, cur, &mut has_notes)?;
                    cur = Block::default();
                    paragraph = false;
                    if candidate {
                        s.notes.references(line, at, 0);
                    }
                    return s.push(Block {
                        at,
                        len,
                        kind: marks as u16,
                        lines: 1,
                        ..Default::default()
                    });
                }
                if !continuation
                    && !previous_fragment
                    && let Some((label, dest)) =
                        trim.strip_prefix('[').and_then(|x| x.split_once("]:"))
                    && t.len() - trim.len() <= 3
                    && !label.is_empty()
                {
                    s.finish(src, cur, &mut has_notes)?;
                    cur = Block::default();
                    paragraph = false;
                    let foot = label.starts_with('^');
                    let b = Block {
                        at,
                        len,
                        kind: if foot { FOOT } else { 0 },
                        aux: hash(label),
                        lines: 1,
                    };
                    if !foot && dest.trim().is_empty() {
                        pending_def = Some(b);
                        return Ok(());
                    }
                    s.refs.reference(b)?;
                    if foot {
                        s.notes.record(&label[1..], at, true);
                        s.push(b)?
                    }
                    return Ok(());
                }
                let list = !continuation
                    && (ordinal.is_some()
                        || matches!(ch, b'-' | b'+' | b'*') && trim[1..].starts_with(' '));
                let split = list && t.len() == trim.len() && cur.lines >= 8
                    || cur.lines >= 100
                    || cur.len + len > 8192
                    || cur.lines > 0 && trim.starts_with("$$");
                if split {
                    let continuing =
                        paragraph && (continuation || (!list && !trim.starts_with("$$")));
                    if continuing {
                        cur.kind = SLICE;
                        cur.aux |= inline << 16;
                    }
                    s.finish(src, cur, &mut has_notes)?;
                    cur = Block::default();
                    if continuing {
                        cur.kind = SLICE;
                        cur.aux = inline;
                    }
                }
                if cur.len == 0 {
                    cur.at = at;
                    paragraph = !list && (continuation || ch != b'>');
                    if let Some(n) = ordinal {
                        cur.kind = ORDERED;
                        cur.aux = n;
                    }
                    if cur.kind != SLICE {
                        inline = 0
                    }
                }
                has_notes |= candidate;
                if paragraph {
                    inline = delimiters(inline, t)
                }
                cur.lines += 1;
                cur.len += len;
                Ok(())
            },
            cancel,
        )?;
        s.finish(src, cur, &mut has_notes)?;
        if let Some(b) = pending_def {
            s.push(b)?
        }
        s.rows.seal()?;
        s.refs.seal()?;
        s.toc.seal()?;
        Ok(s)
    }
}
/// Look up a case-sensitive HTML ID, verifying collisions against the source.
/// Traversal is newest-first, so retain the earliest exact match.
pub fn anchor_offset(src: &Source, refs: &mut Records, name: &str) -> Option<u32> {
    let key = hash(name);
    let mut n = *refs.buckets.get((key & 8191) as usize)?;
    let mut found = None;
    while n > 0 {
        let b = refs.get((n - 1) as usize);
        n = b.aux;
        if b.kind == ANCHOR
            && b.lines == (key >> 16) as u16
            && b.len as usize == name.len()
            && src.read(b.at as u64, b.len as usize).ok()? == name.as_bytes()
        {
            found = Some(b.at);
        }
    }
    found
}
pub fn definition(src: &Source, refs: &mut Records, name: &str) -> Option<String> {
    let key = hash(name);
    let mut n = *refs.buckets.get((key & 8191) as usize)?;
    let mut result = None;
    while n > 0 {
        let b = refs.get((n - 1) as usize);
        n = b.aux;
        if b.kind != 0 || b.lines != (key >> 16) as u16 {
            continue;
        }
        let text = String::from_utf8(src.read(b.at as u64, b.len as usize).ok()?).ok()?;
        let parser = pulldown_cmark::Parser::new(&text);
        // Never reinterpret rejected labels or malformed destinations with
        // a more permissive split. Keep the earliest matching definition.
        if let Some(def) = parser.reference_definitions().get(name) {
            result = Some(def.dest.to_string());
        }
    }
    result
}
