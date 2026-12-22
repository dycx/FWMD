pub mod selection;
use crate::family;
use crate::html::{self, Inline};
use crate::media::{self, Job, Pic};
use crate::{index::Doc, paint::*, structure::*};
use pulldown_cmark::{BrokenLink, Event as E, Options, Parser, Tag as T, TagEnd as End};
use std::rc::Rc;
pub const OPTIONS: Options = Options::from_bits_retain(
    Options::ENABLE_TABLES.bits()
        | Options::ENABLE_STRIKETHROUGH.bits()
        | Options::ENABLE_FOOTNOTES.bits()
        | Options::ENABLE_TASKLISTS.bits()
        | Options::ENABLE_GFM.bits()
        | Options::ENABLE_MATH.bits(),
);
const HEAD: [[u32; 6]; 2] = [
    [0x17334b, 0x205575, 0x156d65, 0x51448a, 0x754477, 0x596579],
    [0xa7ccff, 0x8dbbfa, 0x72d2c8, 0xc1aefa, 0xd9ade0, 0xb1bdce],
];
#[derive(Clone, Copy)]
struct Mark {
    #[cfg(test)]
    generated: bool,
    gid: u16,
    face: u8,
    width: u16,
    start: u32,
    end: u32,
    ch: char,
    x: i32,
    y: i32,
    sz: i32,
    style: u8,
    color: u8,
    at: u16,
}
struct Slot {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    job: Job,
}
struct QuoteBand {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
    accent: u8,
}
#[derive(Default)]
pub struct Row {
    text: String,
    join_next: bool,
    has_inline_code: bool,
    slots: Vec<Slot>,
    glyphs: Vec<Mark>,
    pub h: i32,
    pub kind: u16,
    quotes: Vec<QuoteBand>,
    pub label: String,
    pub at: u64,
    pub links: Vec<(i32, i32, i32, String)>,
}
struct Flow<'a> {
    fonts: &'a mut Fonts,
    family: Option<u8>,
    families: html::Families,
    r: Row,
    destinations: usize,
    size: i32,
    x: i32,
    y: i32,
    left: i32,
    right: i32,
    lh: i32,
    style: u8,
    color: u8,
    at: u16,
}
impl Flow<'_> {
    fn media(&mut self, kind: u8, text: &str, path: &std::path::Path) -> bool {
        if self.r.slots.len() >= 32
            || text.len() > 8192
            || (kind == media::IMAGE && path.as_os_str().len() > 4096)
        {
            return false;
        }
        let job = Job {
            kind,
            text: text.into(),
            root: if kind == media::IMAGE {
                path.parent().unwrap_or(std::path::Path::new("")).into()
            } else {
                Default::default()
            },
            width: (self.right - self.left).max(1),
            size: self.size,
            dark: self.fonts.dark,
        };
        let inline = kind == media::INLINE;
        let (w, h) = match self.fonts.cache.get::<Option<Pic>>(Key::Media(job.key())) {
            Some(pic) => match &**pic {
                Some(pic) => (pic.w, pic.h),
                None => return false,
            },
            None if inline => ((self.size * 4).min(job.width), self.size),
            None => (
                (self.size * 14).min(job.width),
                self.size * if kind == media::MATH { 3 } else { 6 },
            ),
        };
        if self.x > self.left && (!inline || self.x + w >= self.right) {
            self.nl()
        }
        let x = if inline {
            self.x
        } else if kind == media::IMAGE {
            self.left
        } else {
            self.left + (job.width - w) / 2
        };
        self.r.slots.push(Slot {
            x,
            y: self.y + (self.size - h).max(0),
            w,
            h,
            job,
        });
        if inline {
            self.x += w + 3;
            self.lh = self.lh.max(h + 4)
        } else {
            self.y += (h - self.lh + 4).max(0)
        }
        true
    }
    fn nl(&mut self) {
        self.r.text.push('\n');
        self.down();
    }
    fn down(&mut self) {
        self.y += self.lh;
        self.x = self.left
    }
    // On overflow, move the trailing part of a word in this run with its
    // next character if it fits. Preserve byte offsets and never move glyphs
    // belonging to an earlier link. Long tokens still wrap by character.
    fn wrap(&mut self, start: usize, ch: char, pen: f32, dx: f32) -> f32 {
        let old_y = self.y;
        self.down();
        let left = self.left as f32;
        if matches!(self.r.kind, CODE | CONT | IN_COMMENT) {
            return left;
        }
        // Keep CJK closing punctuation with its preceding ideograph within
        // this text run. Never move marks across hit targets or styles.
        if "。，、；：？！）》」』】".contains(ch)
            && let Some(prev) = self.r.glyphs[start..].last_mut()
            && prev.y == old_y
            && ('\u{3400}'..='\u{9fff}').contains(&prev.ch)
            && prev.x > self.left
            && pen - prev.x as f32 + dx <= (self.right - self.left) as f32
        {
            let advance = pen - prev.x as f32;
            prev.x = self.left;
            prev.y = self.y;
            return left + advance;
        }
        if !ch.is_ascii_graphic() {
            return left;
        }
        let run = &mut self.r.glyphs[start..];
        let split = run
            .iter()
            .rposition(|g| g.y != old_y || !g.ch.is_ascii_graphic())
            .map_or(0, |i| i + 1);
        let word = &mut run[split..];
        let Some(first) = word.first() else {
            return left;
        };
        let shift = first.x - self.left;
        if shift <= 0 || pen - shift as f32 + dx > self.right as f32 {
            return left;
        }
        for g in word {
            g.x -= shift;
            g.y = self.y;
        }
        pen - shift as f32
    }
    fn text(&mut self, s: &str, color: u8, style: u8) {
        self.r.has_inline_code |= style & 16 != 0;
        // Layout owns only this bounded row's visible text. Its UTF-8 cluster
        // ranges are separate from source offsets used by search/navigation.
        let base = self.r.text.len();
        self.r.text.push_str(s);
        let start = self.r.glyphs.len();
        let mut offset = 0;
        let mut unshaped_until = 0;
        let mut pen = self.x as f32;
        while offset < s.len() {
            let rest = &s[offset..];
            let ch = rest.chars().next().unwrap();
            let wide = ch as u32 >= 0x2e80;
            let family = self.family.unwrap_or(if style & 2 != 0 {
                family::CODE
            } else if wide {
                family::CJK
            } else {
                family::BODY
            });
            let preferred = family::id(family, style);
            if ch == '\n' || ch == '\r' {
                if ch == '\n' {
                    self.down();
                    pen = self.x as f32;
                }
                offset += 1;
                continue;
            }
            // A CJK neighbour or an absent character must not disable kerning
            // for the Latin text on either side. Round the pen only at paint.
            if !wide && !ch.is_control() && offset >= unshaped_until {
                let len = rest
                    .find(|c: char| c.is_control() || c as u32 >= 0x2e80)
                    .unwrap_or(rest.len());
                let part = &rest[..len];
                unshaped_until = offset + len;
                if len > ch.len_utf8()
                    && let Some((run, scale, id)) = self.fonts.shape(part, preferred, self.size)
                {
                    let info = run.glyph_infos();
                    // Ligatures can consume several characters. All marks of
                    // the same cluster share one logical selection interval.
                    let rtl = info
                        .first()
                        .zip(info.last())
                        .is_some_and(|(a, b)| a.cluster > b.cluster);
                    let mut k = 0;
                    let mut prev = len;
                    while k < info.len() {
                        let at = info[k].cluster as usize;
                        let mut end = k + 1;
                        while end < info.len() && info[end].cluster == info[k].cluster {
                            end += 1
                        }
                        let limit = if rtl {
                            prev
                        } else {
                            info.get(end).map_or(len, |g| g.cluster as usize)
                        };
                        prev = at;
                        let mut cluster = part[at..limit].chars();
                        let first = cluster.clone().next().unwrap_or(' ');
                        for j in k..end {
                            let letter = cluster.next().unwrap_or(first);
                            let p = run.glyph_positions()[j];
                            let gid = info[j].glyph_id as u16;
                            let advance = if gid == 0 && j > k && p.x_advance == 0 {
                                0.
                            } else if gid == 0 {
                                self.fonts.by_id(letter, self.size, preferred, 0).dx as f32
                            } else {
                                p.x_advance as f32 * scale
                            };
                            if pen + advance > self.right as f32 && pen > self.left as f32 && j == k
                            {
                                pen = self.wrap(start, letter, pen, advance);
                            }
                            self.r.glyphs.push(Mark {
                                #[cfg(test)]
                                generated: false,
                                gid,
                                face: if gid == 0 { preferred } else { id },
                                ch: letter,
                                width: ((pen + advance).round() - pen.round()).max(1.) as u16,
                                start: (base + offset + at) as u32,
                                end: (base + offset + limit) as u32,
                                x: (pen + p.x_offset as f32 * scale).round() as i32,
                                y: self.y - (p.y_offset as f32 * scale).round() as i32,
                                sz: self.size,
                                style,
                                color,
                                at: self.at.saturating_add((offset + at) as u16),
                            });
                            pen += advance;
                        }
                        k = end;
                    }
                    offset += len;
                    continue;
                }
            }
            let dx = if ch == '\t' {
                self.size * 2
            } else {
                self.fonts.by_id(ch, self.size, preferred, 0).dx
            };
            if pen + dx as f32 > self.right as f32 && pen > self.left as f32 {
                pen = self.wrap(start, ch, pen, dx as f32);
            }
            self.r.glyphs.push(Mark {
                #[cfg(test)]
                generated: false,
                gid: 0,
                face: preferred,
                ch,
                x: pen.round() as i32,
                y: self.y,
                sz: self.size,
                style,
                color,
                width: dx as u16,
                start: (base + offset) as u32,
                end: (base + offset + ch.len_utf8()) as u32,
                at: self.at.saturating_add(offset as u16),
            });
            pen += dx as f32;
            offset += ch.len_utf8();
        }
        self.x = pen.round() as i32;
    }
    fn code(&mut self, t: &str, mut comment: bool) {
        let mut rest = t;
        let mut off = self.at;
        while !rest.is_empty() {
            let first = rest.chars().next().unwrap();
            let (n, color) = if let Some(v) = literal(rest, &mut comment) {
                v
            } else if first.is_alphanumeric() || first == '_' {
                let n = rest
                    .find(|c: char| !c.is_alphanumeric() && c != '_')
                    .unwrap_or(rest.len());
                let word = &rest[..n];
                let color = match word {
                    "fn" | "return" | "let" | "mut" | "class" | "static" | "def" | "if"
                    | "else" | "for" | "while" | "import" | "from" | "use" | "as" | "pub"
                    | "function" | "const" | "struct" | "enum" | "true" | "false" | "var"
                    | "new" | "async" | "await" | "match" | "impl" | "in" | "switch" | "void"
                    | "int" | "type" | "func" | "package" | "SELECT" | "FROM" | "WHERE"
                    | "INSERT" | "flowchart" | "graph" | "sequenceDiagram" | "pie" | "gantt"
                    | "classDiagram" => 11,
                    _ if first.is_numeric() => 8,
                    _ if rest[n..].starts_with(['(', '!']) => 5,
                    _ if first.is_uppercase() => 7,
                    _ => 2,
                };
                (n, color)
            } else {
                // Keep operators such as =>, != and -> in the same run.
                let n = rest
                    .bytes()
                    .take_while(|b| b"=<>!+-&|:*".contains(b))
                    .count();
                (n.max(first.len_utf8()), 2)
            };
            self.at = off;
            self.text(&rest[..n], color, 2);
            rest = &rest[n..];
            off += n as u16;
        }
    }
    fn link_regions(&mut self, start: usize, target: &str) {
        let mut glyphs = &self.r.glyphs[start..];
        while let Some(first) = glyphs.first() {
            if self.destinations + target.len() > 256 * 1024 || self.r.links.len() >= 4096 {
                break;
            }
            let n = glyphs.iter().take_while(|g| g.y == first.y).count();
            let last = &glyphs[n - 1];
            // Do not activate a wrapped link in the empty margin after its last letter.
            let right = (last.x + i32::from(last.width)).min(self.right);
            self.r
                .links
                .push((first.x, first.y, right, target.to_owned()));
            self.destinations += target.len();
            glyphs = &glyphs[n..];
        }
    }
    fn html_anchor(&mut self, tag: &str, pending: &mut Option<(usize, String)>) {
        if let Some((key, attrs, _)) = html::tag(tag) {
            if key.eq_ignore_ascii_case("a") && !tag.ends_with("/>") {
                *pending = html::href(attrs).map(|url| (self.r.glyphs.len(), url));
            } else if key.eq_ignore_ascii_case("/a")
                && let Some((start, url)) = pending.take()
            {
                for m in &mut self.r.glyphs[start..] {
                    m.color = 5;
                }
                self.link_regions(start, &url);
            }
        }
    }
    fn raw_html(&mut self, source: &str, styles: &mut html::Styles) {
        let base = self.at;
        let mut s = source;
        let mut strong = false;
        let mut anchor = None;
        while !s.is_empty() {
            if let Some(stop) = styles.skip_until.or_else(|| html::directive(s)) {
                if let Some((_, rest)) = s.split_once(stop) {
                    styles.skip_until = None;
                    s = rest;
                    continue;
                }
                styles.skip_until = Some(stop);
                break;
            }
            self.at = base.saturating_add((source.len() - s.len()) as u16);
            if !s.starts_with('<') {
                let n = s.find('<').unwrap_or(s.len());
                let text = &s[..n];
                if !text.trim().is_empty() {
                    self.text(text, self.color, self.style | styles.bits | strong as u8);
                }
                s = &s[n..];
                continue;
            }
            let Some((key, attrs, rest)) = html::tag(s) else {
                self.text(s, self.color, self.style);
                break;
            };
            let tag = &s[..s.len() - rest.len()];
            if html::filtered(tag) {
                self.text(tag, self.color, self.style);
                s = rest;
                continue;
            }
            if styles.bits & 2 == 0 {
                self.html_anchor(tag, &mut anchor);
            }
            if let Some(inline) = html::inline(tag) {
                self.family = self.families.update(tag, self.fonts);
                match inline {
                    Inline::Break => self.nl(),
                    Inline::Style(bit, end) => styles.apply(bit, end),
                    Inline::Wrapper => {}
                }
                s = rest;
                continue;
            }
            match key.to_ascii_lowercase().as_str() {
                "img" => {
                    if let Some(value) = html::alt(attrs).filter(|v| !v.is_empty()) {
                        if self.x > self.left {
                            self.x += self.size;
                        }
                        self.at = self
                            .at
                            .saturating_add((value.as_ptr() as usize - s.as_ptr() as usize) as u16);
                        self.text(value, 5, 1);
                    }
                }
                "hr" => self.nl(),
                "tr" | "p" | "summary" | "div" => {
                    if self.x > self.left {
                        self.nl()
                    }
                    strong = key == "summary";
                }
                "th" | "td" => {
                    if self.x > self.left {
                        self.text("  ·  ", 3, 0);
                    }
                    strong = key == "th";
                }
                "/summary" | "/th" => strong = false,
                "pre" => styles.apply(2, false),
                "/pre" => styles.apply(2, true),
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    self.block_start();
                    styles.apply(1, false);
                }
                "/h1" | "/h2" | "/h3" | "/h4" | "/h5" | "/h6" => {
                    styles.apply(1, true);
                    self.block_start();
                }
                "!doctype" => {}
                "details" | "/details" | "/p" | "/div" | "table" | "/table" | "tbody"
                | "/tbody" | "thead" | "/thead" | "/td" | "/tr" | "center" | "/center" => {}
                _ if html::wrapper(key) => {}
                _ => self.text(tag, self.color, self.style),
            }
            s = rest;
        }
    }
    // A streaming row may contain multiple Markdown blocks. Never rewind
    // a nonempty line when restoring its parent container's indentation.
    fn block_start(&mut self) {
        if self.x > self.left || self.r.slots.last().is_some_and(|s| s.y + s.h > self.y) {
            self.nl();
        }
        self.x = self.left;
    }
    fn generated(&mut self, s: &str, color: u8, style: u8) {
        #[cfg(test)]
        let start = self.r.glyphs.len();
        self.text(s, color, style);
        #[cfg(test)]
        for glyph in &mut self.r.glyphs[start..] {
            glyph.generated = true;
        }
    }
    fn list_marker(&mut self, number: Option<u64>, task: Option<bool>) {
        let start = self.x;
        if let Some(checked) = task {
            self.generated(
                if checked { "☑" } else { "☐" },
                if checked { 7 } else { 3 },
                1,
            );
            self.x = start + self.size * 5 / 4;
        } else if let Some(n) = number {
            self.generated(&format!("{n}. "), 5, 0);
        } else {
            self.generated("•", 5, 32);
            self.x = start + self.size;
        }
        // Continuation lines align with the body, even for checked items.
        self.left = self.x.min((self.right - self.size * 2).max(0));
    }
    fn note(&mut self, note: &crate::notes::Note, back: bool) {
        let start = self.r.glyphs.len();
        let size = self.size;
        if !back {
            self.size = (size * 3 / 4).max(8);
        }
        let label = if back {
            format!("{}. ", note.number)
        } else {
            note.number.to_string()
        };
        if back {
            self.generated(&label, 11, 1)
        } else {
            self.text(&label, 11, 1)
        }
        self.size = size;
        if let Some(off) = note.destination(back)
            && let Some(m) = self.r.glyphs.get(start)
            && self.r.links.len() < 4096
            && self.destinations + 32 <= 256 * 1024
        {
            self.r
                .links
                .push((m.x, m.y, self.x, format!("\0note:{off}")));
            self.destinations += 32;
        }
    }
    fn markdown(&mut self, t: &str, doc: &mut Doc) {
        self.markdown_part(t, doc, 0..t.len(), None)
    }
    fn cell(&mut self, text: &str, doc: &mut Doc) {
        // A GFM cell contains inline syntax only. Keep block openers inside
        // a paragraph and clip the guard out of glyph and hit coordinates.
        if text
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_digit() || b.is_ascii_punctuation())
        {
            let guarded = format!("x {text}");
            self.markdown_part(&guarded, doc, 2..guarded.len(), None);
        } else {
            self.markdown(text, doc);
        }
    }
    fn markdown_part(
        &mut self,
        t: &str,
        doc: &mut Doc,
        clip: std::ops::Range<usize>,
        mut ordinal: Option<u64>,
    ) {
        self.family = None;
        self.families = Default::default();
        let opts = OPTIONS;
        let preview = doc.partial();
        let mut input;
        let (t, clip) = if t.as_bytes().contains(&b'^') && t.contains("[^") {
            let (prefix, missing) = doc.notes.prefix(t, preview);
            doc.waiting_for_refs |= missing;
            if prefix.is_empty() {
                (t, clip)
            } else {
                let n = prefix.len();
                input = prefix;
                input.push_str(t);
                (input.as_str(), clip.start + n..clip.end + n)
            }
        } else {
            (t, clip)
        };
        let refs = &mut doc.refs;
        let pending = std::cell::Cell::new(false);
        let cb = |b: BrokenLink<'_>| {
            let target = definition(&doc.src, refs, &b.reference);
            if preview && target.is_none() {
                pending.set(true)
            }
            target.map(|s| (s.into(), "".into()))
        };
        let parser = Parser::new_with_broken_link_callback(t, opts, Some(cb));
        let mut link = None;
        let mut anchor = None;

        let mut list = Vec::new();
        let mut quotes = Vec::new();
        let mut marker = None;
        let mut img = false;
        let mut inline_styles = html::Styles::default();
        let mut block_styles = html::Styles::default();

        let mut consumed = 0;
        for (e, p) in crate::gfm::links(t, parser.into_offset_iter(), true) {
            // A loose item can start with a Paragraph before TaskListMarker.
            // Wait for the parser's decision instead of matching "[x]" in bytes.
            if !matches!(e, E::Start(T::Paragraph))
                && let Some(number) = marker.take()
            {
                if let E::TaskListMarker(checked) = e {
                    self.list_marker(number, Some(checked));
                    continue;
                }
                self.list_marker(number, None);
            }
            // Read the preceding slice's opening tag even when the
            // opener itself is clipped. Styles are local to this flow/cell.
            if let E::InlineHtml(tag) = &e
                && !img
                && p.start < clip.end
                && let Some(projected) = html::projection(tag)
            {
                self.family = self.families.update(tag, self.fonts);
                let visible = p.start >= clip.start;
                match projected {
                    Inline::Style(bit, end) => {
                        let before = inline_styles.bits;
                        inline_styles.apply(bit, end);
                        if visible && (before ^ inline_styles.bits) & 2 != 0 {
                            self.x += 3;
                        }
                    }
                    Inline::Break if visible => self.nl(),
                    Inline::Wrapper if link.is_none() && inline_styles.bits & 2 == 0 => {
                        self.html_anchor(tag, &mut anchor);
                    }
                    Inline::Break | Inline::Wrapper => {}
                }
                continue;
            }
            // Tag open and close events refer to the entire container. Keep
            // both even when its opening delimiter belongs to the previous row.
            if p.end <= clip.start || p.start >= clip.end {
                continue;
            }
            self.at = p.start.saturating_sub(clip.start) as u16;
            match e {
                E::Text(_) if p.end <= consumed => {}
                E::Text(ref text)
                    if !img
                        && inline_styles.bits & 2 == 0
                        && text.as_ref() == "*"
                        && p.start >= clip.start
                        && let Some((span, n)) = html::emphasis(t, p.start)
                        && span.end + n <= clip.end =>
                {
                    consumed = span.end + n;
                    self.at = (span.start - clip.start) as u16;
                    self.text(
                        &t[span],
                        self.color,
                        self.style | inline_styles.bits | if n == 2 { 1 } else { 4 },
                    );
                }
                E::Start(T::Strong) => self.style |= 1,
                E::End(End::Paragraph | End::Heading(_) | End::Item) => anchor = None,
                E::End(End::Strong) => self.style &= !1,
                E::Start(T::Emphasis) => self.style |= 4,
                E::End(End::Emphasis) => self.style &= !4,
                E::Start(T::Strikethrough) => self.style |= 8,
                E::End(End::Strikethrough) => self.style &= !8,
                E::Start(T::Link { dest_url, .. }) => {
                    anchor = None;
                    self.color = 5;
                    link = Some((self.r.glyphs.len(), dest_url.into_string()));
                }
                E::End(End::Link) => {
                    if let Some((start, s)) = link.take() {
                        self.link_regions(start, &s);
                    }
                    self.color = 2
                }
                E::Start(T::Image { dest_url, .. }) => {
                    // Linked web badges already have a label. Render that
                    // text inside the enclosing link without loading a bitmap.
                    if link.is_some()
                        && (dest_url.starts_with("https://") || dest_url.starts_with("http://"))
                        && !t[p.clone()].starts_with("![]")
                    {
                        img = false;
                        continue;
                    }
                    img = true;
                    if !self.media(media::IMAGE, &dest_url, &doc.src.path) {
                        self.text("图片不可用 ", 3, 0);
                        img = false
                    }
                }
                E::End(End::Image) => img = false,
                E::Start(T::Paragraph) if !quotes.is_empty() || !list.is_empty() => {
                    self.block_start();
                }
                E::Start(T::BlockQuote(kind)) => {
                    self.block_start();
                    let (title, accent) = match kind {
                        Some(k) => {
                            use pulldown_cmark::BlockQuoteKind::*;
                            match k {
                                Note => ("Note", 5),
                                Tip => ("Tip", 7),
                                Important => ("Important", 11),
                                Warning => ("Warning", 8),
                                Caution => ("Caution", 8),
                            }
                        }
                        None => ("", 5),
                    };
                    // Stop adding decoration before pathological nesting
                    // consumes the column. Keep parsing all nested contents.
                    let band = if quotes.len() < 8 && self.right - self.left > 4 * self.size {
                        let index = self.r.quotes.len();
                        self.r.quotes.push(QuoteBand {
                            left: self.left,
                            right: self.right,
                            top: self.y,
                            bottom: self.y,
                            accent,
                        });
                        self.left += self.size;
                        self.right -= self.size;
                        self.x = self.left;
                        self.y += self.size / 2;
                        Some(index)
                    } else {
                        None
                    };
                    quotes.push(band);
                    if kind.is_some() && p.start >= clip.start {
                        self.text(title, accent, 1);
                        self.nl();
                    }
                }
                E::End(End::BlockQuote(_)) => {
                    if let Some(Some(i)) = quotes.pop() {
                        let band = &mut self.r.quotes[i];
                        band.bottom = self.y + self.lh + self.size / 4;
                        self.left = band.left;
                        self.right = band.right;
                        self.y += self.size / 2;
                    }
                }
                E::Start(T::List(n)) => {
                    let next = if list.is_empty() {
                        ordinal.take().or(n)
                    } else {
                        n
                    };
                    list.push((self.left, next));
                }
                E::End(End::List(_)) => {
                    if let Some((left, _)) = list.pop() {
                        self.left = left;
                    }
                }
                E::Start(T::Item) => {
                    if let Some((left, next)) = list.last_mut() {
                        self.left = *left;
                        self.block_start();
                        if p.start >= clip.start {
                            marker = Some(*next);
                        }
                        if let Some(n) = next {
                            *n = n.saturating_add(1);
                        }
                    }
                }
                E::Start(T::HtmlBlock) => block_styles = html::Styles::default(),
                E::Html(s) if !img && p.start >= clip.start && p.end <= clip.end => {
                    self.raw_html(&s, &mut block_styles)
                }
                E::InlineHtml(s)
                    if !img && s.get(..4).is_some_and(|v| v.eq_ignore_ascii_case("<img")) =>
                {
                    self.raw_html(&s, &mut inline_styles)
                }
                E::InlineHtml(s) | E::Html(s) | E::Text(s) if !img => {
                    let (color, style) = if inline_styles.bits & 2 != 0 {
                        (8, inline_styles.bits | 16)
                    } else {
                        (self.color, self.style | inline_styles.bits)
                    };
                    if t.get(p.clone()) == Some(&*s) {
                        self.text(
                            &t[p.start.max(clip.start)..p.end.min(clip.end)],
                            color,
                            style,
                        )
                    } else if p.start >= clip.start {
                        // Entity expansion and backslash escapes are indivisible.
                        self.text(&s, color, style)
                    }
                }
                E::FootnoteReference(s) => {
                    if let Some(note) = doc.notes.get(&s) {
                        self.note(note, false);
                    } else {
                        self.text(&t[p], self.color, self.style);
                    }
                }
                E::SoftBreak => {
                    use html::cjk;
                    if !(self.r.glyphs.last().is_some_and(|g| cjk(g.ch))
                        && t[p.end..].chars().next().is_some_and(cjk))
                    {
                        self.text(" ", self.color, 0)
                    }
                }
                E::HardBreak => self.nl(),
                E::Code(s) => {
                    self.x += 3;
                    let raw = &t[p.clone()];
                    let ticks = raw.bytes().take_while(|&v| v == 96).count();
                    let body = &raw[ticks..raw.len().saturating_sub(ticks).max(ticks)];
                    let padding = usize::from(
                        body.starts_with(' ')
                            && body.ends_with(' ')
                            && body.len() > s.len()
                            && body.trim().len() > 0,
                    );
                    let offset = p.start + ticks + padding;
                    let end = p.end.saturating_sub(ticks + padding);
                    self.at = offset.saturating_sub(clip.start) as u16;
                    if p.start >= clip.start && p.end <= clip.end {
                        self.text(&s, 8, 2 | 16)
                    } else if offset.max(clip.start) < end.min(clip.end) {
                        let part = &t[offset.max(clip.start)..end.min(clip.end)];
                        self.text(
                            &part.replace("\r\n", " ").replace(['\r', '\n'], " "),
                            8,
                            2 | 16,
                        );
                    }
                    self.x += 3;
                }
                E::DisplayMath(s) => {
                    if !self.media(media::MATH, &s, &doc.src.path) {
                        self.text(&s, 11, 0)
                    }
                }
                E::InlineMath(s) => {
                    if !self.media(media::INLINE, &s, &doc.src.path) {
                        self.text(&s, 11, 0)
                    }
                }
                E::Rule => self.generated("─────────────────", 4, 0),
                _ => {}
            }
        }
        if preview && pending.get() {
            doc.waiting_for_refs = true;
        }
    }
}
fn cells(t: &str) -> Vec<&str> {
    let line = t.trim().strip_prefix('|').unwrap_or(t.trim());
    let mut p = 0;
    let mut escape = false;
    let mut values = Vec::new();
    for (i, c) in line.char_indices() {
        if c == '|' && !escape {
            values.push(line[p..i].trim());
            p = i + 1;
        }
        // Table pipes are escaped by the immediately preceding slash,
        // including after an even run inside a code span.
        escape = c == '\\';
    }
    if p < line.len() {
        values.push(line[p..].trim())
    }
    values
}
pub(crate) fn pad(mask: u32, left: bool) -> String {
    let mut s = String::new();
    let ticks = "\x60".repeat(((mask & 65535) >> 6) as usize);
    let markers = ["**", "*", "~~", "", "__", "_"];
    if !left {
        s.push_str(&ticks)
    }
    for i in 0..6 {
        let k = if left { i } else { 5 - i };
        if mask & (1 << k) != 0 {
            s.push_str(markers[k])
        }
    }
    if left {
        s.push_str(&ticks)
    }
    s
}
pub fn row(doc: &mut Doc, i: usize, fonts: &mut Fonts, size: i32, width: i32) -> Rc<Entry<Row>> {
    if let Some(r) = fonts.cache.get(Key::Row(i)) {
        return r;
    }
    let Ok(_work) = crate::budget::WORK.take(4 << 20) else {
        return Rc::default();
    };
    let (pos, b) = doc.block(i);
    let mut bytes = fonts
        .cache
        .bytes(&doc.src, pos, b.len as usize)
        .unwrap_or_default();
    if doc.src.stamp.tier() == 3 {
        let mut cut = 0;
        while cut < bytes.len().min(3) && bytes[cut] & 0xc0 == 0x80 {
            cut += 1
        }
        bytes.drain(..cut);
        let end = pos + b.len as u64;
        if end < doc.src.stamp.len
            && let Ok(tail) =
                fonts
                    .cache
                    .bytes(&doc.src, end, (doc.src.stamp.len - end).min(3) as usize)
        {
            bytes.extend(tail.into_iter().take_while(|&b| b & 0xc0 == 0x80));
        }
    }
    let text = String::from_utf8_lossy(&bytes);
    let t = text.trim_end_matches(['\n', '\r']);
    let kind = b.kind;
    let head = (1..=6).contains(&kind);
    let sz = if head {
        size * [28, 23, 20, 18, 16, 15][kind as usize - 1] / 16
    } else {
        size
    };
    let r = Row {
        text: String::new(),
        has_inline_code: false,
        join_next: (matches!(kind, SLICE | CODE | CONT | IN_COMMENT) || doc.src.stamp.tier() == 3)
            && !text.ends_with(['\n', '\r']),
        slots: vec![],
        glyphs: Vec::new(),
        h: 0,
        kind,
        quotes: Vec::new(),
        label: String::new(),
        at: pos,
        links: vec![],
    };
    let mut f = Flow {
        family: None,
        families: Default::default(),
        fonts,
        r,
        size: sz,
        destinations: 0,
        x: 0,
        y: if head { size * 3 / 4 } else { size / 4 },
        left: 0,
        right: width,
        lh: sz * 5 / 3,
        style: head as u8,
        color: 2,
        at: 0,
    };
    match kind {
        RULE => {
            f.lh = size;
        }
        INDENTED => {
            f.left = size * 3 / 4;
            f.x = f.left;
            f.size = size * 9 / 10;
            for (j, line) in t.split('\n').enumerate() {
                if j > 0 {
                    f.nl();
                }
                let text = if j == 0 {
                    line
                } else {
                    line.strip_prefix("    ")
                        .or_else(|| line.strip_prefix('\t'))
                        .unwrap_or(line)
                };
                f.at = (text.as_ptr() as usize - t.as_ptr() as usize) as u16;
                f.text(text, 2, 2);
            }
        }
        CODE | CONT | IN_COMMENT => {
            f.left = size * 3 / 4;
            f.x = f.left;
            f.right -= size / 2;
            f.size = size * 9 / 10;
            f.lh = size * 3 / 2;
            let body = if kind == CODE {
                let (lang, body) = t.split_once('\n').unwrap_or((t, ""));
                f.r.label = lang.trim().trim_start_matches(['\x60', '~']).to_owned();
                f.y += size * 2;
                f.at = (lang.len() + 1) as u16;
                body
            } else {
                t
            };
            if f.r.label.eq_ignore_ascii_case("mermaid") {
                if matches!(doc.rows.get(i + 1).kind, CONT | IN_COMMENT)
                    || !f.media(media::MERMAID, body, &doc.src.path)
                {
                    f.r.label.push_str(" · 无法绘制，显示源码");
                    f.code(body, false)
                }
            } else {
                f.code(body, kind == IN_COMMENT)
            }
        }
        HEADER | CELL | ALT => {
            let values = cells(t.lines().next().unwrap_or(""));
            let header = if kind == HEADER {
                t.to_owned()
            } else {
                let hi = doc.locate(b.aux as u64);
                let h = doc.rows.get(hi);
                String::from_utf8_lossy(
                    &f.fonts
                        .cache
                        .bytes(&doc.src, h.at as u64, h.len as usize)
                        .unwrap_or_default(),
                )
                .into_owned()
            };
            let align = cells(header.lines().nth(1).unwrap_or(""));
            let count = align.len().max(1) as i32;
            f.size = (size * 7 / 8).max(9);
            f.lh = f.size * 3 / 2;
            let mut max_y = f.y;
            let mut base = f.y;
            let cols = count.min((width / (size * 4)).max(1));
            let cw = width / cols;
            for (k, v) in values.iter().take(count as usize).enumerate() {
                if k > 0 {
                    f.r.text.push('\t')
                }
                let col = k as i32 % cols;
                if col == 0 && k > 0 {
                    base = max_y + f.lh
                }
                f.left = col * cw + size / 4;
                f.right = (col + 1) * cw - size / 4;
                f.x = f.left;
                f.y = base;
                f.style = if kind == HEADER { 1 } else { 0 };
                let start = f.r.glyphs.len();
                let first_link = f.r.links.len();
                let first_slot = f.r.slots.len();
                let mut removed = Vec::new();
                if v.contains("\\|") {
                    for (i, (at, _)) in v.match_indices("\\|").enumerate() {
                        removed.push((at - i) as u16);
                    }
                    f.cell(&v.replace("\\|", "|"), doc)
                } else {
                    f.cell(v, doc)
                };
                let a = align.get(k).copied().unwrap_or("");
                let shift = if f.y == base && a.ends_with(':') {
                    (f.right - f.x).max(0) / if a.starts_with(':') { 2 } else { 1 }
                } else {
                    0
                };
                let offset = (v.as_ptr() as usize).saturating_sub(t.as_ptr() as usize) as u16;
                for m in &mut f.r.glyphs[start..] {
                    m.x += shift;
                    let skip = removed.partition_point(|&pos| pos <= m.at) as u16;
                    m.at = m.at.saturating_add(offset).saturating_add(skip)
                }
                for (x, _, right, _) in &mut f.r.links[first_link..] {
                    *x += shift;
                    *right += shift;
                }
                for slot in &mut f.r.slots[first_slot..] {
                    slot.x += shift;
                }
                max_y = max_y.max(f.y)
            }
            f.y = max_y;
        }
        ORDERED => f.markdown_part(t, doc, 0..t.len(), Some(b.aux as u64)),
        SLICE => {
            // Up to one adjoining slice each side. Decode an event only once
            // for this viewport and clip glyphs to the original byte range.
            let prev = i
                .checked_sub(1)
                .map(|j| doc.rows.get(j))
                .filter(|p| p.kind == SLICE && p.at + p.len == b.at);
            let next = doc.rows.get(i + 1);
            let next = (next.kind == SLICE && b.at + b.len == next.at).then_some(next);
            let left = prev.unwrap_or(b);
            let right = next.unwrap_or(b);
            let mut combined = pad(left.aux & 65535, true);
            if let Some(p) = prev {
                let bytes = f
                    .fonts
                    .cache
                    .bytes(&doc.src, p.at as u64, p.len as usize)
                    .unwrap_or_default();
                combined.push_str(&String::from_utf8_lossy(&bytes));
            }
            let start = combined.len();
            combined.push_str(&text);
            let end = combined.len();
            if let Some(p) = next {
                let bytes = f
                    .fonts
                    .cache
                    .bytes(&doc.src, p.at as u64, p.len as usize)
                    .unwrap_or_default();
                combined.push_str(&String::from_utf8_lossy(&bytes));
            }
            let trimmed = combined.trim_end_matches(['\r', '\n']).len();
            combined.truncate(trimmed);
            combined.push_str(&pad(right.aux >> 16, false));
            f.markdown_part(&combined, doc, start..end.min(trimmed), None);
        }
        FOOT => {
            if let Some((label, body)) = t.split_once("]:") {
                let name = label.trim_start().strip_prefix("[^").unwrap_or(label);
                if let Some(note) = doc.notes.get(name) {
                    f.note(note, true);
                } else {
                    f.text(&format!("{label}] "), 11, 1);
                }
                let body = body.trim_start();
                let offset = (body.as_ptr() as usize - t.as_ptr() as usize) as u16;
                let start = f.r.glyphs.len();
                f.markdown(body, doc);
                for m in &mut f.r.glyphs[start..] {
                    m.at = m.at.saturating_add(offset);
                }
            } else {
                f.text(t, 11, 0)
            }
        }
        _ if doc.src.stamp.tier() == 3 => f.text(t, 2, 2),
        _ => f.markdown(t, doc),
    }
    f.r.h = f.y + f.lh + if head { size / 2 } else { size / 4 };
    let r = f.r;
    let n = r.slots.capacity() * std::mem::size_of::<Slot>()
        + r.slots
            .iter()
            .map(|s| s.job.text.capacity() + s.job.root.capacity())
            .sum::<usize>()
        + r.quotes.capacity() * std::mem::size_of::<QuoteBand>()
        + r.glyphs.capacity() * std::mem::size_of::<Mark>()
        + r.text.capacity()
        + r.label.capacity()
        + r.links.capacity() * 64
        + r.links.iter().map(|a| a.3.capacity()).sum::<usize>();
    doc.measured(i, r.h, size);
    fonts.cache.put(Key::Row(i), r, n).unwrap_or_default()
}
impl Row {
    pub fn has_media(&self) -> bool {
        !self.slots.is_empty()
    }
    pub fn offset(&self, pos: u64) -> i32 {
        self.glyphs
            .iter()
            .min_by_key(|g| (self.at + g.at as u64).abs_diff(pos))
            .map_or(0, |g| g.y.saturating_sub(g.sz).max(0))
    }
}
pub fn paint(
    c: &mut Canvas,
    r: &Row,
    x: i32,
    y: i32,
    size: i32,
    w: i32,
    selection: Option<std::ops::Range<u32>>,
    hits: Option<(&crate::search::Hits, usize, usize)>,
) {
    let col = c.c;
    let head = (1..=6).contains(&r.kind);
    for band in &r.quotes {
        let accent = col[band.accent as usize];
        let height = band.bottom - band.top;
        c.boxed(
            x + band.left,
            y + band.top,
            band.right - band.left,
            height,
            c.u(6),
            blend(col[0], accent, if col == DARK { 28 } else { 14 }),
        );
        c.boxed(x + band.left, y + band.top, c.u(3), height, c.u(1), accent);
    }
    match r.kind {
        RULE => c.rect(x, y + r.h / 2, w, c.u(1), col[4]),
        CODE | CONT | IN_COMMENT | INDENTED => {
            c.rect(x, y, w, r.h, col[1]);
            if r.kind == CODE {
                c.text(
                    &r.label,
                    x + size,
                    y + size / 3,
                    size * 4 / 5,
                    col[3],
                    w - size * 5,
                    0,
                );
                c.text(
                    "复制",
                    x + w - size * 3,
                    y + size / 3,
                    size * 4 / 5,
                    col[5],
                    size * 3,
                    0,
                );
                c.rect(x, y + size * 7 / 4, w, 1, col[4]);
            }
        }
        HEADER | ALT | CELL => {
            c.rect(
                x,
                y,
                w,
                r.h,
                if r.kind == HEADER {
                    col[6]
                } else if r.kind == ALT {
                    col[1]
                } else {
                    col[0]
                },
            );
            c.rect(x, y + r.h - 1, w, 1, col[4])
        }
        1 => c.rect(x, y + r.h - 1, w, 1, col[4]),
        _ => {}
    }
    for slot in &r.slots {
        let sx = x + slot.x;
        let sy = y + slot.y;
        if sy + slot.h <= c.top || sy >= c.bottom {
            continue;
        }
        let key = slot.job.key();
        if let Some(p) = c.fonts.cache.get::<Option<Pic>>(Key::Media(key)) {
            if let Some(p) = &**p {
                for j in (c.top - sy).max(0)..p.h.min(c.bottom - sy) {
                    for i in 0.max(-sx)..p.w.min(c.w - sx) {
                        let o = ((j * p.w + i) * 4) as usize;
                        let b = &p.rgba[o..o + 4];
                        let pixel = &mut c.p[((sy + j) * c.w + sx + i) as usize];
                        let bg = blend(*pixel, 0, b[3] as u32);
                        *pixel = bg + u32::from_be_bytes([0, b[0], b[1], b[2]]);
                    }
                }
            }
        } else {
            c.rect(sx, sy, slot.w, slot.h, col[6]);
            if c.fonts.jobs.len() < 12 && !c.fonts.jobs.iter().any(|j| j.key() == key) {
                c.fonts.jobs.push(slot.job.clone())
            }
        }
    }
    // Inline code has two pixels of padding on each side. Finish all
    // backgrounds before drawing any ink, including neighbouring glyphs.
    let (top, bottom) = (c.top, c.bottom);
    let visible = || {
        r.glyphs.iter().filter(|m| {
            let a = y + m.y;
            a <= bottom && a + m.sz * 2 >= top
        })
    };
    if r.has_inline_code {
        for m in visible().filter(|m| m.style & 16 != 0) {
            c.rounded(
                x + m.x - 2,
                y + m.y,
                i32::from(m.width) + 4,
                m.sz * 5 / 4,
                col[9],
            );
        }
    }
    if let Some((hits, len, current)) = hits {
        for m in visible() {
            if m.style == 32 && m.ch == '•' {
                continue;
            }
            let pos = r.at + m.at as u64;
            let k = hits.offsets.partition_point(|&o| o <= pos);
            if k > 0 && pos - hits.offsets[k - 1] < len as u64 {
                let shade = if hits.first + k - 1 == current {
                    0xffbf54
                } else {
                    col[10]
                };
                c.rect(x + m.x, y + m.y, i32::from(m.width), m.sz * 5 / 4, shade);
            }
        }
    }
    if let Some(s) = &selection {
        let shade = if col == DARK { 0x345b83 } else { 0xb8def7 };
        for m in visible() {
            if m.start < s.end && m.end > s.start {
                c.rect(x + m.x, y + m.y, i32::from(m.width), m.sz * 5 / 4, shade);
            }
        }
    }
    for m in visible() {
        let a = y + m.y;
        if m.style == 32 && m.ch == '•' {
            // Use a geometric dot so fallback fonts cannot swallow the marker.
            let d = (m.sz / 3).max(3);
            c.boxed(
                x + m.x + m.sz / 8,
                a + m.sz / 2,
                d,
                d,
                d / 2,
                col[m.color as usize],
            );
            continue;
        }
        let g = c.fonts.by_id(m.ch, m.sz, m.face, m.gid);
        let xx = x + m.x;
        let color = if head {
            HEAD[(col == DARK) as usize][r.kind as usize - 1]
        } else {
            col[m.color as usize]
        };
        if matches!(m.ch, '☑' | '☐') {
            let n = m.sz * 4 / 5;
            c.rect(xx, a + m.sz / 5, n, n, color);
            c.rect(xx + 2, a + m.sz / 5 + 2, n - 4, n - 4, col[0]);
            if m.ch == '☑' {
                c.rect(xx, a + m.sz / 5, n, n, color);
                for k in 1..n - 1 {
                    let v = (k - n / 3).abs();
                    c.rect(xx + k, a + m.sz / 5 + n * 2 / 3 - v, 1, 2, col[0]);
                }
            }
        } else {
            c.draw(&g, xx, a + m.sz, color, m.style);
        }
        if m.style & 8 != 0 {
            c.rect(xx, a + m.sz * 2 / 3, g.dx, 1, color)
        }
        if m.color == 5
            && m.style & 2 == 0
            && m.ch != '•'
            && r.links
                .iter()
                .any(|v| v.1 == m.y && v.0 <= m.x && v.2 > m.x)
        {
            c.rect(xx, a + m.sz + 2, g.dx, 1, color)
        }
    }
}

#[cfg(test)]
mod corpus;
#[cfg(test)]
mod regressions {
    use super::*;
    use crate::source::Source;
    use std::io::Write;
    pub(super) fn indexed(t: &str) -> Doc {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(t.as_bytes()).unwrap();
        Doc::new(Source::open(f.path()).unwrap(), || false).unwrap()
    }
    pub(super) fn visible(r: &Row) -> String {
        r.glyphs.iter().map(|m| m.ch).collect()
    }
    #[test]
    fn inline_code_preserves_ink_with_and_without_highlights() {
        let _session = crate::budget::reader_session();
        let mut fonts = Fonts::new();
        let code = "WMX_09 != HTML 中文 WMX_09";
        for md in [format!("`{code}`"), format!("<code>{code}</code>")] {
            let mut doc = indexed(&md);
            let hits = crate::search::find(&doc.src, "WMX", 0, || false).unwrap();
            for size in [16, 20, 24, 32] {
                fonts.cache.reset(true);
                let r = row(&mut doc, 0, &mut fonts, size, 200);
                assert_eq!(r.text, code);
                assert!(r.glyphs.iter().all(|m| m.style & 16 != 0));
                for (c, shade) in [(LIGHT, 0xb8def7), (DARK, 0x345b83)] {
                    // Compare coverage instead of RGB, which varies with the
                    // background under each antialiased edge.
                    let mut pixels = vec![c[0]; 240 * r.h as usize];
                    let mut canvas = Canvas {
                        p: &mut pixels,
                        w: 240,
                        top: 0,
                        bottom: r.h,
                        c,
                        d: 1.,
                        fonts: &mut fonts,
                    };
                    for m in &r.glyphs {
                        let g = canvas.fonts.by_id(m.ch, m.sz, m.face, m.gid);
                        canvas.draw(&g, 10 + m.x, m.y + m.sz, c[m.color as usize], m.style);
                    }
                    let ink: Vec<_> = canvas.p.iter().map(|&p| p != c[0]).collect();
                    assert!(ink.contains(&true));
                    for (range, search, background) in [
                        (None, None, c[9]),
                        (Some(0..u32::MAX), None, shade),
                        (Some(1..2), Some((&hits, 3, 0)), 0xffbf54),
                    ] {
                        canvas.p.fill(c[0]);
                        paint(&mut canvas, &r, 10, 0, size, 200, range, search);
                        assert!(canvas.p.contains(&background));
                        let backgrounds = [c[0], c[9], shade, c[10], 0xffbf54];
                        let lost = canvas
                            .p
                            .iter()
                            .zip(&ink)
                            .filter(|(p, expected)| **expected && backgrounds.contains(p))
                            .count();
                        assert_eq!(lost, 0, "{md} at {size}px, background {background:x}");
                    }
                }
            }
        }
    }
    #[test]
    fn quote_list_geometry() {
        let _session = crate::budget::reader_session();
        let mut f = Fonts::new();
        for prefix in ["", "> 段落\n"] {
            for tail in ["".to_owned(), "\nbody\n".repeat(18000)] {
                let mut d = indexed(&format!("{prefix}> - 甲\n> - 乙\n{tail}"));
                f.cache.reset(true);
                let r = row(&mut d, 0, &mut f, 16, 750);
                let marks = |ch| *r.glyphs.iter().find(|m| m.ch == ch).unwrap();
                let dots: Vec<_> = r.glyphs.iter().filter(|m| m.ch == '•').collect();
                assert_eq!(dots.len(), 2);
                for (dot, ch) in dots.iter().zip(['甲', '乙']) {
                    assert!(dot.x >= 16 && dot.x + 12 <= marks(ch).x);
                    assert_eq!(dot.y, marks(ch).y);
                }
                assert!(marks('甲').y + 16 <= marks('乙').y);
                if !prefix.is_empty() {
                    assert!(marks('段').y + 16 <= marks('甲').y);
                }
            }
        }
    }
    #[test]
    fn quote_then_task_geometry() {
        let _session = crate::budget::reader_session();
        let mut f = Fonts::new();
        for tail in ["".to_owned(), "\nbody\n".repeat(18000)] {
            let mut d = indexed(&format!(
                "> 引用与任务列表 [链接][end]\n- [x] 已阅读\n- 其他\n\n[end]: #here\n{tail}"
            ));
            f.cache.reset(true);
            let mut y = 0;
            let mut positions = Vec::new();
            for i in 0..d.total.min(3) {
                let r = row(&mut d, i, &mut f, 24, 740);
                for band in &r.quotes {
                    assert!(
                        r.glyphs
                            .iter()
                            .filter(|m| matches!(m.ch, '☑' | '其'))
                            .all(|m| m.y >= band.bottom)
                    );
                }
                positions.extend(r.glyphs.iter().map(|m| (m.ch, m.x, m.y + y)));
                y += r.h;
            }
            let mark = |ch| *positions.iter().find(|m| m.0 == ch).unwrap();
            assert!(mark('☑').2 >= mark('引').2 + 24);
            assert_eq!(mark('☑').1, 0);
            assert!(mark('已').1 >= 24);
            assert_eq!(mark('☑').2, mark('已').2);
            assert!(mark('其').2 >= mark('已').2 + 24);
        }
    }
    #[test]
    fn nested_quote_list_restores_margins() {
        let _session = crate::budget::reader_session();
        let mut f = Fonts::new();
        let mut doc = indexed("> 1. [x] 甲\n>    - 乙\n> 2. 丙\n>\n> 后文\n");
        let r = row(&mut doc, 0, &mut f, 16, 400);
        let mark = |ch| *r.glyphs.iter().find(|m| m.ch == ch).unwrap();
        assert_eq!(mark('☑').x, 16);
        assert!(mark('乙').x > mark('甲').x);
        assert_eq!(mark('2').x, 16);
        assert_eq!(mark('后').x, 16);
        assert!(mark('后').y > mark('丙').y && mark('丙').y > mark('乙').y);
        assert_eq!(r.quotes.len(), 1);
    }
    #[test]
    fn corpus_typography() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(
            "\u{feff}---\r\ntitle: Trial\r\n---\r\n# 阅读**《三体》**后\n\n文字\n换行与*「测试」*结束\n\n价格 $9.99 与 $19.99\n\n\x60原样**《三体》**字\x60\n\n    f&ouml;f&ouml;\n\n---\n",
        );
        let mut fonts = Fonts::new();
        assert_eq!(d.title(0).1, "阅读《三体》后");
        let mut get = |i| row(&mut d, i, &mut fonts, 16, 750);
        assert_eq!(visible(&get(0)), "阅读《三体》后");
        let p = get(1);
        assert_eq!(visible(&p), "文字换行与「测试」结束");
        assert!(p.glyphs.iter().find(|m| m.ch == '测').unwrap().style & 4 != 0);
        let price = get(2);
        assert_eq!(visible(&price), "价格 $9.99 与 $19.99");
        assert!(!price.has_media());
        assert_eq!(visible(&get(3)), "原样**《三体》**字");
        assert_eq!(visible(&get(4)), "f&ouml;f&ouml;");
        assert_eq!(get(5).kind, RULE);
    }
    #[test]
    fn corpus_badges_and_alerts() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(
            "<p align=\"center\">\n<img src=\"data:xxx\" alt=\"Build > Pass\" />\n</p>\n\n> [!IMPORTANT]\n> Hello\n",
        );
        let mut f = Fonts::new();
        let a = row(&mut d, 0, &mut f, 16, 750);
        assert_eq!(visible(&a), "Build > Pass");
        assert!(!a.has_media());
        let b = row(&mut d, 1, &mut f, 16, 750);
        assert_eq!(visible(&b), "ImportantHello");
        assert_eq!(b.quotes[0].accent, 11);
    }
    #[test]
    fn html_aliases_and_references_share_the_index() {
        let _session = crate::budget::reader_session();
        let input = "<a name=\"start\"></a>\r\n# Start here\r\n\r\n[go][same]\r\n\r\n<A ID='same'></A>\r\n<a name=\"user-content-other\"></a>\r\n## <code>Other</code> &amp; More\r\n\r\n[same]: file.md\r\n";
        for tail in ["".to_owned(), "\nbody\n".repeat(18000)] {
            let mut d = indexed(&format!("{input}{tail}"));
            assert_eq!(d.toc.n, 2);
            assert_eq!(d.refs.n, 4);
            assert_eq!(d.fragment("start"), Some(0));
            assert_eq!(d.fragment("same"), Some(2));
            assert_eq!(d.fragment("user-content-other"), Some(2));
            assert_eq!(d.fragment("other-&-more"), Some(2));
            assert_eq!(d.fragment("SAME"), None);
            assert_eq!(d.title(1).1, "Other & More");
            assert_eq!(
                definition(&d.src, &mut d.refs, "same").as_deref(),
                Some("file.md")
            );
            let mut fonts = Fonts::new();
            let r = row(&mut d, 2, &mut fonts, 16, 600);
            assert_eq!(visible(&r), "Other & More");
            assert!(r.glyphs[..5].iter().all(|m| m.style & 18 == 18));
            assert!(r.glyphs[5..].iter().all(|m| m.style & 18 == 0));
            assert_eq!(
                r.at + r.glyphs[0].at as u64,
                input.find("Other").unwrap() as u64
            );
        }
    }
    #[test]
    fn inert_html_wrappers_and_nested_styles() {
        let _session = crate::budget::reader_session();
        let mut f = Fonts::new();
        let mut d = indexed(concat!(
            "# <span class='t'>标题</span>\n\n",
            "甲<STRONG>乙<b>丙</b>丁</STRONG>戊<del>己</del><a href='https://invalid/'>庚</a>\n\n",
            "<DIV><!-- hidden >\ncontinued -->正文<em>尾</em></DIV>\n\n",
            "文字 &lt;em&gt; \x60<b>\x60 <unknown>例</unknown>\n"
        ));
        assert_eq!(d.title(0).1, "标题");
        let mut get = |i| row(&mut d, i, &mut f, 16, 600);
        assert_eq!(visible(&get(0)), "标题");
        let r = get(1);
        assert_eq!(visible(&r), "甲乙丙丁戊己庚");
        assert_eq!(
            r.glyphs.iter().map(|m| m.style).collect::<Vec<_>>(),
            [0, 1, 1, 1, 0, 8, 0]
        );
        assert!(!r.has_media());
        let block = get(2);
        assert_eq!(visible(&block), "正文尾");
        assert_eq!(block.glyphs.last().unwrap().style, 4);
        assert_eq!(visible(&get(3)), "文字 <em> <b> 例");
    }
    #[test]
    fn html_preserves_literal_examples_and_never_loads_remote_badges() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(concat!(
            "# \x60<code>\x60 &lt;br&gt;\n\n",
            "~~~html\n<a name=\"fake\"></a>\n<code>a &gt; b</code>\n~~~\n\n",
            "X<br />Y <CODE>&#39;A&#39;</CODE>\n\n",
            "[![status](https://example.org/image.svg)](https://example.org)\n\n",
            "<script>alert(1)</script>\n\n<a name='x' onclick='run()'></a>\n"
        ));
        let mut f = Fonts::new();
        assert_eq!(d.refs.n, 0);
        assert_eq!(d.title(0).1, "<code> <br>");
        let mut get = |i| row(&mut d, i, &mut f, 16, 600);
        assert_eq!(visible(&get(0)), "<code> <br>");
        assert_eq!(
            visible(&get(1)),
            "<a name=\"fake\"></a><code>a &gt; b</code>"
        );
        let text = get(2);
        assert_eq!(visible(&text), "XY 'A'");
        assert!(text.glyphs[0].y < text.glyphs[1].y);
        let badge = get(3);
        assert_eq!(visible(&badge), "status");
        assert!(!badge.has_media());
        assert_eq!(badge.links[0].3, "https://example.org");
        assert!(visible(&get(4)).contains("<script>alert(1)</script>"));
        assert!(visible(&get(5)).is_empty());
        assert!(get(5).links.is_empty());
    }
    #[test]
    fn html_code_across_slice_and_wrapped_words() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(&format!("{}<code>example</code> end", "x".repeat(8189)));
        let mut f = Fonts::new();
        let a = row(&mut d, 0, &mut f, 16, 750);
        let b = row(&mut d, 1, &mut f, 16, 750);
        assert_eq!(
            visible(&a) + &visible(&b),
            format!("{}example end", "x".repeat(8189))
        );
        assert!(b.glyphs[..7].iter().all(|m| m.style & 18 == 18));
        assert_eq!(b.glyphs.last().unwrap().style & 18, 0);
        f.cache.reset(true);
        let mut d = indexed("[example block](#ok)");
        let r = row(&mut d, 0, &mut f, 16, 90);
        assert_eq!(r.links.len(), 2);
        let block = &r.glyphs[8..];
        assert!(
            block
                .iter()
                .all(|g| g.y == r.links[1].1 && g.x >= 0 && g.x < 90)
        );
        assert_eq!(block[0].x, 0);
    }
    #[test]
    #[ignore = "extract test_md.zip as documented in README.md"]
    fn html_fixture() {
        let _session = crate::budget::reader_session();
        let path = std::path::Path::new("runs/html/fixture.md");
        let mut d = Doc::new(Source::open(path).unwrap(), || false).unwrap();
        let data = d.src.data.clone().unwrap();
        let text = std::str::from_utf8(&data).unwrap();
        let mut headings = 0;
        let mut codes = 0;
        let mut aliases = 0;
        let mut fonts = Fonts::new();
        for line in text.lines() {
            if let Some(id) = line
                .strip_prefix("<a name=\"")
                .and_then(|x| x.strip_suffix("\"></a>"))
            {
                let expected = d.toc.get(headings).aux as usize;
                assert_eq!(d.fragment(id), Some(expected), "{id}");
                aliases += 1;
            }
            if !line.starts_with('#') {
                continue;
            }
            let expected = line
                .trim_start_matches('#')
                .trim()
                .replace("<code>", "")
                .replace("</code>", "")
                .replace("&#39;", "'");
            assert_eq!(d.title(headings).1, expected);
            let i = d.toc.get(headings).aux as usize;
            let r = row(&mut d, i, &mut fonts, 16, 900);
            assert!(!visible(&r).contains("<code>"));
            for (start, _) in line.match_indices("<code>") {
                let start = start + 6;
                let end = start + line[start..].find("</code>").unwrap();
                let glyphs = r
                    .glyphs
                    .iter()
                    .filter(|g| (start..end).contains(&(g.at as usize)));
                let code: String = glyphs
                    .map(|g| {
                        assert_eq!(g.style & 18, 18);
                        g.ch
                    })
                    .collect();
                assert_eq!(code, line[start..end].replace("&#39;", "'"));
                codes += 1;
            }
            headings += 1;
        }
        assert_eq!((aliases, headings, codes), (450, 225, 196));
        assert_eq!(d.toc.n, headings);
        let mut targets = std::collections::BTreeSet::new();
        for i in 0..d.total {
            let r = row(&mut d, i, &mut fonts, 16, 900);
            assert!(r.h > 0);
            if !matches!(r.kind, CODE | CONT | IN_COMMENT) {
                assert!(!visible(&r).contains("<a name="));
            }
            for (_, _, _, link) in &r.links {
                if let Some(id) = link.strip_prefix("#user-content-") {
                    let target = d.fragment(&link[1..]).unwrap();
                    assert!((1..=6).contains(&d.rows.get(target).kind), "{id}");
                    targets.insert(target);
                }
            }
        }
        assert_eq!(targets.len(), 65);
        println!(
            "aliases={aliases} headings={headings} codes={codes} toc_targets={} rows={} index_bytes={}",
            targets.len(),
            d.total,
            d.index_bytes()
        );
    }
    #[test]
    fn html_and_markdown_links_share_visible_hit_regions() {
        let _session = crate::budget::reader_session();
        let mut f = Fonts::new();
        for (md, target) in [
            (
                "[网页](https://example.org/a?q=1&n=2)",
                "https://example.org/a?q=1&n=2",
            ),
            (
                "前 <a target='_blank' href='https://example.org/a?q=1&amp;n=2'><b>网页</b></a> 后",
                "https://example.org/a?q=1&n=2",
            ),
            (
                "<div><A HREF='http://example.org/'>网页</A></div>",
                "http://example.org/",
            ),
            ("<a href='#part'>网页</a>", "#part"),
            (
                "[网页][site]\n\n[site]: https://example.org/",
                "https://example.org/",
            ),
        ] {
            let mut d = indexed(md);
            f.cache.reset(true);
            let r = row(&mut d, 0, &mut f, 16, 600);
            let label: Vec<_> = r.glyphs.iter().filter(|m| "网页".contains(m.ch)).collect();
            assert_eq!(label.len(), 2, "{md}");
            assert!(label.iter().all(|m| m.color == 5), "{md}");
            assert_eq!(r.links.len(), 1, "{md}");
            assert_eq!(
                r.links[0],
                (
                    label[0].x,
                    label[0].y,
                    label[1].x + i32::from(label[1].width),
                    target.into()
                ),
                "{md}"
            );
        }
        for md in [
            "`<a href='https://example.org'>literal</a>`",
            "<a href='https://example.org'>unclosed",
            "<a data-href='https://example.org'>no destination</a>",
            "![image](https://example.org/example.jpg)",
        ] {
            f.cache.reset(true);
            let mut d = indexed(md);
            assert!(row(&mut d, 0, &mut f, 16, 600).links.is_empty(), "{md}");
        }
    }
    #[test]
    fn wrapped_link_click_targets() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(&format!("[{}](#ok)", "分行".repeat(80)));
        let mut f = Fonts::new();
        let r = row(&mut d, 0, &mut f, 16, 80);
        assert!(r.links.len() > 5);
        assert!(
            r.links
                .iter()
                .all(|(l, _, r, s)| l < r && *r <= 80 && s == "#ok")
        );
    }
    #[test]
    fn published_prefix_waits_for_definitions() {
        let _session = crate::budget::reader_session();
        use std::io::{Seek, SeekFrom};
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(file, "[late][ref] 和 [^note]\n\n# Hello\n\n~~~rust\n/*").unwrap();
        file.write_all("## inside fence\n".repeat(11000).as_bytes())
            .unwrap();
        writeln!(file, "*/\n~~~\n\n{}", "小节\n\n".repeat(9000)).unwrap();
        file.seek(SeekFrom::Start(17_000_000)).unwrap();
        writeln!(file, "\n\n[ref]:\n  <file.md>\n\n[^note]: body\n").unwrap();
        file.flush().unwrap();
        let mut prefix = None;
        let mut updates = 0;
        let mut f = Fonts::new();
        let mut full = Doc::stream(
            Source::open(file.path()).unwrap(),
            || false,
            true,
            |mut d| {
                assert!(d.partial());
                assert!(d.index_bytes() <= 240 * 1024);
                updates += 1;
                if prefix.is_none() {
                    assert!(d.indexed < 150000);
                    let _ = row(&mut d, 0, &mut f, 16, 750);
                    assert!(d.waiting_for_refs);
                    assert_eq!(d.toc.n, 1);
                    assert_eq!(d.rows.get(d.total - 1).kind, IN_COMMENT);
                    prefix = Some(d);
                } else {
                    assert!(prefix.as_ref().unwrap().still_waiting(&d))
                }
            },
        )
        .unwrap();
        assert!(updates >= 2);
        let mut prefix = prefix.unwrap();
        assert!(!full.partial());
        assert!(!prefix.still_waiting(&full));
        for i in (0..prefix.total).rev() {
            let (a, b) = (prefix.rows.get(i), full.rows.get(i));
            assert_eq!((a.at, a.len, a.kind, a.aux), (b.at, b.len, b.kind, b.aux));
        }
        f.cache.reset(false);
        let r = row(&mut full, 0, &mut f, 16, 750);
        assert_eq!(r.links[0].3, "file.md");
        assert!(!full.waiting_for_refs);
        assert_eq!(full.toc.n, 1);
        assert!(visible(&r).ends_with('1'));
        assert!(r.links.iter().any(|l| l.3.starts_with("\0note:")));
    }
    #[test]
    fn paged_reverse_and_eviction() {
        let _session = crate::budget::reader_session();
        use std::io::{Seek, SeekFrom, Write};
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let cuts = [65536u64, 256000, 32 * 65536, 64 * 65536, 128 * 65536];
        for offset in cuts {
            file.seek(SeekFrom::Start(offset - 8192 - 4)).unwrap();
            write!(file, "\r\n\r\n{}[甲乙丙][page]\r\n\r\n", "a".repeat(8188)).unwrap();
        }
        file.seek(SeekFrom::Start(16_000_000)).unwrap();
        file.write_all(b"\r\n\r\n[page]:\r\n  <remote.md>\r\n\r\n[page]: /late\r\n")
            .unwrap();
        file.flush().unwrap();
        let mut d = Doc::new(Source::open(file.path()).unwrap(), || false).unwrap();
        assert_eq!(d.src.stamp.tier(), 2);
        let mut f = Fonts::new();
        for cut in cuts.into_iter().rev().chain(cuts) {
            f.cache.reset(false);
            let i = d.locate(cut);
            let b = row(&mut d, i, &mut f, 16, 750);
            let a = row(&mut d, i - 1, &mut f, 16, 750);
            assert_eq!(a.links[0].3, "remote.md");
            assert!(a.links[0].0 < a.links[0].2);
            assert_eq!(b.links[0].3, "remote.md");
            assert_eq!(visible(&b), "乙丙");
            assert_eq!(b.glyphs[0].at, 0);
            assert!(visible(&a).ends_with("a甲"));
            assert!(d.index_bytes() < 1_000_000);
        }
    }
    #[test]
    fn long_code_span_double_ticks() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(&format!(
            "before \x60\x60{}end\x60\x60 outside",
            "代码\x60x\n".repeat(3000)
        ));
        let mut f = Fonts::new();
        for i in [d.total - 1, d.total / 2, 0] {
            let r = row(&mut d, i, &mut f, 16, 750);
            let inside = if i == d.total - 1 { 'n' } else { '码' };
            assert!(
                r.glyphs.iter().any(|g| g.ch == inside && g.style & 2 != 0),
                "slice {i}"
            );
            assert!(
                r.glyphs
                    .iter()
                    .filter(|g| g.ch == 'o')
                    .all(|g| g.style & 2 == 0)
            );
        }
    }
    #[test]
    fn link_split_inside_label_and_definition() {
        let _session = crate::budget::reader_session();
        let text = format!(
            "{}[甲乙丙][shared]。\n\n[shared]:\n  <doc.md> \"title\"\n\n[shared]: duplicate\n",
            "a".repeat(8188)
        );
        let mut doc = indexed(&text);
        let mut fonts = Fonts::new();
        for i in [1, 0] {
            let r = row(&mut doc, i, &mut fonts, 16, 750);
            assert_eq!(r.links.first().map(|l| l.3.as_str()), Some("doc.md"));
            assert!(!visible(&r).contains(['[', ']']));
            assert!(
                r.glyphs
                    .iter()
                    .filter(|g| "甲乙丙".contains(g.ch))
                    .all(|m| m.color == 5)
            )
        }
        assert_eq!(doc.total, 2);
    }
    #[test]
    fn split_strong_opener_and_code_run() {
        let _session = crate::budget::reader_session();
        for (left, right, style) in [("**", "**", 1), ("\x60\x60", "\x60\x60", 2)] {
            let text = format!("{}{}示例{} End", "a".repeat(8191), left, right);
            let mut d = indexed(&text);
            let mut f = Fonts::new();
            let a = row(&mut d, 0, &mut f, 16, 750);
            let b = row(&mut d, 1, &mut f, 16, 750);
            assert_eq!(
                visible(&a) + &visible(&b),
                format!("{}示例 End", "a".repeat(8191))
            );
            assert!(b.glyphs.iter().find(|m| m.ch == '示').unwrap().style & style != 0);
            assert!(b.glyphs.iter().find(|m| m.ch == 'E').unwrap().style & style == 0);
        }
    }
    #[test]
    fn continuation_is_not_a_new_line() {
        let _session = crate::budget::reader_session();
        for tail in ["# fake", "---", "~~~", "[x]: fake"] {
            let mut d = indexed(&format!("{}{tail}\n\n# Real\n", "x".repeat(8192)));
            assert_eq!(d.toc.n, 1, "{tail}");
            assert_eq!(d.title(0).1, "Real");
            assert_eq!(d.refs.n, 0)
        }
    }
    #[test]
    fn list_ordinal_continues() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(&format!("42. item\n{}", "1. item\n".repeat(140)));
        let mut f = Fonts::new();
        let r = row(&mut d, 1, &mut f, 16, 750);
        assert!(visible(&r).starts_with("50. "));
    }
    #[test]
    fn comment_markers_in_literals() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(&format!(
            "~~~rust\nlet a = \"/*\";\n// /*\n{}~~~\n",
            "let b = 1;\n".repeat(600)
        ));
        assert_eq!(d.rows.get(1).kind, CONT)
    }
    #[test]
    fn giant_emphasis() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(&format!("**{}end**", "continuation abc\n".repeat(10000)));
        let mut fonts = Fonts::new();
        for i in [0, d.total / 2, d.total - 1] {
            let r = row(&mut d, i, &mut fonts, 16, 600);
            assert!(
                r.glyphs
                    .iter()
                    .filter(|m| m.ch.is_alphabetic())
                    .all(|m| m.style & 1 == 1)
            )
        }
    }
    #[test]
    fn auto_targets_are_offline_and_contextual() {
        let _session = crate::budget::reader_session();
        let mut f = Fonts::new();
        let mut d = indexed(concat!(
            "www.example.org。 (https://site.test/a(b)) foo+bar@host.test\n\n",
            "[https://other.test](#here) \x60https://code.test\x60 <code>www.code.test</code> <a>www.label.test</a>\n\n",
            "~~~\nwww.literal.test\n~~~\n\n",
            "A|B\n---|---:\n\x60Cell 3\\\\|\x60|www.site.test\n"
        ));
        let mut get = |i| row(&mut d, i, &mut f, 16, 900);
        let links = get(0);
        assert_eq!(links.links.len(), 3);
        assert_eq!(links.links[0].3, "http://www.example.org");
        assert_eq!(links.links[1].3, "https://site.test/a(b)");
        assert_eq!(links.links[2].3, "mailto:foo+bar@host.test");
        assert_eq!(
            get(1)
                .links
                .iter()
                .map(|v| v.3.as_str())
                .collect::<Vec<_>>(),
            ["#here"]
        );
        assert!(get(2).links.is_empty());
        let r = get(4);
        assert_eq!(visible(&r), "Cell 3\\|www.site.test");
        assert_eq!(
            r.links[0].0,
            r.glyphs.iter().find(|m| m.ch == 'w').unwrap().x
        );
        let bar = r.glyphs.iter().find(|m| m.ch == '|').unwrap();
        assert_eq!(bar.at as usize, "\x60Cell 3\\\\".len());
    }
    #[test]
    fn gfm_tagfilter_and_inert_projection() {
        let _session = crate::budget::reader_session();
        let mut f = Fonts::new();
        for name in [
            "title",
            "textarea",
            "style",
            "xmp",
            "iframe",
            "noembed",
            "noframes",
            "script",
            "plaintext",
        ] {
            let raw = format!("a <{name}>text</{name}>");
            let mut d = indexed(&raw);
            f.cache.reset(true);
            let r = row(&mut d, 0, &mut f, 16, 750);
            assert_eq!(visible(&r), raw);
            assert!(r.links.is_empty() && !r.has_media());
        }
        f.cache.reset(true);
        let mut d = indexed(
            "<div title='hello >\n world'><custom-element>内容</custom-element><img src='x'></div>\n",
        );
        let r = row(&mut d, 0, &mut f, 16, 750);
        assert_eq!(visible(&r), "内容");
        assert!(!r.has_media());
    }
    #[test]
    fn streaming_footnote_after_multiline_code() {
        let _session = crate::budget::reader_session();
        let audit = include_str!("../docs/evidence/v1-windows-audit/footnote-code-large.md");
        assert!(audit.len() > 100000);
        let mut fonts = Fonts::new();
        for text in [
            audit.to_owned(),
            audit.replace("\x60", "\x60\x60"),
            audit.replace("close", &("a line\n".repeat(160) + "close")),
        ] {
            let mut d = indexed(&text);
            let real = d.notes.get("real").unwrap();
            assert_eq!(real.number, 1);
            assert_eq!(
                real.destination(true),
                Some(text.find("[^real]").unwrap() as u32)
            );
            assert!(d.notes.get("ghost").is_none());
            fonts.cache.reset(false);
            let i = d.locate(text.find("[^real]").unwrap() as u64);
            let r = row(&mut d, i, &mut fonts, 16, 750);
            assert!(visible(&r).ends_with("close 1"), "{}", visible(&r));
            assert_eq!(r.links.len(), 1);
            assert_eq!(
                r.links[0].3,
                format!("\0note:{}", text.find("[^real]:").unwrap())
            );
            assert_eq!(visible(&row(&mut d, i + 2, &mut fonts, 16, 750)), "1. R");
        }
    }
    #[test]
    fn note_marker_split_between_scan_pages() {
        let _session = crate::budget::reader_session();
        let t = format!("abc[^x]\n\n{}\n[^x]: note\n", "word\n".repeat(21000));
        crate::source::SCAN_PAGE.with(|p| p.set(4));
        let mut d = indexed(&t);
        crate::source::SCAN_PAGE.with(|p| p.set(256000));
        let r = row(&mut d, 0, &mut Fonts::new(), 16, 740);
        assert_eq!(visible(&r), "abc1");
        assert_eq!(d.notes.get("x").unwrap().destination(true), Some(3));
    }

    #[test]
    fn unicode_refs_and_note_order_across_blocks() {
        let _session = crate::budget::reader_session();
        let mut f = Fonts::new();
        for extra in ["".into(), "\ntext\n".repeat(19000)] {
            let t = format!(
                "甲[^b]乙[^A]丙[^b]丁[^none]\n\n[ẞ] [İϴΩKÅ] [foo\u{a0}bar] [foo  bar]\n\n{extra}\n[ss]: first\n[SS]: wrong\n[i\u{307}θωkå]: second\n[foo bar]: third\n\n[^a]: 一\n\n[^b]: 二\n"
            );
            let mut d = indexed(&t);
            f.cache.reset(true);
            let last = d.total - 1;
            let def = row(&mut d, last, &mut f, 16, 740);
            assert_eq!(visible(&def), "1. 二");
            assert_eq!(
                def.links[0].3,
                format!("\0note:{}", t.find("[^b]").unwrap())
            );
            assert_eq!(visible(&row(&mut d, last - 1, &mut f, 16, 740)), "2. 一");
            let r = row(&mut d, 0, &mut f, 16, 740);
            assert_eq!(visible(&r), "甲1乙2丙1丁[^none]");
            assert_eq!(r.links.len(), 3);
            assert_eq!(r.links[0].3, format!("\0note:{}", t.find("[^b]:").unwrap()));
            assert_eq!(r.links[0].3, r.links[2].3);
            assert_eq!(
                r.glyphs.iter().find(|m| m.ch == '丁').unwrap().at as usize,
                t.find('丁').unwrap()
            );
            let r = row(&mut d, 1, &mut f, 16, 740);
            assert_eq!(
                r.links.iter().map(|l| l.3.as_str()).collect::<Vec<_>>(),
                ["first", "second", "third"]
            );
            assert!(visible(&r).contains("[foo\u{a0}bar]"));
        }
    }

    #[test]
    fn closing_punctuation_wraps_with_ideograph() {
        let _session = crate::budget::reader_session();
        let mut d = indexed(&format!("{}。", "字".repeat(24)));
        let mut f = Fonts::new();
        let mut wrapped = false;
        for width in [92, 100, 115, 128, 134, 158, 172, 206, 212, 223] {
            f.cache.reset(true);
            let r = row(&mut d, 0, &mut f, 16, width);
            let end = &r.glyphs[23..];
            wrapped |= end[0].y != r.glyphs[0].y;
            assert_eq!(end[0].y, end[1].y);
            assert!(end[0].x < end[1].x);
        }
        assert!(wrapped);
    }

    #[test]
    fn table_cells_only_allow_inline_syntax() {
        let _session = crate::budget::reader_session();
        let body = "| 1. value | > **text** | --- |";
        let mut d = indexed(&format!(
            "|A|B|C|\n|---|---|---|\n{body}\n| # title | [key]: val | [x](doc) |\n"
        ));
        let mut f = Fonts::new();
        let r = row(&mut d, 1, &mut f, 16, 740);
        assert_eq!(visible(&r), "1. value> text---");
        assert!(r.quotes.is_empty() && r.glyphs.iter().all(|m| !m.generated));
        assert_eq!(r.glyphs[0].at, 2);
        let bold = r.glyphs.iter().find(|m| m.ch == 't').unwrap();
        assert_eq!(bold.at as usize, body.find("text").unwrap());
        assert_eq!(bold.style & 1, 1);
        let r = row(&mut d, 2, &mut f, 16, 740);
        assert_eq!(visible(&r), "# title[key]: valx");
        assert_eq!(r.links[0].3, "doc");
    }
    #[test]
    fn escaped_table() {
        assert_eq!(cells(r"|one\|two|three|"), [r"one\|two", "three"])
    }
    #[test]
    #[ignore]
    fn upstream() {
        let _session = crate::budget::reader_session();
        let base = std::path::PathBuf::from(
            std::env::var_os("CARGO_HOME")
                .unwrap_or_else(|| format!("{}/.cargo", std::env::var("HOME").unwrap()).into()),
        );
        let suite = base
            .join("registry/src")
            .read_dir()
            .unwrap()
            .flatten()
            .map(|e| e.path().join("pulldown-cmark-0.13.6/tests/suite"))
            .find(|p| p.exists())
            .unwrap();
        let mut fonts = Fonts::new();
        for file in [
            "spec",
            "gfm_table",
            "gfm_tasklist",
            "gfm_strikethrough",
            "footnotes",
            "math",
            "regression",
        ] {
            let s = std::fs::read_to_string(suite.join(format!("{file}.rs"))).unwrap();
            let mut cases = 0;
            let mut identical = 0;
            for part in s.split("let original = r##\"").skip(1) {
                let t = part.split("\"##;").next().unwrap();
                if t.len() > 100000 {
                    continue;
                }
                let mut d = indexed(t);
                fonts.cache.reset(true);
                let mut actual = String::new();
                for i in 0..d.total {
                    let r = row(&mut d, i, &mut fonts, 16, 750);
                    assert!(r.h > 0);
                    actual.extend(
                        r.glyphs
                            .iter()
                            .map(|g| g.ch)
                            .filter(|c| !c.is_whitespace() && *c != '•'),
                    );
                }
                let mut expected = String::new();
                for e in Parser::new_ext(
                    t,
                    Options::ENABLE_TABLES
                        | Options::ENABLE_TASKLISTS
                        | Options::ENABLE_STRIKETHROUGH
                        | Options::ENABLE_MATH
                        | Options::ENABLE_GFM
                        | Options::ENABLE_OLD_FOOTNOTES,
                ) {
                    if let E::Code(t) | E::Text(t) | E::Html(t) | E::InlineHtml(t) = e {
                        expected.extend(t.chars().filter(|c| !c.is_whitespace()))
                    }
                }
                if actual == expected {
                    identical += 1
                } else if std::env::var_os("FWMD_DIFF").is_some() && t.len() < 300 {
                    println!(
                        "diff {file} {} input={:?} output={:?} reference={:?}",
                        cases + 1,
                        t,
                        actual,
                        expected
                    );
                }
                cases += 1;
            }
            println!("{file} rendered={cases} same_visible_text={identical}");
            assert!(cases > 0);
        }
    }
}
