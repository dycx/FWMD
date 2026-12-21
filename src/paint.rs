use crate::{
    family,
    source::{PAGE, Source},
};
use lru::LruCache;
use std::{any::Any, rc::Rc};
use swash::{
    CacheKey, FontRef,
    scale::{Render, ScaleContext, Source as Outline, image::Image},
};
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub enum Key {
    Shaped(u16, i32, u8),
    Glyph(char, i32, u8),
    Page(u64),
    Row(usize),
    Media(u64),
    Logo(usize),
}
use crate::budget::{CACHE, Lease, PAGES};
pub struct Entry<T> {
    value: T,
    _lease: Option<Lease>,
    _page: Option<Lease>,
}
impl<T> std::ops::Deref for Entry<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}
impl<T: Default> Default for Entry<T> {
    fn default() -> Self {
        Self {
            value: T::default(),
            _lease: None,
            _page: None,
        }
    }
}
const MAX_KEYS: usize = 4096;
// 8192 buckets (key pointer, node pointer, control bytes) plus headers.
// Nodes themselves and the Rc headers are charged to the entry.
const TABLE: usize = 192 * 1024;
pub struct Cache {
    map: LruCache<Key, (Rc<dyn Any>, usize)>,
    _table: Lease,
    pub used: usize,
    cap: usize,
    pub evictions: usize,
}
impl Cache {
    pub fn new() -> Self {
        let table = CACHE.take(TABLE).expect("one shared LRU per reader");
        Self {
            map: LruCache::new(MAX_KEYS.try_into().unwrap()),
            _table: table,
            used: TABLE,
            cap: 4 << 20,
            evictions: 0,
        }
    }
    pub fn reset(&mut self, small: bool) {
        self.map.clear();
        self.used = TABLE;
        self.cap = if small { 4 } else { 16 } << 20;
    }
    pub fn invalidate_rows(&mut self) {
        let rows: Vec<_> = self
            .map
            .iter()
            .filter_map(|(k, _)| matches!(k, Key::Row(_)).then_some(*k))
            .collect();
        for k in rows {
            self.remove(k)
        }
    }
    fn remove(&mut self, k: Key) {
        if let Some((_, size)) = self.map.pop(&k) {
            self.used -= size;
        }
    }
    pub fn get<T: 'static>(&mut self, k: Key) -> Option<Rc<Entry<T>>> {
        self.map.get(&k)?.0.clone().downcast().ok()
    }
    // On rejection drop the payload. A caller cannot keep an uncharged value.
    pub fn put<T: 'static>(&mut self, k: Key, v: T, size: usize) -> Option<Rc<Entry<T>>> {
        let n = size.checked_add(std::mem::size_of::<Entry<T>>() + 128)?;
        let page = matches!(k, Key::Page(_));
        if n > self.cap - TABLE || (page && n > 4 << 20) {
            return None;
        }
        self.remove(k);
        while self.map.len() == MAX_KEYS
            || self.used + n > self.cap
            || CACHE.live() + n > 16 << 20
            || (page && PAGES.live() + n > 4 << 20)
        {
            let (_, (_, old)) = self.map.pop_lru()?;
            self.used -= old;
            self.evictions += 1;
        }
        let lease = CACHE.take(n).ok()?;
        let pg = if page {
            Some(PAGES.take(n).ok()?)
        } else {
            None
        };
        let entry = Rc::new(Entry {
            value: v,
            _lease: Some(lease),
            _page: pg,
        });
        self.used += n;
        self.map.put(k, (entry.clone(), n));
        Some(entry)
    }
    // Only for the active tab's position bookmark. These are bytes from
    // the page already displayed, never a source of fresh document data.
    pub fn bookmark(&self, pos: u64, len: usize) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let at = pos + out.len() as u64;
            let base = at / PAGE as u64 * PAGE as u64;
            let entry = self
                .map
                .peek(&Key::Page(base))?
                .0
                .downcast_ref::<Entry<Vec<u8>>>()?;
            let rest = entry.get((at - base) as usize..)?;
            if rest.is_empty() {
                return None;
            }
            out.extend_from_slice(&rest[..rest.len().min(len - out.len())]);
        }
        Some(out)
    }
    pub fn bytes(&mut self, s: &Source, mut pos: u64, mut len: usize) -> std::io::Result<Vec<u8>> {
        if s.data.is_some() {
            return s.read(pos, len);
        }
        // Even a hit is stale after atomic replace or truncation.
        if let Err(err) = s.checked() {
            self.reset(false);
            return Err(err);
        }
        let mut out = Vec::with_capacity(len);
        while len > 0 {
            let base = pos / PAGE as u64 * PAGE as u64;
            let key = Key::Page(base);
            let page = if let Some(v) = self.get::<Vec<u8>>(key) {
                v
            } else {
                let n = (s.stamp.len - base).min(PAGE as u64) as usize;
                let b = s.read(base, n)?;
                self.put(key, b, n)
                    .ok_or(std::io::Error::other("页缓存配额已满"))?
            };
            let i = (pos - base) as usize;
            let take = (page.len() - i).min(len);
            if take == 0 {
                break;
            }
            out.extend_from_slice(&page[i..i + take]);
            len -= take;
            pos += take as u64;
        }
        Ok(out)
    }
}
#[derive(Default)]
pub struct Glyph {
    pub dx: i32,
    pub img: Image,
    native: u8,
}
struct Face {
    data: memmap2::Mmap,
    offset: u32,
    key: CacheKey,
    shaping: Option<harfrust::ShaperData>,
}
impl Face {
    fn open(id: u8) -> Option<Self> {
        let data = family::map(id)?;
        let r = FontRef::from_index(&data, 0)?;
        let (offset, key) = (r.offset, r.key);
        Some(Self {
            data,
            offset,
            key,
            shaping: None,
        })
    }
    fn font(&self) -> FontRef<'_> {
        FontRef {
            data: &self.data,
            offset: self.offset,
            key: self.key,
        }
    }
}
struct Faces {
    mapped: LruCache<u8, Face>,
    missing: [bool; 256],
}
impl Faces {
    fn get(&mut self, id: u8) -> Option<&mut Face> {
        if self.missing[id as usize] {
            return None;
        }
        if !self.mapped.contains(&id) {
            let Some(face) = Face::open(id) else {
                self.missing[id as usize] = true;
                return None;
            };
            self.mapped.put(id, face);
        }
        self.mapped.get_mut(&id)
    }
    fn resolve(&mut self, id: u8) -> Option<u8> {
        if self.get(id).is_some() {
            return Some(id);
        }
        if id % 4 == 3 && self.get(id - 2).is_some() {
            return Some(id - 2);
        }
        if id % 4 != 0 && self.get(id & !3).is_some() {
            return Some(id & !3);
        }
        None
    }
}
pub struct Fonts {
    pub jobs: Vec<crate::media::Job>,
    pub dark: bool,
    faces: Faces,
    sc: ScaleContext,
    pub cache: Cache,
}
impl Fonts {
    pub fn new() -> Self {
        Self {
            jobs: vec![],
            dark: false,
            faces: Faces {
                mapped: LruCache::new(16.try_into().unwrap()),
                missing: [false; 256],
            },
            sc: ScaleContext::new(),
            cache: Cache::new(),
        }
    }
    pub fn available(&mut self, family: u8) -> bool {
        self.faces.get(family * 4).is_some()
    }
    pub fn shape(
        &mut self,
        text: &str,
        requested: u8,
        size: i32,
    ) -> Option<(harfrust::GlyphBuffer, f32, u8)> {
        let id = self
            .faces
            .resolve(requested)
            .or_else(|| self.faces.resolve(family::ARIAL * 4 + (requested & 3)))
            .or_else(|| self.faces.resolve(family::BODY * 4 + (requested & 3)))?;
        let face = self.faces.get(id)?;
        let font = harfrust::FontRef::from_index(&face.data, 0).ok()?;
        let shaper = face
            .shaping
            .get_or_insert_with(|| harfrust::ShaperData::new(&font))
            .shaper(&font)
            .build();
        let scale = size as f32 / shaper.units_per_em() as f32;
        let mut buf = harfrust::UnicodeBuffer::new();
        buf.push_str(text);
        buf.guess_segment_properties();
        Some((shaper.shape(buf, &[]), scale, id))
    }
    pub fn glyph(&mut self, ch: char, size: i32, style: u8) -> Rc<Entry<Glyph>> {
        let f = if style & 2 != 0 {
            family::CODE
        } else if ch as u32 >= 0x2e80 {
            family::CJK
        } else {
            family::BODY
        };
        self.by_id(ch, size, family::id(f, style), 0)
    }
    // A shaped id is only meaningful in the precise face used by the shaper.
    // Nominal characters may instead fall back to another installed face.
    pub fn by_id(&mut self, ch: char, size: i32, face: u8, gid: u16) -> Rc<Entry<Glyph>> {
        let size = size.clamp(6, 160);
        let key = if gid == 0 {
            Key::Glyph(ch, size, face)
        } else {
            Key::Shaped(gid, size, face)
        };
        if let Some(v) = self.cache.get(key) {
            return v;
        }
        let mut g = Glyph {
            dx: size / 2,
            ..Default::default()
        };
        let space = ch.is_whitespace()
            || ch.is_control()
            || matches!(ch,'\u{200b}'..='\u{200f}'|'\u{fe00}'..='\u{fe0f}'|'\u{feff}');
        let prefer = if (ch as u32) >= 0x2e80 {
            family::CJK
        } else {
            family::BODY
        };
        let mut tried = 0u64;
        for f in [
            face / 4,
            prefer,
            family::BODY,
            family::CJK,
            family::ARIAL,
            family::TIMES,
            family::SERIF_CN,
            family::SYMBOL,
            family::EMOJI,
        ] {
            if tried & (1 << f) != 0 {
                continue;
            }
            if gid != 0 && f != face / 4 {
                break;
            }
            tried |= 1 << f;
            let Some(resolved) = self.faces.resolve(f * 4 + (face & 3)) else {
                continue;
            };
            let Some(data) = self.faces.get(resolved) else {
                continue;
            };
            let font = data.font();
            let id = if gid != 0 {
                gid
            } else {
                font.charmap().map(ch)
            };
            if id == 0 {
                continue;
            }
            let mut scaler = self.sc.builder(font).size(size as f32).hint(true).build();
            let img = Render::new(&[Outline::Outline])
                .render(&mut scaler, id)
                .unwrap_or_default();
            if img.data.is_empty() && !space && gid == 0 {
                continue;
            }
            let dx = font
                .glyph_metrics(&[])
                .scale(size as f32)
                .advance_width(id)
                .round() as i32;
            g = Glyph {
                dx: dx.max(1),
                img,
                native: family::native(resolved),
            };
            break;
        }
        if g.img.data.is_empty() && !space {
            // A real, measurable missing-glyph box even if every cmap misses.
            let w = (size * 3 / 5).max(4) as usize;
            let h = (size * 4 / 5).max(5) as usize;
            g.dx = w as i32 + 2;
            let p = &mut g.img.placement;
            p.left = 1;
            p.top = h as i32;
            p.width = w as u32;
            p.height = h as u32;
            g.img.data = vec![0; w * h];
            for y in 0..h {
                for x in 0..w {
                    if x == 0 || x + 1 == w || y == 0 || y + 1 == h {
                        g.img.data[y * w + x] = 200
                    }
                }
            }
        }
        let n = g.img.data.capacity();
        self.cache.put(key, g, n).unwrap_or_default()
    }
}
#[cfg(all(test, target_os = "macos"))]
#[test]
fn fallback_draws_uppercase_sharp_s() {
    let _session = crate::budget::reader_session();
    let mut fonts = Fonts::new();
    assert!(fonts.glyph('ẞ', 16, 0).img.data.iter().any(|&v| v > 0));
}

pub const LIGHT: [u32; 12] = [
    0xffffff, 0xf5f7f8, 0x243342, 0x627284, 0xdfe6ea, 0x08776f, 0xe0f2ee, 0x177443, 0x9a3651,
    0xf8eef1, 0xffe59b, 0x6950a6,
];
pub const DARK: [u32; 12] = [
    0x181e26, 0x121820, 0xdce4eb, 0x9aaabc, 0x303c49, 0x67d8c7, 0x1d393c, 0x80db9f, 0xffacc2,
    0x3d2937, 0x695327, 0xc1abff,
];
pub fn blend(a: u32, b: u32, alpha: u32) -> u32 {
    let x = alpha + 1;
    let y = 256 - x;
    (((a & 0xff00ff) * y + (b & 0xff00ff) * x) >> 8 & 0xff00ff)
        | (((a & 0xff00) * y + (b & 0xff00) * x) >> 8 & 0xff00)
}
pub struct Canvas<'a> {
    pub p: &'a mut [u32],
    pub w: i32,
    pub top: i32,
    pub bottom: i32,
    pub c: [u32; 12],
    pub d: f64,
    pub fonts: &'a mut Fonts,
}
impl Canvas<'_> {
    pub fn u(&self, v: i32) -> i32 {
        (v as f64 * self.d).round() as i32
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let a = x.max(0);
        let b = (x + w).min(self.w);
        if b <= a {
            return;
        }
        for j in y.max(self.top)..(y + h).min(self.bottom) {
            let k = j * self.w;
            self.p[(k + a) as usize..(k + b) as usize].fill(color)
        }
    }
    pub fn rounded(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let r = (h / 6).clamp(1, 4);
        self.rect(x + r, y, w - 2 * r, h, color);
        self.rect(x, y + r, w, h - 2 * r, color);
        if r > 1 {
            self.rect(x + 1, y + 1, w - 2, h - 2, color)
        }
    }
    pub fn draw(&mut self, g: &Glyph, x: i32, base: i32, color: u32, style: u8) {
        let style = style & !g.native;
        let r = &g.img.placement;
        let w = r.width as i32;
        let h = r.height as i32;
        let y = base - r.top;
        let x = x + r.left;
        for j in (self.top - y).max(0)..h.min(self.bottom - y) {
            let x = x + if style & 4 != 0 { (r.top - j) / 5 } else { 0 };
            for i in 0.max(-x)..w.min(self.w - x) {
                let a = g.img.data[(j * w + i) as usize];
                if a == 0 {
                    continue;
                }
                let idx = ((y + j) * self.w + x + i) as usize;
                let p = &mut self.p[idx];
                *p = blend(*p, color, a as u32);
                if style & 1 != 0 && x + i + 1 < self.w {
                    self.p[idx + 1] = blend(self.p[idx + 1], color, a as u32 / 2);
                }
            }
        }
    }
    pub fn text(
        &mut self,
        s: &str,
        mut x: i32,
        y: i32,
        size: i32,
        color: u32,
        max: i32,
        style: u8,
    ) -> i32 {
        let end = x + max;
        for ch in s.chars() {
            if ch == '\n' {
                break;
            }
            let g = self.fonts.glyph(ch, size, style);
            if x + g.dx > end {
                break;
            }
            self.draw(&g, x, y + size, color, style);
            x += g.dx;
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned_eviction_and_rejection() {
        let _session = crate::budget::reader_session();
        let mut cache = Cache::new();
        let pin = cache.put(Key::Page(0), vec![0u8; PAGE], PAGE).unwrap();
        let weak = Rc::downgrade(&pin);
        cache.reset(false);
        assert!(pin._page.is_some() && pin._lease.is_some());
        assert!(PAGES.live() >= PAGE);
        assert!(cache.get::<Vec<u8>>(Key::Page(0)).is_none());
        assert!(cache.put(Key::Page(1), (), 4 << 20).is_none());
        assert!(cache.put(Key::Row(0), (), usize::MAX).is_none());
        drop(pin);
        assert!(weak.upgrade().is_none());
    }
    #[test]
    fn invalidate_hit_after_truncation() {
        let _session = crate::budget::reader_session();
        let f = tempfile::NamedTempFile::new().unwrap();
        f.as_file().set_len(16_000_001).unwrap();
        let src = Source::open(f.path()).unwrap();
        let mut c = Cache::new();
        assert_eq!(c.bytes(&src, 0, 8).unwrap(), vec![0; 8]);
        f.as_file().set_len(0).unwrap();
        assert!(c.bytes(&src, 0, 8).is_err());
        assert!(c.map.is_empty());
    }
}
