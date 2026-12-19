use crate::media::{self, Job, Pic};
use crate::{index::Doc, paint::*, structure::*};
use pulldown_cmark::{BrokenLink, Event as E, Options, Parser, Tag as T, TagEnd as End};
use std::rc::Rc;
pub const OPTIONS: Options = Options::from_bits_retain(
    Options::ENABLE_TABLES.bits()
        | Options::ENABLE_STRIKETHROUGH.bits()
        | Options::ENABLE_OLD_FOOTNOTES.bits()
        | Options::ENABLE_TASKLISTS.bits()
        | Options::ENABLE_GFM.bits()
        | Options::ENABLE_MATH.bits(),
);
const HEAD: [[u32; 6]; 2] = [
    [0x173c67, 0x1b5790, 0x176b70, 0x51448a, 0x754477, 0x596579],
    [0xa7ccff, 0x8dbbfa, 0x72d2c8, 0xc1aefa, 0xd9ade0, 0xb1bdce],
];
#[derive(Clone, Copy)]
struct Mark {
    gid: u16,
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
pub struct Row {
    slots: Vec<Slot>,
    glyphs: Vec<Mark>,
    pub h: i32,
    pub kind: u16,
    pub quote: bool,
    pub label: String,
    pub at: u64,
    pub links: Vec<(i32, i32, i32, String)>,
}
struct Flow<'a> {
    fonts: &'a mut Fonts,
    r: Row,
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
        if self.r.slots.len() >= 32 {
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
            Some(pic) => match pic.as_ref() {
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
        self.y += self.lh;
        self.x = self.left
    }
    fn text(&mut self, s: &str, color: u8, style: u8) {
        if style & 2 == 0
            && s.len() > 2
            && s.chars().all(|ch| !ch.is_control() && (ch as u32) < 0x2e80)
            && let Some((run, scale)) = self.fonts.shape(s, style, self.size)
        {
            let mut pen = self.x as f32;
            for (g, p) in run.glyph_infos().iter().zip(run.glyph_positions()) {
                let offset = g.cluster as usize;
                let ch = s[offset..].chars().next().unwrap_or(' ');
                let advance = p.x_advance as f32 * scale;
                if pen + advance > self.right as f32 && pen > self.left as f32 {
                    self.nl();
                    pen = self.left as f32;
                }
                self.r.glyphs.push(Mark {
                    gid: g.glyph_id as u16,
                    ch,
                    x: (pen + p.x_offset as f32 * scale).round() as i32,
                    y: self.y - (p.y_offset as f32 * scale).round() as i32,
                    sz: self.size,
                    style,
                    color,
                    at: self.at.saturating_add(offset as u16),
                });
                pen += advance;
            }
            self.x = pen.round() as i32;
            return;
        }
        for (i, ch) in s.char_indices() {
            if ch == '\n' {
                self.nl();
                continue;
            }
            if ch == '\r' {
                continue;
            }
            let g = self.fonts.glyph(ch, self.size, style);
            let dx = if ch == '\t' { self.size * 2 } else { g.dx };
            if self.x + dx > self.right && self.x > self.left {
                self.nl()
            }
            self.r.glyphs.push(Mark {
                gid: 0,
                ch,
                x: self.x,
                y: self.y,
                sz: self.size,
                style,
                color,
                at: self.at.saturating_add(i as u16),
            });
            self.x += dx;
        }
    }
    fn code(&mut self, t: &str, mut comment: bool) {
        let mut rest = t;
        let mut off = self.at;
        while !rest.is_empty() {
            let first = rest.chars().next().unwrap();
            let (n, color) = if comment || rest.starts_with("/*") {
                let n = rest.find("*/").map(|i| i + 2);
                comment = n.is_none();
                (n.unwrap_or(rest.len()), 3)
            } else if rest.starts_with("//") || rest.starts_with('#') || rest.starts_with("-- ") {
                (rest.find('\n').unwrap_or(rest.len()), 3)
            } else if first == '"' || first == '\'' || first == '\x60' {
                let n = rest[1..]
                    .find([first, '\n'])
                    .map(|n| n + 2)
                    .unwrap_or(rest.len());
                (n, 7)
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
                (first.len_utf8(), 2)
            };
            self.at = off;
            self.text(&rest[..n], color, 2);
            rest = &rest[n..];
            off += n as u16;
        }
    }
    fn markdown(&mut self, t: &str, doc: &mut Doc) {
        let opts = OPTIONS;
        let refs = &mut doc.refs;
        let cb = |b: BrokenLink<'_>| {
            definition(&doc.src, refs, &b.reference).map(|s| (s.into(), "".into()))
        };
        let parser = Parser::new_with_broken_link_callback(t, opts, Some(cb));
        let mut link = None;
        let mut list = Vec::new();
        let mut item = false;
        let mut img = false;
        for (e, p) in parser.into_offset_iter() {
            self.at = p.start as u16;
            match e {
                E::Start(T::Strong) => self.style |= 1,
                E::End(End::Strong) => self.style &= !1,
                E::Start(T::Emphasis) => self.style |= 4,
                E::End(End::Emphasis) => self.style &= !4,
                E::Start(T::Strikethrough) => self.style |= 8,
                E::End(End::Strikethrough) => self.style &= !8,
                E::Start(T::Link { dest_url, .. }) => {
                    self.color = 5;
                    link = Some((self.x, self.y, dest_url.into_string()));
                }
                E::End(End::Link) => {
                    if let Some((x, y, s)) = link.take() {
                        self.r.links.push((x, y, self.x, s))
                    }
                    self.color = 2
                }
                E::Start(T::Image { dest_url, .. }) => {
                    img = true;
                    if !self.media(media::IMAGE, &dest_url, &doc.src.path) {
                        self.text("图片不可用 ", 3, 0);
                        img = false
                    }
                }
                E::End(End::Image) => img = false,
                E::Start(T::Paragraph) if self.r.quote && self.x > self.left => self.nl(),
                E::Start(T::BlockQuote(_)) => {
                    self.r.quote = true;
                    self.color = 3;
                    self.left = self.size;
                    self.x = self.left
                }
                E::Start(T::List(n)) => list.push(n),
                E::End(End::List(_)) => {
                    list.pop();
                }
                E::Start(T::Item) => {
                    self.left = self.size * (list.len() as i32 - 1).max(0);
                    if item {
                        self.nl()
                    } else {
                        self.x = self.left
                    }
                    item = true;
                    let task = t.get(p.start..).is_some_and(|v| {
                        v.get(2..).is_some_and(|s| {
                            s.starts_with("[ ]") || s.starts_with("[x]") || s.starts_with("[X]")
                        })
                    });
                    if task {
                    } else if let Some(Some(n)) = list.last_mut() {
                        let s = format!("{}. ", *n);
                        *n = n.saturating_add(1);
                        self.text(&s, 5, 0)
                    } else {
                        self.text("•  ", 5, 1)
                    }
                    self.left = self.x;
                }
                E::TaskListMarker(v) => {
                    self.text(if v { "☑ " } else { "☐ " }, if v { 7 } else { 3 }, 1);
                    self.x += self.size / 3;
                }
                E::InlineHtml(s) | E::Html(s) | E::Text(s) if !img => {
                    self.text(&s, self.color, self.style)
                }
                E::FootnoteReference(s) => self.text(&format!("[{s}]"), 11, 1),
                E::SoftBreak => self.text(" ", self.color, 0),
                E::HardBreak => self.nl(),
                E::Code(s) => {
                    self.x += 3;
                    self.text(&s, 8, 2 | 16);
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
                E::Rule => self.text("─────────────────", 4, 0),
                _ => {}
            }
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
        escape = c == '\\' && !escape;
    }
    if p < line.len() {
        values.push(line[p..].trim())
    }
    values
}
fn pad(mask: u32, left: bool) -> String {
    let mut s = String::new();
    let markers = ["**", "*", "~~", "\x60", "__", "_"];
    for i in 0..6 {
        let k = if left { i } else { 5 - i };
        if mask & (1 << k) != 0 {
            s.push_str(markers[k])
        }
    }
    s
}
pub fn row(doc: &mut Doc, i: usize, fonts: &mut Fonts, size: i32, width: i32) -> Rc<Row> {
    if let Some(r) = fonts.cache.get(Key::Row(i)) {
        return r;
    }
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
        size * [30, 25, 21, 18, 16, 15][kind as usize - 1] / 16
    } else {
        size
    };
    let r = Row {
        slots: vec![],
        glyphs: Vec::new(),
        h: 0,
        kind,
        quote: false,
        label: String::new(),
        at: pos,
        links: vec![],
    };
    let mut f = Flow {
        fonts,
        r,
        size: sz,
        x: 0,
        y: if head { size / 2 } else { size / 4 },
        left: 0,
        right: width,
        lh: sz * 5 / 3,
        style: head as u8,
        color: 2,
        at: 0,
    };
    match kind {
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
                if v.contains("\\|") {
                    f.markdown(&v.replace("\\|", "|"), doc)
                } else {
                    f.markdown(v, doc)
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
                    m.at = m.at.saturating_add(offset)
                }
                max_y = max_y.max(f.y)
            }
            f.y = max_y;
        }
        SLICE => {
            let prefix = pad(b.aux, true);
            let suffix = pad(b.aux >> 8, false);
            let combined = format!("{prefix}{t}{suffix}");
            f.markdown(&combined, doc);
            for m in &mut f.r.glyphs {
                m.at = m.at.saturating_sub(prefix.len() as u16)
            }
        }
        FOOT => {
            if let Some((label, body)) = t.split_once("]:") {
                f.text(&format!("{}] ", label.replace('^', "")), 11, 1);
                f.markdown(body.trim_start(), doc)
            } else {
                f.text(t, 11, 0)
            }
        }
        _ if doc.src.stamp.tier() == 3 => f.text(t, 2, 2),
        _ => f.markdown(t, doc),
    }
    f.r.h = f.y + f.lh + size / 4;
    let r = f.r;
    let n = r.slots.capacity() * std::mem::size_of::<Slot>()
        + r.slots
            .iter()
            .map(|s| s.job.text.capacity() + s.job.root.capacity())
            .sum::<usize>()
        + r.glyphs.capacity() * std::mem::size_of::<Mark>()
        + r.label.capacity()
        + r.links.capacity() * 64
        + r.links.iter().map(|a| a.3.capacity()).sum::<usize>();
    doc.measured(i, r.h, size);
    fonts.cache.put(Key::Row(i), r, n)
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
    hits: Option<(&crate::search::Hits, usize, usize)>,
) {
    let col = c.c;
    let head = (1..=6).contains(&r.kind);
    if r.quote {
        c.rect(x, y, w, r.h, col[6]);
        c.rect(x, y, 3, r.h, col[5])
    }
    match r.kind {
        CODE | CONT | IN_COMMENT => {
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
            if let Some(p) = p.as_ref() {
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
    for m in &r.glyphs {
        let a = y + m.y;
        if a > c.bottom || a + m.sz * 2 < c.top {
            continue;
        }
        let g = c.fonts.by_id(m.ch, m.sz, m.style, m.gid);
        let xx = x + m.x;
        let color = if head {
            HEAD[(col == DARK) as usize][r.kind as usize - 1]
        } else {
            col[m.color as usize]
        };
        if m.style & 16 != 0 {
            c.rounded(xx - 2, a, g.dx + 4, m.sz * 5 / 4, col[9])
        }
        if let Some((hits, len, selected)) = hits {
            let pos = r.at + m.at as u64;
            let k = hits.offsets.partition_point(|&o| o <= pos);
            if k > 0 && pos - hits.offsets[k - 1] < len as u64 {
                c.rect(
                    xx,
                    a,
                    g.dx,
                    m.sz * 5 / 4,
                    if hits.first + k - 1 == selected {
                        0xffbf54
                    } else {
                        col[10]
                    },
                )
            }
        }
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
mod regressions {
    use super::*;
    use crate::source::Source;
    use std::io::Write;
    fn indexed(t: &str) -> Doc {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(t.as_bytes()).unwrap();
        Doc::new(Source::open(f.path()).unwrap(), || false).unwrap()
    }
    #[test]
    fn giant_emphasis() {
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
    fn escaped_table() {
        assert_eq!(cells(r"|one\|two|three|"), [r"one\|two", "three"])
    }
    #[test]
    #[ignore]
    fn upstream() {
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
