#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod ahead;
mod budget;
mod family;
mod gfm;
mod html;
mod icon;
mod index;
mod layout;
mod media;
mod notes;
mod paint;
mod platform;
mod search;
mod source;
mod structure;
mod ui;
use index::Doc;
use paint::*;
use softbuffer::{Context, Surface};
use source::Source;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Instant,
};
use ui::{Action, BAR, FIND, Icon, NAV, STEP, Strip};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::*,
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{Window, WindowId},
};
#[derive(Default)]
struct Tab {
    path: PathBuf,
    name: String,
    anchor: u64,
    delta: i32,
    query: String,
    find: bool,
    hit: usize,
    dirty: bool,
    sample: Vec<u8>,
    saved_stamp: Option<source::Stamp>,
}
struct Reader {
    hits: search::Hits,
    jump: Option<u64>,
    tabs: Vec<Tab>,
    active: usize,
    doc: Option<Doc>,
    first: usize,
    delta: i32,
    zoom: i32,
    theme: Option<bool>,
    drag: bool,
    status: String,
    toc: bool,
    aside: i32,
    sizing: bool,
    toc_y: usize,
    manual: bool,
    selection: layout::selection::Selection,
    hit: Vec<(i32, i32, i32, i32, String)>,
    fonts: Fonts,
    tab_start: usize,
    scroll: i32,
    painted: Option<(usize, i32)>,
    has_media: bool,
    hover: Action,
}
impl Default for Reader {
    fn default() -> Self {
        Self {
            hits: Default::default(),
            jump: None,
            tabs: vec![],
            active: 0,
            doc: None,
            first: 0,
            delta: 0,
            zoom: 16,
            theme: None,
            drag: false,
            status: String::new(),
            toc: true,
            aside: 246,
            sizing: false,
            toc_y: 0,
            manual: false,
            selection: Default::default(),
            hit: vec![],
            fonts: Fonts::new(),
            tab_start: 0,
            scroll: 0,
            painted: None,
            has_media: false,
            hover: Action::None,
        }
    }
}
// Map the full physical track to document progress. Subtracting a
// half-thumb at both ends creates stationary zones on every reversal.
fn track_progress(y: f64, height: i32, top: i32) -> f64 {
    ((y - top as f64) / (height - top - 1).max(1) as f64).clamp(0., 1.)
}
impl Reader {
    fn save(&mut self) {
        if let (Some(t), Some(doc)) = (self.tabs.get_mut(self.active), &mut self.doc) {
            let (off, _) = doc.block(self.first);
            if t.saved_stamp == Some(doc.src.stamp) && t.anchor == off && !t.sample.is_empty() {
                t.delta = self.delta;
                return;
            }
            let n = doc.src.stamp.len.saturating_sub(off).min(160) as usize;
            let bytes = if doc.src.data.is_some() {
                doc.src.read(off, n).ok()
            } else {
                self.fonts
                    .cache
                    .bookmark(off, n)
                    .or_else(|| doc.src.read(off, n).ok())
            };
            if let Some(sample) = bytes {
                t.saved_stamp = Some(doc.src.stamp);
                t.anchor = off;
                t.delta = self.delta;
                t.sample = sample;
            }
        }
    }
    fn restore_document(&mut self, mut doc: Doc) {
        let t = &mut self.tabs[self.active];
        let mut anchor = t.anchor;
        if !t.sample.is_empty() && t.saved_stamp != Some(doc.src.stamp) {
            // A large insertion before the viewport shifts it by the size
            // delta. Check both neighborhoods with bounded, successive reads.
            let shifted = t.saved_stamp.map_or(anchor, |s| {
                doc.src
                    .stamp
                    .len
                    .saturating_sub(s.len.saturating_sub(anchor))
            });
            let mut fallback = None;
            let mut previous = None;
            for center in [anchor, shifted] {
                let base = center.saturating_sub(128000).min(doc.src.stamp.len);
                if previous == Some(base) {
                    continue;
                }
                previous = Some(base);
                let n = (doc.src.stamp.len - base).min(256000) as usize;
                let Ok(bytes) = doc.src.read(base, n) else {
                    continue;
                };
                let nearest = |sample: &[u8]| {
                    memchr::memmem::find_iter(&bytes, sample)
                        .map(|k| base + k as u64)
                        .min_by_key(|k| k.abs_diff(center))
                };
                if let Some(exact) = nearest(&t.sample) {
                    fallback = Some(exact);
                    break;
                }
                if fallback.is_none() && t.sample.len() > 32 {
                    fallback = nearest(&t.sample[..32])
                }
            }
            anchor = fallback.unwrap_or(anchor);
        }
        self.first = doc.locate(anchor);
        self.delta = t.delta;
        self.jump = None;
        self.manual = false;
        self.hit.clear();
        t.dirty = false;
        self.doc = Some(doc);
        self.reset();
    }
    fn reset(&mut self) {
        self.selection = Default::default();
        self.fonts
            .cache
            .reset(self.doc.as_ref().is_none_or(|d| d.src.stamp.len < 100000));
        self.scroll = 0;
        self.painted = None;
        self.has_media = false;
    }
    fn draw(&mut self, p: &mut [u32], w: i32, h: i32, d: f64, dark: bool) {
        self.fonts.jobs.clear();
        self.fonts.dark = self.theme.unwrap_or(dark);
        let mut c = Canvas {
            p,
            w,
            top: 0,
            bottom: h,
            c: if self.theme.unwrap_or(dark) {
                DARK
            } else {
                LIGHT
            },
            d,
            fonts: &mut self.fonts,
        };
        let col = c.c;
        let bar = c.u(BAR);
        let fs = c.u(14);
        let strip = Strip::new((w as f64 / d) as i32);
        let limit = strip.count;
        self.tab_start = self
            .tab_start
            .min(self.active)
            .max((self.active + 1).saturating_sub(limit));
        let scroll = std::mem::take(&mut self.scroll);
        // A drag and a wheel event can arrive before the same redraw.
        // Copy scanlines only if they came from the expected document position.
        let origin = self.painted.take();
        let mut partial = !self.selection.active()
            && !self.selection.pressed()
            && scroll != 0
            && origin == Some((self.first, self.delta.saturating_sub(scroll)))
            && !self.has_media
            && scroll.unsigned_abs() < (h - bar).max(0) as u32 / 2
            && self
                .doc
                .as_ref()
                .is_some_and(|doc| doc.src.stamp.tier() != 3 && self.first + 1 < doc.total)
            && !self.tabs[self.active].find
            && self.jump.is_none()
            && !(self.first == 0 && self.delta < 0);
        self.has_media = false;
        if !partial {
            c.rect(0, 0, w, h, col[0]);
        }
        strip.paint(
            &mut c,
            &self.tabs,
            self.tab_start,
            self.active,
            self.theme,
            self.hover,
        );
        let Some(doc) = &mut self.doc else {
            c.welcome(h, &self.status);
            return;
        };
        let mut top = bar;
        let active = &self.tabs[self.active];
        if active.find {
            c.rect(0, top, w, c.u(FIND), col[1]);
            c.boxed(c.u(15), top + c.u(4), w - c.u(230), c.u(32), c.u(7), col[0]);
            c.text(
                if active.query.is_empty() {
                    "查找文档…"
                } else {
                    &active.query
                },
                c.u(25),
                top + c.u(11),
                fs,
                col[2],
                w - c.u(260),
                0,
            );
            let count = self.hits.count;
            c.text(
                &format!("{}/{}", if count > 0 { active.hit + 1 } else { 0 }, count),
                w - c.u(205),
                top + c.u(11),
                fs,
                col[3],
                c.u(110),
                0,
            );
            for (dx, v) in [(95, Icon::Up), (58, Icon::Down), (22, Icon::Close)] {
                c.symbol(w - c.u(dx), top + c.u(20), v, col[3]);
            }
            top += c.u(FIND)
        }
        if doc.src.stamp.tier() == 3 {
            c.rect(0, top, w, c.u(30), col[10]);
            c.text(
                "文件超过 256 MB，已启用分页文本预览",
                c.u(15),
                top + c.u(4),
                fs,
                col[2],
                w,
                0,
            );
            top += c.u(30)
        }
        if doc.partial() {
            c.rect(
                0,
                bar - 2,
                (w as u64 * doc.indexed / doc.src.stamp.len) as i32,
                2,
                col[5],
            );
        }
        self.hit.clear();
        let mut link_bytes = 0;
        let aside = if self.toc && w >= c.u(640) {
            c.u(self.aside)
        } else {
            0
        };
        let size = c.u(self.zoom);
        let width = (w - aside - c.u(60)).clamp(50, c.u(900));
        let x = aside + (w - aside - width) / 2;
        self.first = self.first.min(doc.total.saturating_sub(1));
        if let Some(off) = self.jump.take()
            && doc.total > 0
        {
            self.delta = layout::row(doc, self.first, c.fonts, size, width).offset(off);
        }
        while self.delta < 0 && self.first > 0 {
            self.first -= 1;
            self.delta += layout::row(doc, self.first, c.fonts, size, width).h
        }
        // An overshoot is not a physical scroll of the requested distance.
        // Copying the old rows in this case corrupts the reversal frame.
        if self.delta < 0 {
            self.delta = 0;
            if partial {
                partial = false;
                c.rect(0, top, w, h - top, col[0]);
            }
        }
        while self.first + 1 < doc.total && self.delta > 0 {
            let height = layout::row(doc, self.first, c.fonts, size, width).h;
            if self.delta < height {
                break;
            }
            self.delta -= height;
            self.first += 1;
        }
        if aside > 0 {
            c.rect(0, top, aside, h - top, col[1]);
            c.rect(aside - 1, top, 1, h - top, col[4]);
            c.symbol(c.u(25), top + c.u(24), Icon::Outline, col[3]);
            c.text(
                "大纲",
                c.u(43),
                top + c.u(15),
                fs,
                col[2],
                aside - c.u(90),
                1,
            );
            c.symbol(aside - c.u(22), top + c.u(24), Icon::Left, col[3]);
            let current = doc.chapter(self.first);
            let cap = ((h - top - c.u(NAV)) / c.u(STEP)).max(1) as usize;
            if !self.manual && (current < self.toc_y || current >= self.toc_y + cap) {
                self.toc_y = current.saturating_sub(cap / 3)
            }
            self.toc_y = self.toc_y.min(doc.toc.n.saturating_sub(cap));
            for k in self.toc_y..doc.toc.n.min(self.toc_y + cap + 1) {
                let (lvl, name) = doc.title(k);
                let ty = top + c.u(NAV + (k - self.toc_y) as i32 * STEP);
                let selected = k == current;
                let inset = c.u(23 + 12 * (lvl as i32 - 1));
                if selected {
                    c.boxed(c.u(10), ty, aside - c.u(20), c.u(STEP - 1), c.u(7), col[6]);
                    c.boxed(c.u(11), ty + c.u(8), c.u(3), c.u(15), c.u(1), col[5]);
                }
                let ink = if selected {
                    col[5]
                } else if lvl < 3 {
                    col[2]
                } else {
                    col[3]
                };
                c.elide(
                    &name,
                    inset,
                    ty + c.u(7),
                    c.u(13),
                    ink,
                    aside - inset - c.u(21),
                    u8::from(lvl == 1 || selected),
                );
            }
        } else if w >= c.u(640) {
            c.symbol(c.u(14), top + c.u(23), Icon::Right, col[3]);
        }
        top += c.u(16);
        c.top = top;
        if partial {
            // A retained front buffer permits an in-place scroll. Copy scanlines in overlap-safe order.
            let left = x - 6;
            let count = (width + 12) as usize;
            if scroll > 0 {
                for yy in top..h - scroll {
                    let start = ((yy + scroll) * w + left) as usize;
                    c.p.copy_within(start..start + count, (yy * w + left) as usize)
                }
                c.top = h - scroll;
            } else {
                for yy in (top - scroll..h).rev() {
                    let start = ((yy + scroll) * w + left) as usize;
                    c.p.copy_within(start..start + count, (yy * w + left) as usize)
                }
                c.bottom = top - scroll;
            }
            c.rect(left, c.top, count as i32, c.bottom - c.top, col[0]);
        }
        self.selection.begin_view(x, top);
        let mut y = top - self.delta;
        let mut i = self.first;
        while i < doc.total && y < h {
            let r = layout::row(doc, i, c.fonts, size, width);
            {
                if r.h == 0 {
                    break;
                }
                if i == self.first && i + 1 == doc.total && self.delta >= r.h {
                    self.delta = (r.h - size * 2).max(0);
                    y = top - self.delta
                }
                self.selection.place(i, y);
                self.has_media |= r.has_media();
                layout::paint(
                    &mut c,
                    &r,
                    x,
                    y,
                    size,
                    width,
                    self.selection.range(i),
                    if active.find {
                        Some((&self.hits, active.query.len(), active.hit))
                    } else {
                        None
                    },
                );
                if r.kind == structure::CODE && self.hit.len() < 4096 {
                    self.hit.push((
                        x + width - size * 4,
                        y,
                        x + width,
                        y + size * 2,
                        format!("\0code:{i}"),
                    ))
                }
                for (a, b, z, url) in &r.links {
                    if self.hit.len() >= 4096 || link_bytes + url.len() > 256 * 1024 {
                        break;
                    }
                    link_bytes += url.len();
                    self.hit
                        .push((x + a, y + b, x + z, y + b + size * 5 / 3, url.clone()))
                }
            }
            y += r.h;
            i += 1;
        }
        self.selection.finish_view();
        c.top = top;
        c.bottom = h;
        if partial {
            c.rect(w - c.u(12), top, c.u(12), h - top, col[0]);
        }
        self.painted = Some((self.first, self.delta));
        let sh = c.u(38).min(h - top);
        let pos = top
            + ((h - top - sh) as f64 * self.first as f64
                / doc.total.saturating_sub(1).max(1) as f64) as i32;
        c.boxed(
            w - c.u(10),
            pos,
            c.u(5),
            sh,
            c.u(3),
            blend(col[0], col[3], 145),
        );
        // Capture the visible paged source before a watcher notification
        // can invalidate it. Wheel frames on the same block only update dy.
        if doc.src.data.is_none() && doc.total > 0 && !doc.partial() {
            self.save()
        }
    }
}
type Request = (u64, PathBuf, bool);
#[derive(Default, Clone, Copy)]
struct Timing {
    read_us: u128,
    index_us: u128,
    ready_us: u128,
}
// One pending publication across generations. The window can consume it
// before winit delivers its wakeup, including on the first OS draw callback.
#[derive(Default)]
struct Mailbox(Mutex<Option<(u64, Box<std::io::Result<Doc>>, Timing)>>);
impl Mailbox {
    fn publish(&self, id: u64, d: std::io::Result<Doc>, t: Timing) -> bool {
        self.0
            .lock()
            .unwrap()
            .replace((id, Box::new(d), t))
            .is_none()
    }
    fn take(&self, id: u64) -> Option<(Box<std::io::Result<Doc>>, Timing)> {
        self.0
            .lock()
            .unwrap()
            .take()
            .filter(|item| item.0 == id)
            .map(|(_, doc, t)| (doc, t))
    }
}
enum Msg {
    Changed(Arc<Mutex<Vec<PathBuf>>>),
    Found(u64, search::Hits),
    Picture(media::Reply),
    Idle,
    Ready,
}
// While the viewport moves, keep existing images but skip new media jobs.
// A completion invalidates all measured rows and can change their heights
// between adjacent wheel events. Rebuild only the final viewport on pause.
#[derive(Default)]
struct Motion {
    until: Option<Instant>,
    deferred: bool,
}
impl Motion {
    fn moved(&mut self, now: Instant) {
        self.until = Some(now + std::time::Duration::from_millis(64));
    }
    fn delay(&mut self, pending: bool) -> bool {
        self.deferred = pending && self.until.is_some();
        self.deferred
    }
    fn resume(&mut self, now: Instant) -> bool {
        if self.until.is_some_and(|deadline| now >= deadline) {
            self.until = None;
            std::mem::take(&mut self.deferred)
        } else {
            false
        }
    }
}
struct App {
    motion: Motion,
    idle_probe: bool,
    soak: bool,
    watch: Option<platform::Watch>,
    search: Option<search::Search>,
    select: bool,
    restore: bool,
    proxy: EventLoopProxy<Msg>,
    worker: Option<media::Worker>,
    r: Reader,
    // Core Animation retains the submitted layer until a scene change.
    #[cfg(target_os = "macos")]
    presented: Option<(PhysicalSize<u32>, u64, bool)>,
    window: Option<Arc<Window>>,
    surface: Option<Surface<Arc<Window>, Arc<Window>>>,
    #[cfg(windows)]
    dib_size: Option<PhysicalSize<u32>>,
    mouse: (i32, i32),
    pointer: (i32, i32),
    pressed_target: Option<String>,
    mods: ModifiersState,
    generation: Arc<AtomicU64>,
    request: Arc<Mutex<Option<Request>>>,
    kick: mpsc::SyncSender<()>,
    started: Instant,
    timing: Timing,
    first_sent: bool,
    ready: Arc<Mailbox>,
    adopted_us: u128,
    loading_frames: u32,
    pending_seek: Option<f64>,
    pending_note: Option<u64>,
    bench: Option<(usize, usize)>,
    frames: Vec<u128>,
}
impl App {
    fn new(proxy: EventLoopProxy<Msg>) -> Self {
        let started = Instant::now();
        let notify = proxy.clone();
        let generation = Arc::new(AtomicU64::new(0));
        let request = Arc::new(Mutex::new(None::<Request>));
        let (kick, rx) = mpsc::sync_channel(1);
        let g = generation.clone();
        let q = request.clone();
        let ready = Arc::new(Mailbox::default());
        let mailbox = ready.clone();
        std::thread::spawn(move || {
            while rx.recv().is_ok() {
                let req = q.lock().unwrap().take();
                if let Some((id, p, preview)) = req {
                    let stale = || g.load(Ordering::Acquire) != id;
                    let read = Instant::now();
                    let src = Source::open(&p);
                    let read_us = read.elapsed().as_micros();
                    let index = Instant::now();
                    let send = |d| {
                        if !stale() {
                            let t = Timing {
                                read_us,
                                index_us: index.elapsed().as_micros(),
                                ready_us: started.elapsed().as_micros(),
                            };
                            if mailbox.publish(id, d, t) {
                                let _ = notify.send_event(Msg::Ready);
                            }
                        }
                    };
                    let result = src.and_then(|s| {
                        if preview && s.stamp.tier() == 2 {
                            Doc::stream(s, stale, true, |d| send(Ok(d)))
                        } else {
                            Doc::new(s, stale)
                        }
                    });
                    send(result);
                }
            }
        });
        Self {
            motion: Motion::default(),
            idle_probe: false,
            soak: false,
            watch: None,
            search: None,
            select: false,
            restore: false,
            proxy,
            worker: None,
            r: Reader::default(),
            #[cfg(target_os = "macos")]
            presented: None,
            window: None,
            surface: None,
            #[cfg(windows)]
            dib_size: None,
            mouse: (0, 0),
            pointer: (0, 0),
            pressed_target: None,
            mods: ModifiersState::empty(),
            generation,
            request,
            kick,
            started,
            timing: Timing::default(),
            first_sent: false,
            ready,
            adopted_us: 0,
            loading_frames: 0,
            pending_seek: None,
            pending_note: None,
            bench: None,
            frames: vec![],
        }
    }
    fn adopt(&mut self) -> bool {
        let Some((result, timing)) = self.ready.take(self.generation.load(Ordering::Acquire))
        else {
            return false;
        };
        if let Ok(next) = result.as_ref()
            && self
                .r
                .doc
                .as_ref()
                .is_some_and(|current| current.still_waiting(next))
        {
            return false;
        }
        self.adopted_us = self.started.elapsed().as_micros();
        #[cfg(target_os = "macos")]
        {
            self.presented = None;
        }
        self.r.scroll = 0;
        self.timing = timing;
        match *result {
            Ok(mut doc)
                if self
                    .r
                    .doc
                    .as_ref()
                    .is_some_and(|old| old.partial() && old.src.stamp == doc.src.stamp) =>
            {
                let done = !doc.partial();
                // Same scanner, immutable prefix. Preserve the top row and
                // intra-row pixel offset instead of a second fuzzy search.
                if self.r.doc.as_ref().unwrap().waiting_for_refs || doc.notes.allocated() > 0 {
                    self.r.fonts.cache.invalidate_rows();
                }
                if done && let Some(off) = self.pending_note.take() {
                    self.r.first = doc.locate(off);
                    self.r.jump = Some(off);
                    self.r.delta = 0;
                } else if done && let Some(pct) = self.pending_seek.take() {
                    self.r.first = doc.seek(pct);
                    self.r.delta = 0;
                }
                self.r.doc = Some(doc);
                if done {
                    self.query(false)
                }
            }
            Ok(doc) => {
                if self.r.doc.is_some() {
                    self.r.save()
                }
                self.r.restore_document(doc);
                self.query(true);
                if let Some(w) = &self.window {
                    w.set_ime_allowed(self.find_open())
                }
            }
            Err(err) => {
                if self.r.doc.as_ref().is_some_and(Doc::partial) {
                    self.r.doc = None;
                    self.r.reset();
                }
                self.r.status = err.to_string()
            }
        }

        true
    }
    fn watch(&mut self) {
        if self.watch.is_none() && !self.r.tabs.is_empty() {
            self.watch = platform::Watch::new(self.proxy.clone()).ok()
        }
        if let Some(w) = &mut self.watch {
            w.set(self.r.tabs.iter().map(|t| t.path.clone()))
        }
    }
    fn activate(&mut self, k: usize) {
        self.watch();
        self.select = false;
        self.r.drag = false;
        self.r.sizing = false;
        self.r.hit.clear();
        self.r.hits = Default::default();
        self.r.jump = None;
        self.pending_seek = None;
        self.pending_note = None;
        if let Some(s) = &self.search {
            s.send(None)
        }
        if let Some(worker) = &mut self.worker {
            worker.sync(vec![])
        }
        let r = &mut self.r;
        r.toc_y = 0;
        r.manual = false;
        r.doc = None;
        r.active = k;
        r.first = 0;
        r.delta = 0;
        r.reset();
        let id = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        r.status.clear();
        if let Some(t) = r.tabs.get(k) {
            r.status = "正在打开…".into();
            *self.request.lock().unwrap() = Some((id, t.path.clone(), t.anchor == 0));
            let _ = self.kick.try_send(());
        }
    }
    fn open(&mut self, paths: Vec<PathBuf>) {
        let mut focus = None;
        for path in paths {
            let path = platform::path(&path);
            if let Some(i) = self.r.tabs.iter().position(|t| t.path == path) {
                focus = Some(i);
                continue;
            }
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            // Include future query growth and the watcher copies of paths.
            let cost = |p: &PathBuf, n: &String| p.capacity() * 6 + n.capacity() + 2560;
            if self.r.tabs.len() >= 256
                || self
                    .r
                    .tabs
                    .iter()
                    .map(|t| cost(&t.path, &t.name))
                    .sum::<usize>()
                    + cost(&path, &name)
                    > 512 * 1024
            {
                self.r.status = "页签元数据预算已满".into();
                break;
            }
            focus = Some(self.r.tabs.len());
            self.r.tabs.push(Tab {
                path,
                name,
                ..Default::default()
            });
        }
        if let Some(k) = focus {
            if self.r.active != k || self.r.doc.is_none() {
                self.r.save();
                self.activate(k)
            }
        }
    }
    fn close(&mut self, k: usize) {
        if k >= self.r.tabs.len() {
            return;
        }
        self.r.save();
        self.r.tabs.remove(k);
        self.watch();
        if self.r.active == k {
            self.activate(k.min(self.r.tabs.len().saturating_sub(1)))
        } else if k < self.r.active {
            self.r.active -= 1
        }
    }
    fn drag(&mut self, y: f64, height: i32, dpi: f64) {
        if let Some(d) = &self.r.doc {
            let inset = BAR
                + 16
                + if self.r.tabs[self.r.active].find {
                    FIND
                } else {
                    0
                }
                + if d.src.stamp.tier() == 3 { 30 } else { 0 };
            let pct = track_progress(y, height, (inset as f64 * dpi).round() as i32);
            self.pending_note = None;
            if d.partial() {
                self.pending_seek = Some(pct)
            }
            self.r.scroll = 0;
            self.r.painted = None;
            self.r.first = d.seek(pct);
            self.r.delta = 0;
        }
    }
    fn zoom(&mut self, z: i32) {
        self.r.zoom = z.clamp(10, 40);
        self.r.reset()
    }
    fn start_search(&mut self, w: &Window) {
        self.r.selection.clear();
        if let Some(t) = self.r.tabs.get_mut(self.r.active) {
            t.find = true;
            self.select = true;
            w.set_ime_allowed(true);
            self.query(true)
        }
    }
    fn find_open(&self) -> bool {
        self.r.tabs.get(self.r.active).is_some_and(|t| t.find)
    }
    fn query(&mut self, restore: bool) {
        self.restore = restore;
        self.r.hits = Default::default();
        let Some(t) = self.r.tabs.get(self.r.active) else {
            return;
        };
        let arg = self
            .r
            .doc
            .as_ref()
            .filter(|d| !d.partial() && t.find && !t.query.is_empty())
            .map(|d| (d.src.clone(), t.query.clone(), t.hit));
        if self.search.is_some() || arg.is_some() {
            self.search
                .get_or_insert_with(|| search::Search::new(self.proxy.clone()))
                .send(arg)
        }
    }
    fn insert(&mut self, text: &str) {
        let Some(t) = self.r.tabs.get_mut(self.r.active) else {
            return;
        };
        if !t.find {
            return;
        }
        if self.select {
            t.query.clear();
            self.select = false;
        }
        for ch in text.chars().filter(|ch| !ch.is_control()) {
            if t.query.len() + ch.len_utf8() <= 2048 {
                t.query.push(ch)
            }
        }
        t.hit = 0;
        self.query(false)
    }
    fn go(&mut self, step: isize) {
        self.r.selection.clear();
        let total = self.r.hits.count;
        if total == 0 {
            return;
        }
        let t = &mut self.r.tabs[self.r.active];
        t.hit = (t.hit as isize + step).rem_euclid(total as isize) as usize;
        if let Some(pos) = self.r.hits.at(t.hit) {
            if let Some(d) = &mut self.r.doc {
                self.r.first = d.locate(pos);
                self.r.jump = Some(pos);
                self.r.manual = false;
            }
        } else {
            self.query(false)
        }
    }
    fn dismiss(&mut self) {
        if let Some(t) = self.r.tabs.get_mut(self.r.active) {
            t.find = false
        }
        self.query(false);
        if let Some(w) = &self.window {
            w.set_ime_allowed(false)
        }
    }
    fn target(&self) -> Option<&str> {
        let (x, y) = self.pointer;
        self.r
            .hit
            .iter()
            .find(|(a, b, z, e, _)| x >= *a && x < *z && y >= *b && y < *e)
            .map(|v| v.4.as_str())
    }
    fn follow(&mut self, url: &str) {
        if let Some(doc) = &mut self.r.doc {
            if let Some(i) = url.strip_prefix("\0code:").and_then(|v| v.parse().ok()) {
                if !doc.partial()
                    && let Ok(_copy) = budget::WORK.take(16 << 20)
                    && let Some(t) = doc.code(i)
                {
                    platform::copy(&t)
                }
            } else if let Some(off) = url
                .strip_prefix("\0note:")
                .and_then(|v| v.parse::<u64>().ok())
            {
                if off >= doc.indexed && doc.partial() {
                    self.pending_note = Some(off);
                    self.pending_seek = None;
                    return;
                }
                self.pending_note = None;
                self.r.first = doc.locate(off);
                self.r.jump = Some(off);
                self.r.delta = 0;
                self.r.manual = false;
            } else if let Some(name) = url.strip_prefix('#') {
                if let Some(i) = doc.fragment(name) {
                    self.r.first = i;
                    self.r.delta = 0;
                    self.r.manual = false;
                }
            } else {
                platform::follow_external(url, self.mods.shift_key())
            }
        }
    }
    fn key(&mut self, k: Key) {
        if k == Key::Named(NamedKey::Escape)
            && (self.r.selection.active() || self.r.selection.pressed())
        {
            self.r.selection.clear();
            return;
        }
        if matches!(
            k,
            Key::Named(
                NamedKey::Home
                    | NamedKey::End
                    | NamedKey::ArrowDown
                    | NamedKey::ArrowUp
                    | NamedKey::PageDown
                    | NamedKey::PageUp
            )
        ) {
            self.r.selection.clear();
        }
        let cmd = self.mods.control_key() || self.mods.super_key();
        if self.find_open() {
            match k.as_ref() {
                Key::Named(NamedKey::Escape) => return self.dismiss(),
                Key::Named(NamedKey::Enter | NamedKey::F3) => {
                    return self.go(if self.mods.shift_key() { -1 } else { 1 });
                }
                Key::Named(NamedKey::Backspace) => {
                    if !self.select {
                        self.r.tabs[self.r.active].query.pop();
                    }
                    return self.insert("");
                }
                Key::Character(v) if !cmd => return self.insert(v),
                Key::Named(NamedKey::Space) if !cmd => return self.insert(" "),
                Key::Character(v) if cmd && v.eq_ignore_ascii_case("v") => {
                    if let Some(s) = platform::paste() {
                        self.insert(&s)
                    }
                    return;
                }
                Key::Character(v) if cmd && v.eq_ignore_ascii_case("a") => {
                    self.select = true;
                    return;
                }
                _ => {}
            }
        }
        match k.as_ref() {
            Key::Named(NamedKey::Tab) if cmd && !self.r.tabs.is_empty() => {
                let n = self.r.tabs.len();
                self.r.save();
                self.activate((self.r.active + if self.mods.shift_key() { n - 1 } else { 1 }) % n)
            }
            Key::Named(NamedKey::Home) => {
                self.pending_seek = None;
                self.r.first = 0;
                self.r.delta = 0
            }
            Key::Named(NamedKey::End) => {
                if self.r.doc.as_ref().is_some_and(Doc::partial) {
                    self.pending_seek = Some(1.)
                }
                self.r.first = self.r.doc.as_ref().map_or(0, |d| d.total.saturating_sub(1));
                self.r.delta = 0
            }
            Key::Named(NamedKey::ArrowDown) => self.r.delta += 42,
            Key::Named(NamedKey::ArrowUp) => self.r.delta -= 42,
            Key::Named(NamedKey::PageDown) => self.r.delta += 500,
            Key::Named(NamedKey::PageUp) => self.r.delta -= 500,
            Key::Character(ch) if cmd => match ch.to_lowercase().as_str() {
                "f" => {
                    if let Some(w) = self.window.clone() {
                        self.start_search(&w)
                    }
                }
                "c" => {
                    if self.r.selection.active() {
                        if let Ok(_lease) = budget::WORK.take(4 << 20)
                            && let Some(text) = self.r.selection.text(&mut self.r.fonts.cache)
                        {
                            platform::copy(&text);
                        }
                        return;
                    }
                    if let Some(d) = &mut self.r.doc {
                        let (off, b) = d.block(self.r.first);
                        if let Ok(bytes) = d.src.read(off, b.len as usize) {
                            platform::copy(&String::from_utf8_lossy(&bytes))
                        }
                    }
                }
                "b" => {
                    self.r.toc = !self.r.toc;
                    self.r.reset()
                }
                "o" => self.open(platform::paths()),
                "w" => self.close(self.r.active),
                "+" | "=" => self.zoom(self.r.zoom + 1),
                "-" => self.zoom(self.r.zoom - 1),
                "0" => self.zoom(16),
                _ => {}
            },
            _ => {}
        }
    }
}
impl ApplicationHandler<Msg> for App {
    fn about_to_wait(&mut self, l: &ActiveEventLoop) {
        use winit::event_loop::ControlFlow;
        let now = Instant::now();
        if self.motion.resume(now) {
            #[cfg(target_os = "macos")]
            {
                self.presented = None;
            }
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
        let mut wake = self.motion.until;
        if self.idle_probe {
            let stop = self.started + std::time::Duration::from_secs(32);
            if Instant::now() >= stop {
                sample("idle");
                budget::report();
                l.exit()
            } else {
                wake = Some(wake.map_or(stop, |d| d.min(stop)));
            }
        }
        l.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
    fn resumed(&mut self, l: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("墨阅 · MoRead")
            .with_inner_size(PhysicalSize::new(1280, 800))
            .with_min_inner_size(winit::dpi::LogicalSize::new(420, 300));
        #[cfg(windows)]
        let attrs = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs
                .with_window_icon(platform::icon(1., 16))
                .with_taskbar_icon(platform::icon(1., 32))
        };
        let w = Arc::new(l.create_window(attrs).unwrap());
        #[cfg(windows)]
        if w.scale_factor() != 1. {
            platform::update_icons(&w, w.scale_factor());
        }
        sample("window");
        let ctx = Context::new(w.clone()).unwrap();
        self.surface = Some(Surface::new(&ctx, w.clone()).unwrap());
        self.window = Some(w.clone());
        sample("surface");
        if self.bench.is_some() {
            println!("window_us={}", self.started.elapsed().as_micros())
        }
        self.adopt();
        w.request_redraw();
    }
    fn user_event(&mut self, _: &ActiveEventLoop, e: Msg) {
        #[cfg(target_os = "macos")]
        {
            self.presented = None;
        }
        self.r.scroll = 0;
        self.r.painted = None;
        match e {
            Msg::Changed(pending) => {
                let files = std::mem::take(&mut *pending.lock().unwrap());
                let mut reload = false;
                for (i, t) in self.r.tabs.iter_mut().enumerate() {
                    if files
                        .iter()
                        .any(|p| *p == t.path || platform::path(p) == t.path)
                    {
                        t.dirty = true;
                        if i == self.r.active {
                            reload = true
                        }
                    }
                }
                if reload {
                    self.r.selection.clear();
                    self.r.save();
                    self.r.hits = Default::default();
                    self.r.jump = None;
                    if let Some(s) = &self.search {
                        s.send(None)
                    }
                    let t = &self.r.tabs[self.r.active];
                    let id = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
                    *self.request.lock().unwrap() = Some((id, t.path.clone(), false));
                    let _ = self.kick.try_send(());
                }
            }
            Msg::Found(id, hits)
                if self
                    .search
                    .as_ref()
                    .is_some_and(|s| s.version.load(Ordering::Acquire) == id)
                    && self.r.active < self.r.tabs.len() =>
            {
                self.r.hits = hits;
                let t = &mut self.r.tabs[self.r.active];
                if t.hit >= self.r.hits.count {
                    t.hit = 0;
                    // A reload may have removed the selected window of
                    // matches. Fetch the first page before navigating.
                    if self.r.hits.count > 0 && self.r.hits.at(0).is_none() {
                        self.query(self.restore);
                        return;
                    }
                }
                if !self.restore {
                    self.go(0)
                }
                if let Some(w) = &self.window {
                    w.request_redraw()
                }
            }
            Msg::Idle => {
                if let Some(w) = &mut self.worker {
                    w.running = false
                }
                if let Some(w) = &self.window {
                    w.request_redraw()
                }
            }
            Msg::Picture(reply) => {
                if let Some(worker) = &mut self.worker {
                    worker.running = false;
                    if worker.wanted(reply.id) {
                        let n = reply.result.as_ref().map_or(0, |p| p.rgba.capacity());
                        self.r
                            .fonts
                            .cache
                            .put(paint::Key::Media(reply.id), reply.result, n);
                        self.r.fonts.cache.invalidate_rows();
                    }
                }
                if let Some(w) = &self.window {
                    w.request_redraw()
                }
            }
            Msg::Ready => {
                if !self.adopt() {
                    return;
                }
                if let Some(w) = &self.window {
                    w.request_redraw()
                }
            }
            _ => {}
        }
    }
    fn window_event(&mut self, l: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(win) = self.window.clone() else {
            return;
        };
        let dpi = platform::dpi(&win);
        let sz = win.inner_size();
        let w = (sz.width as f64 / dpi) as i32;
        if !matches!(
            e,
            WindowEvent::MouseWheel { .. }
                | WindowEvent::RedrawRequested
                | WindowEvent::CursorMoved { .. }
        ) {
            self.r.scroll = 0;
            self.r.painted = None;
        }
        if platform::change(&e) {
            self.r.reset()
        }
        match e {
            WindowEvent::CloseRequested => return l.exit(),
            #[cfg(windows)]
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                platform::update_icons(&win, scale_factor)
            }
            WindowEvent::Resized(_) => {
                #[cfg(target_os = "macos")]
                if self
                    .presented
                    .is_some_and(|(last, scale, _)| last == sz && scale == dpi.to_bits())
                {
                    return;
                }
                self.r.reset()
            }
            WindowEvent::DroppedFile(p) => self.open(vec![p]),
            WindowEvent::ModifiersChanged(m) => {
                self.mods = m.state();
                return;
            }
            WindowEvent::CursorLeft { .. } => {
                self.r.hover = Action::None;
            }
            WindowEvent::Focused(false) if self.r.selection.pressed() => {
                self.r.selection.clear();
                self.pressed_target = None;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = (position.x as i32, position.y as i32);
                self.mouse = ((position.x / dpi) as i32, (position.y / dpi) as i32);
                if self.r.selection.pressed() {
                    if !self.r.selection.update(
                        &mut self.r.fonts.cache,
                        self.pointer,
                        (3. * dpi).round() as u32,
                    ) {
                        return;
                    }
                    self.r.scroll = 0;
                    self.r.painted = None;
                } else if self.r.sizing {
                    self.r.aside = self.mouse.0.clamp(145, 360);
                    self.r.reset()
                } else if self.r.drag {
                    self.motion.moved(Instant::now());
                    self.drag(position.y, sz.height as i32, dpi)
                } else {
                    let (x, y) = self.mouse;
                    let next = Strip::new(w).hit(x, y, self.r.tab_start, self.r.tabs.len());
                    let over_nav = self.r.doc.is_some() && w >= 640 && self.r.toc && y >= BAR;
                    let pointer = if over_nav && (x - self.r.aside).abs() <= 4 {
                        winit::window::CursorIcon::ColResize
                    } else if next != Action::None
                        || over_nav && x < self.r.aside
                        || self.r.hit.iter().any(|&(a, b, z, e, _)| {
                            let (px, py) = (position.x as i32, position.y as i32);
                            px >= a && px < z && py >= b && py < e
                        })
                    {
                        winit::window::CursorIcon::Pointer
                    } else if self.r.doc.is_some() && !over_nav && x < w - 16 && y >= BAR {
                        winit::window::CursorIcon::Text
                    } else {
                        winit::window::CursorIcon::Default
                    };
                    win.set_cursor(pointer);
                    if next == self.r.hover {
                        return;
                    }
                    self.r.hover = next;
                    self.r.scroll = 0;
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.r.selection.update(
                    &mut self.r.fonts.cache,
                    self.pointer,
                    (3. * dpi).round() as u32,
                );
                let target = self.pressed_target.take();
                if self.r.selection.release()
                    && let Some(url) = target
                    && self.target() == Some(url.as_str())
                {
                    self.follow(&url);
                }
                self.r.drag = false;
                self.r.sizing = false
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                if button == MouseButton::Left {
                    self.r.selection.clear();
                    self.pressed_target = None;
                }
                let (x, mut y) = self.mouse;
                if self.find_open() && y >= BAR {
                    if y < BAR + FIND {
                        if x > w - 40 {
                            self.dismiss()
                        } else if x > w - 75 {
                            self.go(1)
                        } else if x > w - 115 {
                            self.go(-1)
                        }
                        #[cfg(target_os = "macos")]
                        {
                            self.presented = None;
                        }
                        win.request_redraw();
                        return;
                    }
                    if x < self.r.aside && self.r.toc && w >= 640 {
                        y -= FIND;
                    }
                }
                if y < BAR {
                    match Strip::new(w).hit(x, y, self.r.tab_start, self.r.tabs.len()) {
                        Action::Theme => {
                            self.r.theme = match self.r.theme {
                                None => Some(!platform::dark(&win)),
                                Some(b) if b != platform::dark(&win) => Some(!b),
                                _ => None,
                            };
                            self.r.reset();
                        }
                        Action::Open => self.open(platform::paths()),
                        Action::Find => self.start_search(&win),
                        Action::Close(i) => self.close(i),
                        Action::Tab(i) if button == MouseButton::Middle => self.close(i),
                        Action::Tab(i) if i != self.r.active => {
                            self.r.save();
                            self.activate(i);
                        }
                        _ => {}
                    }
                } else if self.r.toc && w >= 640 && (x - self.r.aside).abs() <= 4 {
                    self.r.sizing = true
                } else if self.r.toc && w >= 640 && x < self.r.aside && self.r.doc.is_some() {
                    if self.r.doc.as_ref().is_some_and(|d| d.src.stamp.tier() == 3) {
                        y -= 30;
                    }
                    if y < BAR + NAV {
                        self.r.toc = false;
                        self.r.reset()
                    } else if let Some(doc) = &mut self.r.doc {
                        let n = self.r.toc_y + ((y - BAR - NAV) / STEP) as usize;
                        if n < doc.toc.n {
                            self.r.first = doc.toc.get(n).aux as usize;
                            self.r.delta = 0;
                        }
                    }
                } else if w >= 640 && x < 24 && y < BAR + NAV && !self.r.toc {
                    self.r.toc = true;
                    self.r.reset()
                } else if x > w - 16 {
                    self.r.drag = true;
                    self.drag(self.mouse.1 as f64 * dpi, sz.height as i32, dpi)
                } else if self.r.doc.is_none() {
                    self.open(platform::paths())
                } else if button == MouseButton::Left {
                    self.pressed_target = self.target().map(str::to_owned);
                    self.r
                        .selection
                        .press(&mut self.r.fonts.cache, self.pointer);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, v) => v as f64 * 54. * dpi,
                    MouseScrollDelta::PixelDelta(p) => p.y,
                };
                if self.mods.control_key() || self.mods.super_key() {
                    self.zoom(self.r.zoom + dy.signum() as i32)
                } else if self.r.toc
                    && w >= 640
                    && self.mouse.0 < self.r.aside
                    && self.mouse.1 >= BAR
                {
                    self.r.manual = true;
                    self.r.toc_y = self
                        .r
                        .toc_y
                        .saturating_add_signed((-dy / 20.).round() as isize)
                } else {
                    self.r.manual = false;
                    self.pending_note = None;
                    let mut pixels = -dy.clamp(-3000., 3000.) as i32;
                    // Bound each event, not just the sum on the next paint.
                    // Do not let motion beyond the top eat a reverse step.
                    if self.r.first == 0 && pixels < 0 {
                        pixels = pixels.max(-self.r.delta.max(0));
                    }
                    // A wheel tick against the top edge doesn't change the
                    // view. Don't clear the selection behind its highlight.
                    if pixels == 0 {
                        return;
                    }
                    if self.r.selection.active() {
                        self.r.painted = None
                    }
                    self.r.selection.scroll();
                    self.motion.moved(Instant::now());
                    self.r.delta = self.r.delta.saturating_add(pixels);
                    self.r.scroll = self.r.scroll.saturating_add(pixels);
                }
            }
            WindowEvent::Ime(Ime::Commit(s)) => self.insert(&s),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                self.key(event.logical_key)
            }
            WindowEvent::RedrawRequested => {
                if sz.width == 0 || sz.height == 0 || !budget::frame(sz.width, sz.height) {
                    return;
                }
                let start = Instant::now();
                if self.r.doc.is_none() && !self.r.tabs.is_empty() {
                    self.adopt();
                }
                let dark = platform::dark(&win);
                #[cfg(target_os = "macos")]
                let scene = (sz, dpi.to_bits(), dark);
                #[cfg(target_os = "macos")]
                if self.bench.is_none() && self.presented == Some(scene) {
                    sample("retained");
                    return;
                }
                // Win32 softbuffer::resize constructs the replacement DIB
                // before dropping the previous one. Release it first instead.
                #[cfg(windows)]
                if self.dib_size.is_some_and(|old| old != sz) || self.surface.is_none() {
                    drop(self.surface.take());
                    self.dib_size = None;
                    self.r.scroll = 0;
                    let Ok(ctx) = Context::new(win.clone()) else {
                        return;
                    };
                    let Ok(surface) = Surface::new(&ctx, win.clone()) else {
                        return;
                    };
                    self.surface = Some(surface);
                }
                let surface = self.surface.as_mut().unwrap();
                if surface
                    .resize(sz.width.try_into().unwrap(), sz.height.try_into().unwrap())
                    .is_err()
                {
                    return;
                }
                #[cfg(windows)]
                {
                    self.dib_size = Some(sz);
                }
                let Ok(mut b) = surface.buffer_mut() else {
                    return;
                };
                sample("begin-frame");
                if b.age() != 1 {
                    self.r.scroll = 0
                }
                let damage = self.r.scroll != 0 && self.r.painted.is_some() && self.r.doc.is_some();
                self.r
                    .draw(&mut b, sz.width as i32, sz.height as i32, dpi, dark);
                // A missing forward reference can still resolve at EOF. Never
                // present or time a provisional frame with incorrect semantics.
                if self.r.doc.as_ref().is_some_and(|d| d.waiting_for_refs) {
                    return;
                }
                sample("drawn");
                let top = (BAR as f64 * dpi).round() as u32;
                let result = if damage && sz.height > top {
                    b.present_with_damage(&[softbuffer::Rect {
                        x: 0,
                        y: top,
                        width: sz.width.try_into().unwrap(),
                        height: (sz.height - top).try_into().unwrap(),
                    }])
                } else {
                    b.present()
                };
                if result.is_err() {
                    return;
                }
                #[cfg(target_os = "macos")]
                {
                    self.presented = Some(scene);
                }
                sample("presented");
                let mut jobs = std::mem::take(&mut self.r.fonts.jobs);
                if self.motion.delay(!jobs.is_empty()) {
                    jobs.clear();
                }
                if self.worker.is_some() || !jobs.is_empty() {
                    self.worker
                        .get_or_insert_with(|| media::Worker::new(self.proxy.clone()))
                        .sync(jobs)
                }
                self.after_frame(start, l);
                return;
            }
            _ => return,
        }
        #[cfg(target_os = "macos")]
        {
            self.presented = None;
        }
        win.request_redraw();
    }
}
impl App {
    fn after_frame(&mut self, start: Instant, l: &ActiveEventLoop) {
        let Some((f, k)) = self.bench else { return };
        if f == usize::MAX {
            return;
        }
        if self.r.doc.is_none() && !self.r.tabs.is_empty() {
            self.loading_frames += 1;
            if self.r.status != "正在打开…" {
                eprintln!("{}", self.r.status);
                l.exit()
            }
            return;
        }
        let n = self.r.doc.as_ref().map_or(0, |d| d.total);
        let partial = self.r.doc.as_ref().is_some_and(Doc::partial);
        if k == 0 && f == 0 && !self.first_sent {
            self.first_sent = true;
            let t = self.timing;
            println!(
                "adopted_us={} loading_frames={}",
                self.adopted_us, self.loading_frames
            );
            println!(
                "read_us={} index_us={} ready_us={} frame_us={} partial={} indexed={}",
                t.read_us,
                t.index_us,
                t.ready_us,
                start.elapsed().as_micros(),
                partial,
                self.r.doc.as_ref().map_or(0, |d| d.indexed)
            );
            println!(
                "first_ms={:.2} rows={n} tabs={}",
                self.started.elapsed().as_secs_f64() * 1000.,
                self.r.tabs.len()
            );
        }
        if partial {
            return;
        }
        if k == 0 && f == 0 {
            println!(
                "complete_us={} full_index_us={} rows={n}",
                self.started.elapsed().as_micros(),
                self.timing.index_us
            )
        }
        self.frames.push(start.elapsed().as_micros());
        if self.soak && self.r.tabs.len() > 1 && k < 200 {
            if k % 20 == 0 {
                println!(
                    "switch={} elapsed_ms={}",
                    k,
                    self.started.elapsed().as_millis()
                )
            }
            self.r.save();
            self.activate(k % self.r.tabs.len());
            self.bench = Some((0, k + 1));
        } else if self.soak && self.r.tabs.len() == 1 && n > 0 && f < 20000 {
            if f % 1000 == 0 {
                #[cfg(unix)]
                {
                    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
                    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
                    println!(
                        "leg={} peak={} used={} first={} charged={} pages_bytes={} evictions={}",
                        f / 1000,
                        u.ru_maxrss,
                        self.r.fonts.cache.used,
                        self.r.first,
                        budget::CACHE.live(),
                        budget::PAGES.live(),
                        self.r.fonts.cache.evictions
                    );
                }
            }
            let q = (f % 1000 + 1) as f64 / 1000.;
            let pct = if f / 1000 % 2 == 0 { q } else { 1. - q };
            self.r.first = self.r.doc.as_ref().unwrap().seek(pct);
            self.r.delta = 0;
            self.bench = Some((f + 1, k))
        } else if f < 120 && n > 0 && k == 0 {
            self.r.delta += 48;
            if f % 20 == 19 {
                self.r.first = n * (f + 1) / 120;
                self.r.delta = 0
            }
            self.bench = Some((f + 1, k))
        } else if !self.soak && k + 1 < self.r.tabs.len() {
            self.r.save();
            self.activate(k);
            self.bench = Some((0, k + 1));
        } else {
            self.frames.sort_unstable();
            budget::report();
            println!(
                "evictions={} cache_live={}",
                self.r.fonts.cache.evictions,
                budget::CACHE.live()
            );
            #[cfg(unix)]
            {
                let mut u: libc::rusage = unsafe { std::mem::zeroed() };
                unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
                println!("peak_rss={} bytes", u.ru_maxrss);
            }
            println!(
                "frames={} p50_work_us={} p95_work_us={} p99_work_us={} max_us={} cache={} total_ms={}",
                self.frames.len(),
                self.frames[self.frames.len() / 2],
                self.frames[self.frames.len() * 95 / 100],
                self.frames[self.frames.len() * 99 / 100],
                self.frames.last().unwrap(),
                self.r.fonts.cache.used,
                self.started.elapsed().as_millis()
            );
            self.bench = Some((usize::MAX, k));
            l.exit();
            return;
        }
        self.window.as_ref().unwrap().request_redraw();
    }
}
#[cfg(target_os = "macos")]
fn sample(stage: &str) {
    if !PROBE.load(Ordering::Relaxed) {
        return;
    }
    // proc_pid_rusage writes exactly the requested version of rusage_info.
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::uninit();
    unsafe {
        if libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V2,
            info.as_mut_ptr().cast(),
        ) == 0
        {
            let v = info.assume_init();
            eprintln!(
                "stage={stage} resident={} footprint={}",
                v.ri_resident_size, v.ri_phys_footprint
            );
        }
    }
}
#[cfg(not(target_os = "macos"))]
fn sample(_: &str) {}
#[cfg(target_os = "macos")]
static PROBE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn main() {
    #[cfg(target_os = "macos")]
    PROBE.store(
        std::env::args_os().any(|v| v == "--idle-probe"),
        Ordering::Relaxed,
    );
    sample("main");
    let ev = EventLoop::<Msg>::with_user_event().build().unwrap();
    sample("event-loop");
    let _queues = budget::QUEUES.take(budget::M).unwrap();
    let _drawing = budget::DRAW.take(budget::M).unwrap();
    let mut app = App::new(ev.create_proxy());
    sample("reader");
    let mut files = vec![];
    for arg in std::env::args_os().skip(1) {
        if arg == "--idle-probe" {
            app.idle_probe = true
        } else if arg == "--stress" {
            app.soak = true;
            app.bench = Some((0, 0))
        } else if arg == "--bench" {
            app.bench = Some((0, 0))
        } else {
            files.push(PathBuf::from(arg))
        }
    }
    app.open(files);
    ev.run_app(&mut app).unwrap()
}

#[cfg(test)]
mod checks {
    use super::*;
    use std::io::Write;
    fn doc(b: &[u8]) -> Doc {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(b).unwrap();
        Doc::new(Source::open(f.path()).unwrap(), || false).unwrap()
    }
    #[test]
    fn context() {
        let _session = crate::budget::reader_session();
        let mut d=doc(format!("# Heading\n\n[ref][Z]\n\n~~~rust\n/*\n{}\n*/\n~~~\n\nA|B\n---|---\nx|y\nx|z\n\n[z]: /ok\n","## not a heading\n".repeat(2000)).as_bytes());
        assert_eq!(d.toc.n, 1);
        assert_eq!(d.title(0).1, "Heading");
        assert_eq!(
            structure::definition(&d.src, &mut d.refs, "Z").as_deref(),
            Some("/ok")
        );
        assert_eq!(d.rows.get(3).kind, structure::IN_COMMENT);
        assert_eq!(d.rows.get(d.total - 1).kind, structure::ALT);
        assert_eq!(d.code(2).unwrap().lines().count(), 2003);
        let mut fonts = Fonts::new();
        let r = layout::row(&mut d, 1, &mut fonts, 16, 720);
        assert_eq!(r.links[0].3, "/ok");
    }
    #[test]
    fn utf8_split() {
        let _session = crate::budget::reader_session();
        let t = "文".repeat(100000);
        let mut d = doc(t.as_bytes());
        let mut n = 0;
        for i in 0..d.total {
            let b = d.rows.get(i);
            assert!(b.len <= 8192);
            n += b.len as usize;
        }
        assert_eq!(n, t.len())
    }
    #[test]
    fn spill() {
        let mut a = index::Records::new(32);
        for i in 0..9000 {
            a.push(index::Block {
                at: i,
                ..Default::default()
            })
            .unwrap()
        }
        a.seal().unwrap();
        for i in [0, 8999, 5050, 2, 1024] {
            assert_eq!(a.get(i).at, i as u32)
        }
    }
    #[test]
    fn bounded() {
        let _session = crate::budget::reader_session();
        let mut c = Cache::new();
        for i in 0..500 {
            c.put(paint::Key::Page(i), vec![0u8; 65536], 65536);
            assert!(c.used <= 4 << 20);
        }
    }
    #[test]
    #[ignore]
    fn snapshot() {
        let _session = crate::budget::reader_session();
        let mut r = Reader::default();
        let path = PathBuf::from("corpus/mixed-01.md").canonicalize().unwrap();
        r.doc = Some(Doc::new(Source::open(&path).unwrap(), || false).unwrap());
        r.tabs.push(Tab {
            name: "墨阅 · 阅读样本.md".into(),
            path,
            ..Default::default()
        });
        snapshot_views(&mut r, "runs/preview.png", "runs/dark.png");
    }
    #[test]
    #[ignore = "generate the offline Windows visual check"]
    fn acceptance_snapshot() {
        let _session = crate::budget::reader_session();
        let path = PathBuf::from("tools/acceptance.md").canonicalize().unwrap();
        let mut r = Reader::default();
        r.doc = Some(Doc::new(Source::open(&path).unwrap(), || false).unwrap());
        r.tabs.push(Tab {
            name: "acceptance.md".into(),
            path,
            ..Default::default()
        });
        for (i, fragment) in ["引用与列表", "引用、脚注与-html"].iter().enumerate() {
            r.first = r.doc.as_mut().unwrap().fragment(fragment).unwrap();
            snapshot_views(&mut r, &format!("runs/a{i}.png"), &format!("runs/b{i}.png"));
        }
    }
    #[test]
    #[ignore = "extract test_md.zip as documented in README.md"]
    fn html_snapshot() {
        let _session = crate::budget::reader_session();
        let path = PathBuf::from("runs/html/fixture.md");
        let mut r = Reader::default();
        r.doc = Some(Doc::new(Source::open(&path).unwrap(), || false).unwrap());
        r.tabs.push(Tab {
            name: "README.md".into(),
            path,
            ..Default::default()
        });
        let doc = r.doc.as_mut().unwrap();
        let settings = doc.fragment("eslint-plugin-jsdoc-settings-allow-tags-private-or-internal-to-disable-rules-for-that-comment-block").unwrap();
        for (i, row) in [0, settings].into_iter().enumerate() {
            r.first = row;
            snapshot_views(
                &mut r,
                &format!("runs/html/light-{i}.png"),
                &format!("runs/html/dark-{i}.png"),
            );
        }
    }
    pub(crate) fn snapshot_views(r: &mut Reader, light_path: &str, dark_path: &str) {
        std::fs::create_dir_all("runs").unwrap();
        for dark in [false, true] {
            r.theme = Some(dark);
            r.reset();
            let mut b = vec![0; 1280 * 800];
            r.draw(&mut b, 1280, 800, 1., false);
            for _ in 0..8 {
                if r.fonts.jobs.is_empty() {
                    break;
                }
                for job in std::mem::take(&mut r.fonts.jobs) {
                    let p = media::render(&job, || false);
                    let size = p.as_ref().map_or(0, |v| v.rgba.capacity());
                    r.fonts.cache.put(paint::Key::Media(job.key()), p, size);
                }
                r.fonts.cache.invalidate_rows();
                r.draw(&mut b, 1280, 800, 1., false);
            }
            let bytes: Vec<u8> = b
                .iter()
                .flat_map(|x| x.to_be_bytes().into_iter().skip(1))
                .collect();
            image::save_buffer(
                if dark { dark_path } else { light_path },
                &bytes,
                1280,
                800,
                image::ColorType::Rgb8,
            )
            .unwrap();
        }
    }
}

#[cfg(test)]
mod stress_tests {
    use super::*;
    #[test]
    #[ignore]
    fn thresholds() {
        let _session = crate::budget::reader_session();
        for len in [
            15999999, 16000000, 16000001, 32000000, 64000000, 128000000, 255999999, 256000000,
            256000001,
        ] {
            let start = Instant::now();
            let file = PathBuf::from(format!("corpus/bytes-{len}.md"));
            let src = Source::open(&file).unwrap();
            let tier = src.stamp.tier();
            assert_eq!(
                tier,
                if len <= 16000000 {
                    1
                } else if len <= 256000000 {
                    2
                } else {
                    3
                }
            );
            let mut d = Doc::new(src, || false).unwrap();
            let elapsed = start.elapsed();
            let mut fonts = Fonts::new();
            fonts.cache.reset(false);
            for percent in [0., 0.2, 0.5, 0.8, 1.] {
                let i = d.seek(percent);
                let r = layout::row(&mut d, i, &mut fonts, 16, 780);
                assert!(r.h > 0)
            }
            let bytes = d.index_bytes();
            println!(
                "bytes={len} tier={tier} blocks={} toc={} index_capacity={} index_time={elapsed:?}",
                d.total, d.toc.n, bytes
            );
            assert!(bytes < if tier == 1 { 12 << 20 } else { 1000000 });
        }
    }
    #[test]
    #[ignore]
    fn image_and_graphs() {
        let _session = crate::budget::reader_session();
        let path = std::fs::canonicalize("corpus/small.md").unwrap();
        let mut doc = Doc::new(Source::open(&path).unwrap(), || false).unwrap();
        let mut fonts = Fonts::new();
        let mut pixels = vec![0; 1280 * 800];
        let mut c = Canvas {
            p: &mut pixels,
            w: 1280,
            top: 0,
            bottom: 800,
            c: LIGHT,
            d: 1.,
            fonts: &mut fonts,
        };
        let mut pass = [0; 4];
        let mut failed = [0; 4];
        for i in 0..doc.total {
            let r = layout::row(&mut doc, i, c.fonts, 16, 860);
            layout::paint(&mut c, &r, 0, 0, 16, 860, None, None);
            for job in std::mem::take(&mut c.fonts.jobs) {
                let pic = media::render(&job, || false);
                if pic.is_some() {
                    pass[job.kind as usize] += 1
                } else {
                    failed[job.kind as usize] += 1
                }
            }
        }
        println!("pass={pass:?}, fallback={failed:?}");
        assert_eq!(pass, [6, 2, 1, 1]);
        assert_eq!(failed, [1, 1, 0, 0])
    }
}

#[cfg(test)]
mod more {
    use super::*;
    #[test]
    #[ignore = "requires the generated mixed-01.md"]
    fn quote_drag_pixels() {
        use std::io::{BufRead, BufReader};
        let _session = crate::budget::reader_session();
        let path = std::env::var_os("MOREAD_MIXED")
            .map_or_else(|| PathBuf::from("corpus/mixed-01.md"), PathBuf::from);
        let mut input = BufReader::new(std::fs::File::open(&path).unwrap());
        let mut line = String::new();
        let mut offset = 0;
        loop {
            line.clear();
            let n = input.read_line(&mut line).unwrap();
            assert_ne!(n, 0, "missing section");
            if line.contains("第 03419 节") {
                break;
            }
            offset += n;
        }
        let mut doc = Doc::new(Source::open(&path).unwrap(), || false).unwrap();
        let section = doc.locate(offset as u64);
        eprintln!("section offset={offset} row={section}");
        let mut r = Reader::default();
        r.tabs.push(Tab {
            name: "mixed-01.md".into(),
            path,
            ..Default::default()
        });
        r.doc = Some(doc);
        let (w, h) = (1280, 800);
        let mut buf = vec![0; (w * h) as usize];
        let mut full = buf.clone();
        std::fs::create_dir_all("runs/quote").unwrap();
        for (dpi, dark) in [(1., false), (1.25, true), (1.5, false), (2., true)] {
            r.reset();
            for pct in [0.0, 0.72, 0.93, 0.01, 0.85] {
                r.first = r.doc.as_ref().unwrap().seek(pct);
                r.delta = 0;
                r.draw(&mut buf, w, h, dpi, dark);
            }
            r.first = section;
            r.delta = 0;
            for dy in [0, 17, 48, -31, -21, 95, -87] {
                r.delta += dy;
                r.scroll = dy;
                r.draw(&mut buf, w, h, dpi, dark);
                full.fill(0);
                r.draw(&mut full, w, h, dpi, dark);
                let different = buf.iter().zip(&full).filter(|(a, b)| a != b).count();
                assert_eq!(different, 0, "section 03419 dpi={dpi} dy={dy}");
                if dy == 0 {
                    // A full redraw can repeat the same layout bug. Check
                    // that the checkbox is actually below the quote bar.
                    let palette = if dark { DARK } else { LIGHT };
                    let unit = |n: f64| (dpi * n).round() as i32;
                    let aside = if w >= unit(640.) { unit(246.) } else { 0 };
                    let col =
                        aside + (w - aside - (w - aside - unit(60.)).clamp(50, unit(900.))) / 2;
                    let mut edge = buf
                        .chunks_exact(w as usize)
                        .enumerate()
                        // The next section may have its own quote in this frame.
                        .skip(unit(100.) as usize)
                        .take(unit(110.) as usize)
                        .map(|(y, row)| (y, row[col as usize]));
                    let bar_end = edge
                        .clone()
                        .filter(|&(_, c)| c == palette[5])
                        .map(|v| v.0)
                        .next_back()
                        .unwrap();
                    let check_top = edge.find(|&(_, c)| c == palette[7]).unwrap().0;
                    assert!(bar_end < check_top, "bar={bar_end} checkbox={check_top}");
                    let bytes: Vec<_> = buf
                        .iter()
                        .flat_map(|p| p.to_be_bytes().into_iter().skip(1))
                        .collect();
                    image::save_buffer(
                        format!("runs/quote/03419-{dpi}.png"),
                        &bytes,
                        w as u32,
                        h as u32,
                        image::ColorType::Rgb8,
                    )
                    .unwrap();
                }
            }
        }
    }
    #[test]
    fn distinct_tab_positions_queries_and_changed_text() {
        let _session = crate::budget::reader_session();
        let dir = tempfile::tempdir().unwrap();
        let mut reader = Reader::default();
        for k in 0..20 {
            let path = dir.path().join(format!("资料 {k}.md"));
            let text = format!(
                "{}# 重名标题\n\n{}\n\n# 重名标题\n\n唯一标记 {k} {}\n",
                "前文\n\n".repeat(20 + k),
                "a".repeat(200),
                "文".repeat(200)
            );
            std::fs::write(&path, text).unwrap();
            reader.tabs.push(Tab {
                path,
                find: true,
                query: format!("唯一标记 {k} "),
                ..Default::default()
            });
        }
        let open = |r: &mut Reader, k: usize| {
            r.active = k;
            let src = Source::open(&r.tabs[k].path).unwrap();
            r.hits = search::find(&src, &r.tabs[k].query, 0, || false).unwrap();
            assert_eq!(r.hits.count, 1);
            r.restore_document(Doc::new(src, || false).unwrap());
        };
        for k in 0..20 {
            open(&mut reader, k);
            reader.first = reader.doc.as_ref().unwrap().total - 2;
            reader.delta = k as i32;
            reader.save();
            reader.doc = None;
        }
        for step in 0..200 {
            let k = step * 7 % 20;
            open(&mut reader, k);
            assert_eq!(reader.first, reader.doc.as_ref().unwrap().total - 2);
            assert_eq!(reader.delta, k as i32);
            let tab = &reader.tabs[k];
            assert_eq!(
                reader.hits.at(tab.hit),
                Some(tab.anchor + "# 重名标题\n\n".len() as u64)
            );
            reader.save();
            reader.doc = None;
        }
        let p = &reader.tabs[7].path;
        let old = std::fs::read_to_string(p).unwrap();
        std::fs::write(p, format!("{}{}", "插入段落\n\n".repeat(42), old)).unwrap();
        open(&mut reader, 7);
        assert_eq!(reader.first, reader.doc.as_ref().unwrap().total - 2);
        assert_eq!(reader.delta, 7);
    }
    #[test]
    fn paged_active_replace_keeps_visible_paragraph() {
        use std::io::Write;
        let _session = crate::budget::reader_session();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("active.md");
        let make = |n: usize| {
            let mut tmp = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            {
                let mut out = std::io::BufWriter::new(tmp.as_file_mut());
                let body = "z".repeat(70);
                for i in 0..n {
                    writeln!(out, "ADD {i:06} {body}\n").unwrap()
                }
                for i in 0..250000 {
                    writeln!(out, "ROW {i:06} {body}\n").unwrap()
                }
                out.flush().unwrap();
            }
            tmp.persist(&path).unwrap();
        };
        make(0);
        let open = || Doc::new(Source::open(&path).unwrap(), || false).unwrap();
        let mut r = Reader::default();
        r.tabs.push(Tab {
            path: path.clone(),
            ..Default::default()
        });
        r.restore_document(open());
        assert_eq!(r.doc.as_ref().unwrap().src.stamp.len, 20750000);
        r.first = 125295;
        r.delta = 7;
        r.draw(&mut vec![0; 1280 * 800], 1280, 800, 1., false);
        assert!(r.tabs[0].sample.starts_with(b"ROW 125295"));
        make(5000);
        assert!(r.doc.as_ref().unwrap().src.checked().is_err());
        r.fonts.cache.reset(false);
        r.save(); // Changed
        let fresh = open();
        r.save(); // Ready
        r.restore_document(fresh);
        assert_eq!((r.first, r.delta), (130295, 7));
        let d = r.doc.as_mut().unwrap();
        let pos = d.block(r.first).0;
        assert_eq!(d.src.read(pos, 10).unwrap(), b"ROW 125295");
        r.draw(&mut vec![0; 1280 * 800], 1280, 800, 1., false);
        make(0);
        r.save();
        r.restore_document(open());
        assert_eq!((r.first, r.delta), (125295, 7));
    }
    #[test]
    fn media_resumes_once_for_the_last_viewport() {
        let mut m = Motion::default();
        let start = Instant::now();
        let at = |ms| start + std::time::Duration::from_millis(ms);
        assert!(!m.delay(true));
        m.moved(start);
        assert!(m.delay(true));
        m.moved(at(32));
        assert!(!m.resume(at(64)));
        assert!(m.resume(at(96)));
        assert!(!m.resume(at(97)));
        assert!(!m.delay(true));
        m.moved(at(100));
        assert!(m.delay(true));
        assert!(!m.delay(false));
        assert!(!m.resume(at(164)));
    }
    #[test]
    fn drag_uses_physical_track_through_both_turns() {
        for top in [70, 88, 105, 140] {
            let mut prev = -1.;
            for y in top..800 {
                let p = track_progress(y as f64, 800, top);
                assert!(p > prev);
                prev = p;
            }
            assert_eq!(prev, 1.);
            assert_eq!(track_progress(top as f64, 800, top), 0.);
        }
    }
    #[test]
    fn retained_pixels() {
        let _session = crate::budget::reader_session();
        let mut f = tempfile::NamedTempFile::new().unwrap();
        use std::io::Write;
        for k in 0..500 {
            writeln!(f, "## Heading {k}\n\nLine value **section** {k}.\n").unwrap();
        }
        let mut r = Reader::default();
        r.tabs.push(Tab::default());
        r.doc = Some(Doc::new(Source::open(f.path()).unwrap(), || false).unwrap());
        for (w, h, d, theme) in [
            (840, 550, 1., false),
            (525, 450, 1.25, true),
            (1440, 900, 1.5, false),
            (1680, 1100, 2., true),
        ] {
            r.first = 0;
            r.delta = 0;
            r.reset();
            let mut buf = vec![0; (w * h) as usize];
            r.draw(&mut buf, w, h, d, theme);
            for dy in [
                20, 20, 53, 80, -20, 118, -72, -30, -101, -105, 74, -91, 81, 29,
            ] {
                if dy == 29 {
                    // Simulate a scrollbar seek coalesced with a wheel step.
                    r.first = 317;
                    r.delta = 0;
                }
                r.delta += dy;
                r.scroll = dy;
                r.draw(&mut buf, w, h, d, theme);
                let mut other = vec![0; (w * h) as usize];
                r.draw(&mut other, w, h, d, theme);
                let n = buf.iter().zip(other.iter()).filter(|(a, b)| a != b).count();
                assert_eq!(n, 0, "scale={d} dy={dy}, first={}", r.first);
            }
        }
    }
}

#[test]
fn mailbox_coalesces_and_discards_stale_generations() {
    let slot = Mailbox::default();
    let sample = || Err(std::io::Error::other("fixture"));
    assert!(slot.publish(1, sample(), Timing::default()));
    assert!(!slot.publish(
        1,
        sample(),
        Timing {
            ready_us: 123,
            ..Timing::default()
        }
    ));
    assert_eq!(slot.take(1).unwrap().1.ready_us, 123);
    assert!(slot.take(1).is_none());
    assert!(slot.publish(2, sample(), Timing::default()));
    assert!(slot.take(3).is_none());
}
