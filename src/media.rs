use crate::{
    Msg,
    budget::{JobBudget, M, MEDIA_LIMIT},
    platform,
};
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
                    crate::sample(&format!("worker-start {} {}",job.kind,job.text.lines().next().unwrap_or("").len()));
                    let id = job.key();
                    let stale = || !q.lock().unwrap().iter().any(|j| j.key() == id);
                    // Retain the admission until the UI transfers the result to the LRU.
                    let permit = crate::budget::WORK.take(MEDIA_LIMIT).ok();
                    let result = permit.as_ref().and_then(|_| {
                        std::panic::catch_unwind(|| render(&job, stale)).unwrap_or(None)
                    });
                    crate::sample("worker-done");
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
const PIXELS: usize = 3 * M;
const DECODE: usize = 6 * M;
fn rgba_size(w: u32, h: u32) -> Option<usize> {
    let n = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    (n > 0 && n <= PIXELS).then_some(n)
}

// Box average directly into premultiplied RGBA. No full-resolution RGBA
// conversion and no second thumbnail. Input is native-endian from ImageDecoder.
fn thumbnail(
    raw: &[u8],
    format: image::ColorType,
    (w, h): (u32, u32),
    (a, b): (u32, u32),
    budget: &JobBudget,
    cancel: &impl Fn() -> bool,
) -> Option<Pic> {
    use image::ColorType::*;
    let channels = match format {
        L8 | L16 => 1,
        La8 | La16 => 2,
        Rgb8 | Rgb16 => 3,
        Rgba8 | Rgba16 => 4,
        _ => return None,
    };
    let stride = format.bytes_per_pixel() as usize;
    if a > w || b > h || (w as usize).checked_mul(h as usize)?.checked_mul(stride)? != raw.len() {
        return None;
    }
    let mut rgba = budget.buffer(rgba_size(a, b)?)?;
    for y in 0..b {
        if y % 16 == 0 && cancel() {
            return None;
        }
        let y0 = y * h / b;
        let y1 = (y + 1) * h / b;
        for x in 0..a {
            let x0 = x * w / a;
            let x1 = (x + 1) * w / a;
            let mut sum = [0u64; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = (sy * w + sx) as usize * stride;
                    let channel = |k: usize| {
                        if stride == channels {
                            raw[i + k] as u64
                        } else {
                            let p = i + k * 2;
                            (u16::from_ne_bytes([raw[p], raw[p + 1]]) >> 8) as u64
                        }
                    };
                    let alpha = if channels % 2 == 0 {
                        channel(channels - 1)
                    } else {
                        255
                    };
                    for (k, v) in sum[..3].iter_mut().enumerate() {
                        *v += alpha * channel(if channels < 3 { 0 } else { k })
                    }
                    sum[3] += alpha * 255;
                }
            }
            let divisor = 255 * (x1 - x0) as u64 * (y1 - y0) as u64;
            let i = ((y * a + x) * 4) as usize;
            for k in 0..4 {
                rgba[i + k] = ((sum[k] + divisor / 2) / divisor) as u8
            }
        }
    }
    Some(Pic {
        w: a as i32,
        h: b as i32,
        rgba,
    })
}

fn photo(j: &Job, cancel: &impl Fn() -> bool, budget: &JobBudget) -> Option<Pic> {
    let f = local(&j.root, &j.text)?;
    let compressed = usize::try_from(f.metadata().ok()?.len()).ok()?;
    if compressed > 8_000_000 || compressed == 0 {
        return None;
    }
    let mut reader = image::ImageReader::new(BufReader::new(f.take(compressed as u64)))
        .with_guessed_format()
        .ok()?;
    let format = reader.format()?;
    // JPEG's ImageReader constructor buffers compressed input internally.
    // Leave room for growth and for decoding before creating it.
    let input = match format {
        image::ImageFormat::Jpeg => compressed.checked_next_power_of_two()?.checked_mul(2)?,
        image::ImageFormat::Png | image::ImageFormat::WebP => compressed,
        _ => return None,
    };
    budget.check(input.checked_add(M)?)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some((6 * M) as u64);
    reader.limits(limits);
    use image::ImageDecoder;
    let decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    let bytes = usize::try_from(decoder.total_bytes()).ok()?;
    let color = decoder.color_type();
    if w > 8192 || h > 8192 || bytes > DECODE || w as u64 * h as u64 > 3_000_000 || cancel() {
        return None;
    }
    let (a, b, _) = dimensions(w as f32, h as f32, 1., j.width)?;
    // Budget the decoder scratch separately from the exact input/output
    // pixel arrays, including a conservative allowance for codec internals.
    let scratch = match format {
        image::ImageFormat::Png => 6 * M,
        image::ImageFormat::WebP => {
            compressed.checked_add((w as usize * h as usize).checked_mul(12)?)?
        }
        _ => (w as usize * h as usize)
            .checked_mul(6)?
            .checked_add(256 * 1024)?,
    };
    budget.check(bytes.checked_add(rgba_size(a, b)?)?.checked_add(scratch)?)?;
    let mut raw = budget.buffer(bytes)?;
    decoder.read_image(&mut raw).ok()?;
    if cancel() {
        return None;
    }
    thumbnail(&raw, color, (w, h), (a, b), budget, cancel)
}

// Count all group bitmaps, including siblings, with resvg's two-pixel
// anti-alias fringe. Disallow auxiliary render passes with an unknown size.
fn layers(g: &usvg::Group, transform: tiny_skia::Transform, depth: u32) -> Option<usize> {
    if depth > 48 {
        return None;
    }
    let mut bytes = 0usize;
    for node in g.children() {
        let group = match node {
            usvg::Node::Group(g) => &**g,
            usvg::Node::Text(t) => t.flattened(),
            usvg::Node::Path(_) => continue,
            usvg::Node::Image(_) => return None,
        };
        let ts = transform.pre_concat(group.transform());
        if group.should_isolate() {
            let bbox = group.layer_bounding_box().transform(ts)?;
            let w = (bbox.width().ceil() as u32).checked_add(4)?;
            let h = (bbox.height().ceil() as u32).checked_add(4)?;
            let bitmap = rgba_size(w, h)?;
            bytes = bytes.checked_add(bitmap)?;
            if let Some(clip) = group.clip_path() {
                // Arrowhead markers use simple path clips. The renderer
                // allocates one RGBA mask source and one one-byte mask.
                if clip.clip_path().is_some()
                    || !clip
                        .root()
                        .children()
                        .iter()
                        .all(|n| matches!(n, usvg::Node::Path(_)))
                {
                    return None;
                }
                bytes = bytes.checked_add(bitmap)?.checked_add(bitmap / 4)?;
            }
        }
        bytes = bytes.checked_add(layers(group, ts, depth + 1)?)?;
    }
    Some(bytes)
}
pub fn render(j: &Job, cancel: impl Fn() -> bool) -> Option<Pic> {
    let budget = JobBudget::start(MEDIA_LIMIT);
    let result = render_inner(j, cancel, &budget);
    budget.check(0)?;
    #[cfg(test)]
    {
        let used = budget.used();
        drop(budget);
        eprintln!("media_kind={} requested={used}", j.kind);
    }
    result
}
fn render_inner(j: &Job, cancel: impl Fn() -> bool, budget: &JobBudget) -> Option<Pic> {
    if cancel() {
        return None;
    }
    if j.kind == IMAGE {
        return photo(j, &cancel, budget);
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
        // Resolve CJK glyphs with the available CJK face directly. Repeated
        // fallback shaping of mixed labels can exhaust the per-job quota.
        let family = match (cfg!(windows), t.chars().any(crate::html::cjk)) {
            (true, true) => "Microsoft YaHei",
            (false, true) => "Hiragino Sans GB",
            (true, false) => "Segoe UI",
            (false, false) => "Arial",
        };
        theme.font_family = family.into();
        let config = mm::LayoutConfig::default();
        let parsed = mm::parse_mermaid_strict(t).ok()?;
        #[cfg(test)]
        if j.kind == MERMAID {
            eprintln!("diag parse={}", budget.used());
        }
        if cancel() || parsed.graph.nodes.len() > 500 || parsed.graph.edges.len() > 1000 {
            return None;
        }
        budget.check(M)?;
        let layout = mm::compute_layout(&parsed.graph, &theme, &config);
        #[cfg(test)]
        if j.kind == MERMAID {
            eprintln!("diag layout={}", budget.used());
        }
        if cancel() {
            return None;
        }
        budget.check(2 * M)?;
        let svg = mm::render_svg(&layout, &theme, &config);
        #[cfg(test)]
        if j.kind == MERMAID {
            eprintln!("diag svg={}", budget.used());
        }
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
    budget.check(svg.len().checked_mul(4)?)?;
    #[cfg(test)]
    if j.kind == MERMAID {
        eprintln!("diag font={}", budget.used());
    }
    let tree = usvg::Tree::from_str(&svg, &opt).ok()?;
    #[cfg(test)]
    if j.kind == MERMAID {
        eprintln!("diag tree={}", budget.used());
    }
    let sz = tree.size();
    let (w, h, s) = dimensions(sz.width(), sz.height(), scale, j.width)?;
    if cancel() {
        return None;
    }
    if !tree.filters().is_empty() || !tree.masks().is_empty() || !tree.patterns().is_empty() {
        return None;
    }
    let ts = tiny_skia::Transform::from_scale(s, s);
    let output = rgba_size(w, h)?;
    let groups = layers(tree.root(), ts, 0)?;
    budget.check(output.checked_add(groups)?)?;
    let mut rgba = budget.buffer(output)?;
    let mut p = tiny_skia::PixmapMut::from_bytes(&mut rgba, w, h)?;
    resvg::render(&tree, ts, &mut p);
    #[cfg(test)]
    if j.kind == MERMAID {
        eprintln!("diag raster={}", budget.used());
    }
    if cancel() {
        return None;
    }
    Some(Pic {
        w: w as i32,
        h: h as i32,
        rgba,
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
    #[ignore = "set MOREAD_MMD to the local standards corpus"]
    fn cold_diagram() {
        let Some(base) = std::env::var_os("MOREAD_MMD") else {
            return;
        };
        let file = PathBuf::from(base)
            .join("04_i18n_layout_and_realworld/17_kitchen_sink_realworld_mix.md");
        let source = std::fs::read_to_string(file).unwrap();
        let code = source
            .split_once("\x60\x60\x60mermaid")
            .unwrap()
            .1
            .split_once("\x60\x60\x60")
            .unwrap()
            .0;
        for dark in [false, true] {
            let j = Job {
                width: 880,
                size: 14,
                dark,
                ..job(MERMAID, code)
            };
            let p = render(&j, || false).expect("mixed-label flowchart");
            assert!(p.rgba.chunks_exact(4).any(|b| b[3] > 0));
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
    fn pixel_limits_and_sampling() {
        assert_eq!(rgba_size(1024, 768), Some(PIXELS));
        assert!(rgba_size(1024, 769).is_none());
        assert!(rgba_size(u32::MAX, u32::MAX).is_none());
        let budget = JobBudget::start(4096);
        let raw = [255, 0, 0, 255, 0, 255, 0, 0];
        let pic = thumbnail(
            &raw,
            image::ColorType::Rgba8,
            (2, 1),
            (1, 1),
            &budget,
            &|| false,
        )
        .unwrap();
        assert_eq!(pic.rgba, [128, 0, 0, 128]);
        let raw = 65535u16.to_ne_bytes();
        let pic = thumbnail(
            &raw,
            image::ColorType::L16,
            (1, 1),
            (1, 1),
            &budget,
            &|| false,
        )
        .unwrap();
        assert_eq!(pic.rgba, [255; 4]);
        assert!(
            thumbnail(
                &raw,
                image::ColorType::L16,
                (1, 1),
                (1, 1),
                &budget,
                &|| true
            )
            .is_none()
        );
    }
    #[test]
    fn decoders_use_bounded_output() {
        let dir = tempfile::tempdir().unwrap();
        for (name, format) in [
            ("f.png", image::ImageFormat::Png),
            ("f.jpg", image::ImageFormat::Jpeg),
            ("f.webp", image::ImageFormat::WebP),
        ] {
            image::save_buffer_with_format(
                dir.path().join(name),
                &[150; 48 * 36 * 3],
                48,
                36,
                image::ExtendedColorType::Rgb8,
                format,
            )
            .unwrap();
            let mut j = job(IMAGE, name);
            j.width = 16;
            j.root = dir.path().canonicalize().unwrap();
            let p = render(&j, || false).expect(name);
            assert_eq!((p.w, p.h, p.rgba.len()), (16, 12, 16 * 12 * 4));
            assert!(p.rgba.chunks_exact(4).all(|v| v[3] == 255));
        }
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
