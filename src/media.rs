use crate::{Msg, platform};
use mermaid_rs_renderer as mm;
use resvg::{tiny_skia, usvg};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufReader, Read},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
};
use winit::event_loop::EventLoopProxy;
#[derive(Clone, Debug, Hash)]
pub struct Job {
    pub kind: u8,
    pub text: String,
    pub root: PathBuf,
    pub width: i32,
    pub size: i32,
    pub dark: bool,
}
impl Job {
    pub fn key(&self) -> u64 {
        let mut s = DefaultHasher::new();
        self.hash(&mut s);
        s.finish()
    }
}
pub const MERMAID: u8 = 0;
pub const INLINE: u8 = 1;
pub const MATH: u8 = 2;
pub const IMAGE: u8 = 3;
pub struct Pic {
    pub w: i32,
    pub h: i32,
    pub rgba: Vec<u8>,
}
pub struct Reply {
    pub id: u64,
    pub result: Option<Pic>,
    _workspace: Option<crate::budget::Lease>,
}
pub struct Worker {
    state: Arc<Mutex<Vec<Job>>>,
    tx: mpsc::SyncSender<()>,
    pub running: bool,
}
impl Worker {
    pub fn new(proxy: EventLoopProxy<Msg>) -> Self {
        let state = Arc::new(Mutex::new(Vec::<Job>::new()));
        let q = state.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            while rx.recv().is_ok() {
                let j = q.lock().unwrap().first().cloned();
                if let Some(job) = j {
                    let id = job.key();
                    let stale = || !q.lock().unwrap().iter().any(|j| j.key() == id);
                    // Retain the admission until the UI transfers the result to the LRU.
                    let permit = crate::budget::WORK.take(16 << 20).ok();
                    let result = permit.as_ref().and_then(|_| {
                        std::panic::catch_unwind(|| render(&job, stale)).unwrap_or(None)
                    });
                    if proxy
                        .send_event(Msg::Picture(Reply {
                            id,
                            result,
                            _workspace: permit,
                        }))
                        .is_err()
                    {
                        break;
                    }
                } else {
                    let _ = proxy.send_event(Msg::Idle);
                }
            }
        });
        Self {
            tx,
            state,
            running: false,
        }
    }
    pub fn sync(&mut self, jobs: Vec<Job>) {
        let any = !jobs.is_empty();
        *self.state.lock().unwrap() = jobs;
        if any && !self.running {
            self.running = true;
            let _ = self.tx.try_send(());
        }
    }
    pub fn wanted(&self, id: u64) -> bool {
        self.state.lock().unwrap().iter().any(|j| j.key() == id)
    }
}
fn measure(t: &str, size: f32) -> f32 {
    thread_local! {static LATIN:Option<memmap2::Mmap>=platform::font(0)}
    LATIN.with(|v| {
        let f = v.as_ref().and_then(|b| swash::FontRef::from_index(b, 0));
        let Some(f) = f else {
            return t.chars().count() as f32 * size;
        };
        let map = f.charmap();
        let m = f.glyph_metrics(&[]).scale(size);
        t.chars()
            .map(|c| {
                if c as u32 >= 0x2e80 {
                    size
                } else {
                    m.advance_width(map.map(c))
                }
            })
            .sum()
    })
}
fn dimensions(w: f32, h: f32, target: f32, width: i32) -> Option<(u32, u32, f32)> {
    if !(w > 0. && h > 0. && w.is_finite() && h.is_finite()) {
        return None;
    }
    let scale = target
        .min(width.min(4096) as f32 / w)
        .min(2048. / h)
        .min((720000. / (w * h)).sqrt());
    if scale <= 0.0 {
        return None;
    }
    Some((
        (w * scale).ceil().max(1.) as u32,
        (h * scale).ceil().max(1.) as u32,
        scale,
    ))
}
fn local(root: &Path, text: &str) -> Option<std::fs::File> {
    if text.len() > 2048
        || text.contains([':', '\\', '\0'])
        || text.starts_with('/')
        || text.contains('%')
    {
        return None;
    }
    let mut p = root.to_owned();
    for c in Path::new(text).components() {
        match c {
            Component::Normal(s) => {
                p.push(s);
                let m = std::fs::symlink_metadata(&p).ok()?;
                if m.file_type().is_symlink() {
                    return None;
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if m.file_attributes() & 0x400 != 0 {
                        return None;
                    }
                }
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    let path = p.canonicalize().ok()?;
    if !path.starts_with(root) {
        return None;
    }
    let f = std::fs::File::open(&path).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > 8_000_000 || platform::opened_path(&f)? != path {
        return None;
    }
    Some(f)
}
fn photo(j: &Job, cancel: &impl Fn() -> bool) -> Option<Pic> {
    let f = local(&j.root, &j.text)?;
    let mut reader = image::ImageReader::new(BufReader::new(f.take(8_000_000)))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(8 << 20);
    reader.limits(limits);
    use image::ImageDecoder;
    let decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if decoder.total_bytes() > 6 << 20 || w as u64 * h as u64 > 3_000_000 || cancel() {
        return None;
    }
    let (a, b, _) = dimensions(w as f32, h as f32, 1., j.width)?;
    let img = image::DynamicImage::from_decoder(decoder).ok()?;
    if cancel() {
        return None;
    }
    let mut rgba = img.thumbnail_exact(a, b).into_rgba8().into_raw();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u16;
        for c in &mut px[..3] {
            *c = (*c as u16 * a / 255) as u8
        }
    }
    Some(Pic {
        w: a as i32,
        h: b as i32,
        rgba,
    })
}
pub fn render(j: &Job, cancel: impl Fn() -> bool) -> Option<Pic> {
    if cancel() {
        return None;
    }
    if j.kind == IMAGE {
        return photo(j, &cancel);
    }
    let t = j.text.trim();
    if t.is_empty() || t.len() > 8192 {
        return None;
    }
    let mut opt = usvg::Options::default();
    opt.image_href_resolver = usvg::ImageHrefResolver {
        resolve_data: Box::new(|_, _, _| None),
        resolve_string: Box::new(|_, _| None),
    };
    let (svg, scale) = if j.kind == MERMAID {
        let typ = t.split_whitespace().next()?;
        if !matches!(
            typ,
            "graph"
                | "flowchart"
                | "sequenceDiagram"
                | "classDiagram"
                | "stateDiagram"
                | "stateDiagram-v2"
                | "pie"
                | "gantt"
        ) || t.contains("%%{")
            || t.contains("click ")
            || t.matches("subgraph").count() > 32
            || t.lines().count() > 500
        {
            return None;
        }
        let _ = mm::text_metrics::MEASURE.set(measure);
        let mut theme = if j.dark {
            mm::Theme::dark()
        } else {
            mm::Theme::modern()
        };
        let family = if cfg!(windows) { "Segoe UI" } else { "Arial" };
        theme.font_family = family.into();
        let config = mm::LayoutConfig::default();
        let parsed = mm::parse_mermaid_strict(t).ok()?;
        if cancel() || parsed.graph.nodes.len() > 500 || parsed.graph.edges.len() > 1000 {
            return None;
        }
        let layout = mm::compute_layout(&parsed.graph, &theme, &config);
        if cancel() {
            return None;
        }
        let svg = mm::render_svg(&layout, &theme, &config);
        if svg.contains("<image") || svg.contains("<script") || svg.contains("<foreignObject") {
            return None;
        }
        opt.font_family = family.into();
        opt.fontdb_mut().set_sans_serif_family(family);
        for i in [0, 1, 3] {
            let _ = opt.fontdb_mut().load_font_file(platform::font_path(i));
        }
        (svg, j.size as f32 / 15.)
    } else {
        if t.len() > 2048
            || t.matches('{').count() > 96
            || t.matches('\\').count() > 128
            || t.contains("\\input")
            || t.contains("\\def")
        {
            return None;
        }
        let font = latex_rust::MathFont::stix_two_math().ok()?;
        let mut o = latex_rust::SvgOptions::new();
        o.display = j.kind == MATH;
        o.color = if j.dark {
            latex_rust::Color::rgb(208, 195, 250)
        } else {
            latex_rust::Color::rgb(76, 47, 135)
        };
        (
            latex_rust::latex_to_svg(t, &font, &o).ok()?,
            j.size as f32 / 16. * if j.kind == MATH { 1.25 } else { 1. },
        )
    };
    if cancel() || svg.len() > 2_000_000 {
        return None;
    }
    let tree = usvg::Tree::from_str(&svg, &opt).ok()?;
    let sz = tree.size();
    let (w, h, s) = dimensions(sz.width(), sz.height(), scale, j.width)?;
    if cancel() {
        return None;
    }
    let mut p = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(s, s),
        &mut p.as_mut(),
    );
    if cancel() {
        return None;
    }
    Some(Pic {
        w: w as i32,
        h: h as i32,
        rgba: p.take(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn job(kind: u8, t: &str) -> Job {
        Job {
            kind,
            text: t.into(),
            root: std::env::current_dir().unwrap(),
            width: 720,
            size: 18,
            dark: false,
        }
    }
    #[test]
    fn graphs() {
        for t in [
            "flowchart TD\n A[开始] --> B[结束]",
            "sequenceDiagram\n A->>B: hello",
            "stateDiagram-v2\n [*] --> Ready",
            "classDiagram\n Foo <|-- Bar",
            "pie title Example\n \"A\" : 10\n \"B\" : 20",
            "gantt\n dateFormat YYYY-MM-DD\n section A\n Task :a1, 2026-01-01, 3d",
        ] {
            let now = std::time::Instant::now();
            let p = render(&job(MERMAID, t), || false).expect(t);
            println!(
                "{} {}x{} {:?}",
                t.lines().next().unwrap(),
                p.w,
                p.h,
                now.elapsed()
            );
            assert!(p.rgba.chunks_exact(4).any(|b| b[3] > 0));
        }
        assert!(render(&job(MERMAID, "bad syntax"), || false).is_none());
        assert!(render(&job(MERMAID, "graph LR\n A-->B"), || true).is_none())
    }
    #[test]
    fn tex() {
        for t in [
            "x^2",
            r"\sqrt{2}",
            r"\frac{a}{b}",
            r"\int_0^1 x dx",
            r"\sum_{i=1}^n i",
            r"\alpha+\pi",
        ] {
            let p = render(&job(MATH, t), || false).expect(t);
            println!("{t} {}x{}", p.w, p.h);
        }
        assert!(render(&job(MATH, r"\unsupported{X}"), || false).is_none())
    }
    #[test]
    fn paths() {
        for p in [
            "../f",
            "/tmp/foo",
            "file:///etc/passwd",
            "https://test/a",
            "C:/file",
            "\\\\host\\a",
            "foo%2fa",
        ] {
            assert!(local(Path::new("."), p).is_none())
        }
    }
}
