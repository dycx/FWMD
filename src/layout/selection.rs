//! Selection endpoints are UTF-8 boundaries in a rendered row, not source
//! offsets. Never open a file, extend an index or pin rows just to copy.
use super::{Cache, Key, Row};
use std::ops::Range;

type Point = (i32, i32);
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Caret {
    row: usize,
    byte: u32,
}

#[derive(Default)]
pub struct Selection {
    left: i32,
    top: i32,
    view: Vec<(usize, i32)>,
    press: Option<Point>,
    moved: bool,
    anchor: Option<Caret>,
    focus: Option<Caret>,
    covered: Option<(usize, usize)>,
}

impl Row {
    // A ligature, including any combining marks, is one hit target.
    fn caret(&self, x: i32, y: i32) -> Option<u32> {
        let mark = self.glyphs.iter().min_by_key(|m| {
            let dy = y.abs_diff(y.clamp(m.y, m.y + m.sz * 5 / 4));
            let dx = x.abs_diff(x.clamp(m.x, m.x + i32::from(m.width)));
            (dy, dx, x.abs_diff(m.x + i32::from(m.width) / 2))
        })?;
        let (mut left, mut right) = (mark.x, mark.x + i32::from(mark.width));
        for m in self.glyphs.iter().filter(|m| m.start == mark.start) {
            left = left.min(m.x);
            right = right.max(m.x + i32::from(m.width));
        }
        Some(if x < left + (right - left + 1) / 2 {
            mark.start
        } else {
            mark.end
        })
    }
}
impl Selection {
    pub fn clear(&mut self) {
        self.press = None;
        self.moved = false;
        self.anchor = None;
        self.focus = None;
        self.covered = None;
    }
    pub fn begin_view(&mut self, x: i32, y: i32) {
        self.view.clear();
        self.left = x;
        self.top = y;
    }
    pub fn place(&mut self, row: usize, y: i32) {
        self.view.push((row, y));
    }
    pub fn finish_view(&mut self) {
        // Only permit crossing screens that were visited continuously.
        if let Some((start, end)) = self.covered
            && let Some(&(a, _)) = self.view.first()
            && let Some(&(b, _)) = self.view.last()
        {
            if a > end + 1 || b + 1 < start {
                self.clear();
            } else {
                self.covered = Some((a.min(start), b.max(end)));
            }
        }
    }
    fn pick(&self, cache: &mut Cache, (x, y): Point) -> Option<Caret> {
        let y = y.max(self.top);
        let n = self
            .view
            .partition_point(|&(_, top)| top <= y)
            .saturating_sub(1);
        let &(i, top) = self.view.get(n)?;
        let row = cache.get::<Row>(Key::Row(i))?;
        let byte = row.caret(x - self.left, y - top).unwrap_or(0);
        Some(Caret { row: i, byte })
    }
    pub fn press(&mut self, cache: &mut Cache, p: Point) {
        self.clear();
        if p.1 < self.top {
            return;
        }
        self.press = Some(p);
        self.anchor = self.pick(cache, p);
        self.focus = self.anchor;
        if let (Some(&(lo, _)), Some(&(hi, _))) = (self.view.first(), self.view.last()) {
            self.covered = Some((lo, hi));
        }
    }
    pub fn pressed(&self) -> bool {
        self.press.is_some()
    }
    pub fn scroll(&mut self) {
        if self.pressed() {
            self.moved = true;
        } else {
            self.clear();
        }
    }
    pub fn update(&mut self, cache: &mut Cache, p: Point, threshold: u32) -> bool {
        let Some(origin) = self.press else {
            return false;
        };
        self.moved |= p.0.abs_diff(origin.0).max(p.1.abs_diff(origin.1)) >= threshold;
        if !self.moved {
            return false;
        }
        let old = self.focus;
        self.focus = self.pick(cache, p);
        old != self.focus
    }
    // The caller only activates links/code buttons on an un-dragged release.
    pub fn release(&mut self) -> bool {
        let click = self.press.take().is_some() && !self.moved;
        if self.bounds().is_none() {
            self.clear();
        }
        click
    }
    fn bounds(&self) -> Option<(Caret, Caret)> {
        let (a, b) = (self.anchor?, self.focus?);
        (a != b).then_some((a.min(b), a.max(b)))
    }
    pub fn active(&self) -> bool {
        self.bounds().is_some()
    }
    pub fn range(&self, i: usize) -> Option<Range<u32>> {
        let (a, b) = self.bounds()?;
        if !(a.row..=b.row).contains(&i) {
            return None;
        }
        Some((if a.row == i { a.byte } else { 0 })..(if b.row == i { b.byte } else { u32::MAX }))
    }
    pub fn text(&self, cache: &mut Cache) -> Option<String> {
        const MAX: usize = 1 << 20;
        let (a, b) = self.bounds()?;
        let (lo, hi) = self.covered?;
        if a.row < lo || b.row > hi || b.row - a.row >= 512 {
            return None;
        }
        let mut out = String::new();
        let mut join = false;
        for i in a.row..=b.row {
            let row = cache.get::<Row>(Key::Row(i))?;
            let start = if i == a.row { a.byte as usize } else { 0 };
            let end = if i == b.row {
                b.byte as usize
            } else {
                row.text.len()
            };
            let text = row.text.get(start..end)?;
            let newline = i != a.row && !join;
            if out.len() + text.len() + usize::from(newline) > MAX {
                return None;
            }
            if newline {
                out.push('\n');
            }
            out.push_str(text);
            join = row.join_next;
        }
        (!out.is_empty()).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        family,
        layout::{regressions::indexed, row},
        paint::Fonts,
    };
    #[test]
    fn mixed_metrics_match_standalone_runs() {
        let _lock = crate::budget::reader_session();
        let mut fonts = Fonts::new();
        let mut names = 0;
        for name in [
            "Segoe UI",
            "Arial",
            "Times New Roman",
            "Calibri",
            "Cambria",
            "Georgia",
            "Verdana",
            "Tahoma",
            "Trebuchet MS",
            "Bahnschrift",
            "Comic Sans MS",
            "Candara",
            "Corbel",
            "Constantia",
            "Palatino Linotype",
            "Century Gothic",
            "Arial Black",
            "Franklin Gothic Medium",
            "Bookman Old Style",
            "Garamond",
            "Lucida Sans Unicode",
            "Segoe Print",
            "Segoe Script",
        ] {
            let id = family::named(name).unwrap();
            if !fonts.available(id) {
                continue;
            }
            names += 1;
            for sample in ["AV".repeat(18), "fi".repeat(22)] {
                for size in [16, 20, 24, 28, 32] {
                    let mut pure = None;
                    for prefix in ["", "中", "中中"] {
                        let md = format!(
                            "<span style=\"font-family: '{name}'\">{prefix}{sample}</span>"
                        );
                        let mut d = indexed(&md);
                        fonts.cache.reset(true);
                        let r = row(&mut d, 0, &mut fonts, size, 4096);
                        let runs: Vec<_> = r.glyphs.iter().filter(|m| m.ch != '中').collect();
                        assert_eq!(r.text, format!("{prefix}{sample}"));
                        assert!(!runs.is_empty());
                        assert_eq!(runs[0].face / 4, id);
                        let metrics: Vec<_> = runs
                            .iter()
                            .map(|m| (m.x - runs[0].x, m.width, m.gid))
                            .collect();
                        assert!(metrics.iter().all(|m| m.2 != 0));
                        if let Some(before) = &pure {
                            assert_eq!(&metrics, before, "{name} {size}");
                        } else {
                            pure = Some(metrics)
                        }
                    }
                }
            }
            eprintln!("metrics_ok={name}");
        }
        assert!(names >= 3);
        eprintln!("metric_faces={names} sizes=5 patterns=2 prefixes=3");
    }
    #[test]
    fn inert_family_scope_and_fallback() {
        let _lock = crate::budget::reader_session();
        let mut f = Fonts::new();
        let mut d = indexed(
            "<font face='Georgia'>AB<span style=\"font-family: unknown, 'Times New Roman'\">AV</span>CD</font> EF",
        );
        let r = row(&mut d, 0, &mut f, 16, 860);
        assert_eq!(r.text, "ABAVCD EF");
        for (ch, id) in [
            ('B', 9),
            ('V', family::TIMES),
            ('C', 9),
            ('F', family::BODY),
        ] {
            assert_eq!(r.glyphs.iter().find(|g| g.ch == ch).unwrap().face / 4, id);
        }
        for value in [
            "file:///tmp/a.ttf",
            "url(https://example.invalid/a.ttf)",
            "../Arial",
            "C:\\Fonts\\arial.ttf",
        ] {
            assert!(family::named(value).is_none())
        }
        let missing = f.glyph('\u{10ffff}', 16, 0);
        assert!(missing.img.data.iter().any(|a| *a > 0));
        for name in ["Trebuchet MS", "Bahnschrift", "Comic Sans MS"] {
            let sharp = f.by_id('ẞ', 16, family::named(name).unwrap() * 4, 0);
            assert!(sharp.img.data.iter().any(|a| *a > 0));
            assert_ne!(sharp.img.data, missing.img.data, "{name}");
        }
        assert!(f.glyph(' ', 16, 0).img.data.is_empty());
        f.cache.reset(true);
        let mut d = indexed("*AV* **中** `a中=>b`");
        let r = row(&mut d, 0, &mut f, 16, 860);
        assert_eq!(family::native(r.glyphs[0].face) & 4, 4);
        assert_eq!(
            r.glyphs.iter().rev().find(|m| m.ch == '中').unwrap().face / 4,
            family::CODE
        );
        #[cfg(windows)]
        assert_eq!(
            r.glyphs.iter().find(|m| m.ch == '中').unwrap().face,
            family::id(family::CJK, 1)
        );
    }
    #[test]
    fn visible_text_round_trips_reverse_drag_and_eviction() {
        let _lock = crate::budget::reader_session();
        let mut f = Fonts::new();
        let mut d = indexed(
            "中文 **office** &amp; [AV](https://example.invalid)  \nnext\n\nA | B\n---|---\n甲 | `a b`\n\n```rs\n  let x = 2;\n\tfoo()\n```\n\nend",
        );
        let mut s = Selection::default();
        s.begin_view(40, 20);
        let mut y = 20;
        for i in 0..d.total {
            let r = row(&mut d, i, &mut f, 16, 150);
            s.place(i, y);
            y += r.h;
        }
        let from = (40, 26);
        let to = (200, y - 10);
        for (a, b) in [(from, to), (to, from)] {
            s.press(&mut f.cache, a);
            assert!(s.update(&mut f.cache, b, 3));
            assert!(!s.release());
            assert_eq!(
                s.text(&mut f.cache).unwrap(),
                "中文 office & AV\nnext\nA\tB\n甲\ta b\n  let x = 2;\n\tfoo()\nend"
            );
        }
        f.cache.invalidate_rows();
        assert!(s.text(&mut f.cache).is_none());
        s.scroll();
        assert!(!s.active());
    }
    #[test]
    fn copy_limits_and_skipped_screens_fail_closed() {
        let _lock = crate::budget::reader_session();
        let mut cache = Cache::new();
        let mut s = Selection {
            anchor: Some(Caret { row: 0, byte: 0 }),
            focus: Some(Caret {
                row: 0,
                byte: 1 << 20,
            }),
            covered: Some((0, 512)),
            ..Default::default()
        };
        let row = Row {
            text: "a".repeat((1 << 20) + 1),
            ..Default::default()
        };
        cache.put(Key::Row(0), row, (1 << 20) + 1).unwrap();
        assert_eq!(s.text(&mut cache).unwrap().len(), 1 << 20);
        s.focus.as_mut().unwrap().byte += 1;
        assert!(s.text(&mut cache).is_none());
        for i in 0..=512 {
            cache
                .put(
                    Key::Row(i),
                    Row {
                        text: "a".into(),
                        ..Default::default()
                    },
                    1,
                )
                .unwrap();
        }
        s.focus = Some(Caret { row: 511, byte: 1 });
        assert_eq!(s.text(&mut cache).unwrap().lines().count(), 512);
        s.focus.as_mut().unwrap().row += 1;
        assert!(s.text(&mut cache).is_none());
        s.begin_view(0, 0);
        s.place(514, 0);
        s.finish_view();
        assert!(!s.active());
    }
    #[test]
    fn partial_clusters_wrap_and_wheel_extension() {
        let _lock = crate::budget::reader_session();
        let mut f = Fonts::new();
        let mut d = indexed("中AV office e\u{301} tail\n\nnext");
        let a = row(&mut d, 0, &mut f, 16, 75);
        let b = row(&mut d, 1, &mut f, 16, 75);
        assert!(a.glyphs.last().unwrap().y > a.glyphs[0].y);
        let mut s = Selection::default();
        s.begin_view(0, 0);
        s.place(0, 0);
        s.press(&mut f.cache, (0, 5));
        assert!(!s.update(&mut f.cache, (1, 5), 3));
        assert!(s.release());
        assert!(!s.active());
        let start = a.glyphs.iter().find(|g| g.ch == 'A').unwrap();
        s.press(&mut f.cache, (start.x, start.y + 2));
        s.scroll();
        s.begin_view(0, 0);
        s.place(1, 0);
        s.finish_view();
        s.update(&mut f.cache, (125, b.h - 6), 3);
        assert!(!s.release());
        assert_eq!(
            s.text(&mut f.cache).as_deref(),
            Some("AV office e\u{301} tail\nnext")
        );
        s.clear();
        assert!(!s.active());
    }
}
