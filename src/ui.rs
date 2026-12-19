//! DPI-aware reader chrome. Positions are shared by painting and mouse handling.
use crate::{
    Tab,
    paint::{Canvas, blend},
};
pub const BAR: i32 = 54;
pub const FIND: i32 = 42;
pub const NAV: i32 = 48;
pub const STEP: i32 = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Open,
    Find,
    Theme,
    Tab(usize),
    Close(usize),
    None,
}
pub struct Strip {
    start: i32,
    tab: i32,
    width: i32,
    pub count: usize,
}
impl Strip {
    pub fn new(width: i32) -> Self {
        let start = if width >= 650 { 144 } else { 10 };
        let room = (width - start - 214).max(100);
        let tab = room.min(204);
        Self {
            start,
            tab,
            width,
            count: (room / tab) as usize,
        }
    }
    pub fn hit(&self, x: i32, y: i32, first: usize, n: usize) -> Action {
        if !(8..BAR - 8).contains(&y) {
            return Action::None;
        }
        match self.width - x {
            12..=90 => return Action::Open,
            98..=139 => return Action::Theme,
            144..=210 if n > 0 => return Action::Find,
            _ => {}
        }
        if x < self.start {
            return Action::None;
        }
        let local = x - self.start;
        let k = (local / self.tab) as usize;
        if k >= self.count || first + k >= n {
            Action::None
        } else if local % self.tab >= self.tab - 34 {
            Action::Close(first + k)
        } else {
            Action::Tab(first + k)
        }
    }
    pub fn paint(
        &self,
        c: &mut Canvas,
        tabs: &[Tab],
        first: usize,
        active: usize,
        theme: Option<bool>,
        hover: Action,
    ) {
        let col = c.c;
        let w = c.w;
        c.rect(0, 0, w, c.u(BAR), col[1]);
        c.rect(0, c.u(BAR) - 1, w, 1, col[4]);
        if self.start > 10 {
            c.logo(c.u(16), c.u(13), c.u(28));
            c.text("MoRead", c.u(52), c.u(16), c.u(16), col[2], c.u(76), 1);
            c.rect(c.u(130), c.u(16), 1, c.u(22), col[4]);
        }
        for (k, t) in tabs.iter().enumerate().skip(first).take(self.count) {
            let x = c.u(self.start + (k - first) as i32 * self.tab);
            let tw = c.u(self.tab);
            let on = k == active;
            let over = matches!(hover,Action::Tab(i)|Action::Close(i) if i==k);
            if on {
                c.boxed(x, c.u(8), tw - c.u(4), c.u(38), c.u(9), col[4]);
                c.boxed(
                    x + 1,
                    c.u(8) + 1,
                    tw - c.u(4) - 2,
                    c.u(38) - 2,
                    c.u(9) - 1,
                    col[0],
                );
            } else if over {
                c.boxed(x, c.u(8), tw - c.u(4), c.u(38), c.u(9), col[4]);
            }
            let icon = if on { col[5] } else { col[3] };
            c.symbol(x + c.u(20), c.u(27), Icon::Page, icon);
            c.elide(
                &t.name,
                x + c.u(36),
                c.u(18),
                c.u(14),
                if on { col[2] } else { col[3] },
                tw - c.u(74),
                0,
            );
            if hover == Action::Close(k) {
                c.boxed(x + tw - c.u(32), c.u(17), c.u(20), c.u(20), c.u(6), col[6]);
            }
            c.symbol(x + tw - c.u(22), c.u(27), Icon::Close, col[3]);
        }
        for (action, dist, width) in [(Action::Theme, 139, 41), (Action::Find, 210, 66)] {
            if hover == action {
                c.boxed(w - c.u(dist), c.u(10), c.u(width), c.u(34), c.u(8), col[4]);
            }
        }
        let search = if tabs.is_empty() {
            blend(col[1], col[3], 125)
        } else {
            col[3]
        };
        c.symbol(w - c.u(195), c.u(27), Icon::Find, search);
        c.text("查找", w - c.u(179), c.u(18), c.u(14), search, c.u(34), 0);
        c.symbol(
            w - c.u(119),
            c.u(27),
            match theme {
                None => Icon::Auto,
                Some(true) => Icon::Moon,
                _ => Icon::Sun,
            },
            col[3],
        );
        c.boxed(
            w - c.u(90),
            c.u(10),
            c.u(78),
            c.u(34),
            c.u(8),
            if hover == Action::Open {
                blend(col[5], col[2], 42)
            } else {
                col[5]
            },
        );
        c.symbol(w - c.u(70), c.u(27), Icon::Plus, col[0]);
        c.text("打开", w - c.u(55), c.u(18), c.u(14), col[0], c.u(38), 1);
    }
}

pub enum Icon {
    Find,
    Page,
    Plus,
    Close,
    Sun,
    Moon,
    Auto,
    Outline,
    Left,
    Right,
    Up,
    Down,
}
impl Canvas<'_> {
    fn tint(&mut self, x: i32, y: i32, color: u32, opacity: f32) {
        if x >= 0 && x < self.w && y >= self.top && y < self.bottom && opacity > 0. {
            let p = &mut self.p[(y * self.w + x) as usize];
            *p = blend(*p, color, (255. * opacity.min(1.)) as u32);
        }
    }
    pub fn boxed(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        let r = r.min(w / 2).min(h / 2).max(0);
        self.rect(x, y + r, w, h - r * 2, color);
        for i in 0..r {
            let dy = (r - i) as f32 - 0.5;
            let dx = ((r * r) as f32 - dy * dy).sqrt();
            let inset = r - dx.floor() as i32;
            for yy in [y + i, y + h - i - 1] {
                self.rect(x + inset, yy, w - 2 * inset, 1, color);
                self.tint(x + inset - 1, yy, color, dx.fract());
                self.tint(x + w - inset, yy, color, dx.fract());
            }
        }
    }
    // Rasterize short round-capped strokes straight into the surface.
    fn stroke(&mut self, x: i32, y: i32, points: (f32, f32, f32, f32), weight: f32, color: u32) {
        let (a, b, c, d) = points;
        let s = self.d as f32;
        let (a, b, c, d) = (a * s, b * s, c * s, d * s);
        let (vx, vy) = (c - a, d - b);
        let len = (vx * vx + vy * vy).max(0.01);
        let r = weight * s / 2. + 0.5;
        for j in (b.min(d) - r).floor() as i32..=(b.max(d) + r).ceil() as i32 {
            for i in (a.min(c) - r).floor() as i32..=(a.max(c) + r).ceil() as i32 {
                let (u, v) = (i as f32 - a, j as f32 - b);
                let t = ((u * vx + v * vy) / len).clamp(0., 1.);
                let dist = ((u - t * vx).powi(2) + (v - t * vy).powi(2)).sqrt();
                self.tint(x + i, y + j, color, r - dist);
            }
        }
    }
    pub fn symbol(&mut self, x: i32, y: i32, icon: Icon, color: u32) {
        use Icon::*;
        let lines: &[(i8, i8, i8, i8)] = match icon {
            Page => &[
                (-6, -8, 1, -8),
                (1, -8, 6, -3),
                (6, -3, 6, 8),
                (6, 8, -6, 8),
                (-6, 8, -6, -8),
                (1, -8, 1, -3),
                (1, -3, 6, -3),
                (-3, 1, 3, 1),
                (-3, 4, 1, 4),
            ],
            Plus => &[(-6, 0, 6, 0), (0, -6, 0, 6)],
            Close => &[(-4, -4, 4, 4), (4, -4, -4, 4)],
            Outline => &[
                (-7, -5, -6, -5),
                (-7, 0, -6, 0),
                (-7, 5, -6, 5),
                (-2, -5, 7, -5),
                (-2, 0, 7, 0),
                (-2, 5, 5, 5),
            ],
            Left => &[(2, -4, -2, 0), (-2, 0, 2, 4)],
            Right => &[(-2, -4, 2, 0), (2, 0, -2, 4)],
            Up => &[(-4, 2, 0, -2), (0, -2, 4, 2)],
            Down => &[(-4, -2, 0, 2), (0, 2, 4, -2)],
            Find => &[(3, 3, 7, 7)],
            _ => &[],
        };
        for &(a, b, c, d) in lines {
            self.stroke(x, y, (a as f32, b as f32, c as f32, d as f32), 1.55, color);
        }
        let (offset, radius) = match icon {
            Find => (-2, 6),
            Sun => (0, 4),
            Auto | Moon => (0, 8),
            _ => return,
        };
        let r = self.u(radius);
        let off = self.u(offset);
        for j in -r - 2..=r + 2 {
            for i in -r - 2..=r + 2 {
                let dist = ((i * i + j * j) as f32).sqrt();
                let edge = r as f32 - dist;
                let a = if matches!(icon, Auto) && i < 0 {
                    edge + 0.5
                } else if matches!(icon, Moon) {
                    let inner = (((i - r / 2).pow(2) + (j + r / 2).pow(2)) as f32).sqrt();
                    (edge + 0.5).min(inner - r as f32 * 0.86)
                } else {
                    0.5 + self.d as f32 * 0.8 - edge.abs()
                };
                self.tint(x + off + i, y + off + j, color, a)
            }
        }
        if matches!(icon, Sun) {
            for (a, b) in [
                (0., 1.),
                (0., -1.),
                (1., 0.),
                (-1., 0.),
                (0.707, 0.707),
                (0.707, -0.707),
                (-0.707, 0.707),
                (-0.707, -0.707),
            ] {
                self.stroke(x, y, (a * 7., b * 7., a * 8.5, b * 8.5), 1.5, color);
            }
        }
    }
    fn logo(&mut self, x: i32, y: i32, d: i32) {
        let n = d.clamp(1, 256) as usize;
        let key = crate::paint::Key::Logo(n);
        let cache = &mut self.fonts.cache;
        let Some(pixels) = cache.get::<Vec<u32>>(key).or_else(|| {
            let pixels = crate::icon::raster(n);
            let bytes = pixels.capacity() * 4;
            cache.put(key, pixels, bytes)
        }) else {
            return;
        };
        for (i, &pixel) in pixels.iter().enumerate() {
            self.tint(
                x + (i % n) as i32,
                y + (i / n) as i32,
                pixel & 0xffffff,
                (pixel >> 24) as f32 / 255.,
            );
        }
    }
    pub fn elide(&mut self, s: &str, x: i32, y: i32, size: i32, color: u32, width: i32, style: u8) {
        let mut n = 0;
        let mut end = s.len();
        let dots = self.fonts.glyph('…', size, style).dx;
        for (i, ch) in s.char_indices() {
            n += self.fonts.glyph(ch, size, style).dx;
            if n > width - dots && end == s.len() {
                end = i
            }
            if n > width {
                let pen = self.text(&s[..end], x, y, size, color, width, style);
                self.text("…", pen, y, size, color, width - pen + x, style);
                return;
            }
        }
        self.text(s, x, y, size, color, width, style);
    }
    pub fn welcome(&mut self, h: i32, status: &str) {
        let c = self.c;
        let cx = self.w / 2;
        let y = ((h - self.u(205)) / 2).max(self.u(BAR + 10));
        self.logo(cx - self.u(30), y, self.u(60));
        let title = if status.is_empty() {
            "打开 Markdown 文档"
        } else {
            status
        };
        let mut width = 0;
        for ch in title.chars().take(128) {
            width += self.fonts.glyph(ch, self.u(23), 1).dx;
        }
        let width = width.min(self.w - self.u(36));
        self.elide(
            title,
            cx - width / 2,
            y + self.u(82),
            self.u(23),
            c[2],
            width,
            1,
        );
        if !status.is_empty() {
            return;
        }
        let s = if cfg!(target_os = "macos") {
            "拖入文件，或按 Cmd + O"
        } else {
            "拖入文件，或按 Ctrl + O"
        };
        let w: i32 = s
            .chars()
            .map(|ch| self.fonts.glyph(ch, self.u(14), 0).dx)
            .sum();
        self.text(s, cx - w / 2, y + self.u(124), self.u(14), c[3], w, 0);
        self.boxed(
            cx - self.u(64),
            y + self.u(169),
            self.u(128),
            self.u(36),
            self.u(9),
            c[5],
        );
        self.symbol(cx - self.u(40), y + self.u(187), Icon::Plus, c[0]);
        self.text(
            "选择文件",
            cx - self.u(22),
            y + self.u(177),
            self.u(15),
            c[0],
            self.u(75),
            1,
        );
    }
}

#[test]
fn responsive_hit_regions() {
    for width in [420, 640, 650, 800, 1280, 2200] {
        let s = Strip::new(width);
        let hit = |x| s.hit(x, BAR / 2, 3, 24);
        assert_eq!(hit(width - 43), Action::Open);
        assert_eq!(hit(width - 119), Action::Theme);
        assert_eq!(hit(width - 190), Action::Find);
        for i in 0..s.count {
            let x = s.start + i as i32 * s.tab;
            assert_eq!(hit(x + 30), Action::Tab(3 + i));
            assert_eq!(hit(x + s.tab - 22), Action::Close(3 + i));
        }
        assert_eq!(s.hit(s.start + 40, BAR, 3, 24), Action::None);
    }
}
