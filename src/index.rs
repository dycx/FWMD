use crate::source::Source;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex};
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Block {
    pub at: u32,
    pub len: u32,
    pub aux: u32,
    pub kind: u16,
    pub lines: u16,
}
impl Block {
    fn bytes(&self) -> [u8; 16] {
        let mut a = [0; 16];
        a[..4].copy_from_slice(&self.at.to_le_bytes());
        a[4..8].copy_from_slice(&self.len.to_le_bytes());
        a[8..12].copy_from_slice(&self.aux.to_le_bytes());
        a[12..14].copy_from_slice(&self.kind.to_le_bytes());
        a[14..].copy_from_slice(&self.lines.to_le_bytes());
        a
    }
    fn from(b: &[u8]) -> Self {
        Self {
            at: u32::from_le_bytes(b[..4].try_into().unwrap()),
            len: u32::from_le_bytes(b[4..8].try_into().unwrap()),
            aux: u32::from_le_bytes(b[8..12].try_into().unwrap()),
            kind: u16::from_le_bytes(b[12..14].try_into().unwrap()),
            lines: u16::from_le_bytes(b[14..16].try_into().unwrap()),
        }
    }
}
// Spill immutable records to an anonymous session file. Keep a single bounded read window.
pub struct Records {
    pub buckets: Vec<u32>,
    buf: Vec<Block>,
    disk: Option<Arc<Mutex<File>>>,
    first: usize,
    pub n: usize,
    limit: usize,
}
impl Records {
    pub fn new(limit: usize) -> Self {
        Self {
            buckets: vec![],
            buf: Vec::new(),
            disk: None,
            first: 0,
            n: 0,
            limit,
        }
    }
    pub fn reference(&mut self, mut b: Block) -> io::Result<()> {
        if self.buckets.is_empty() {
            self.buckets = vec![0; 8192]
        }
        let key = b.aux;
        let slot = &mut self.buckets[(key & 8191) as usize];
        b.aux = *slot;
        *slot = self.n as u32 + 1;
        b.lines = (key >> 16) as u16;
        self.push(b)
    }
    pub fn push(&mut self, b: Block) -> io::Result<()> {
        if self.buf.len() >= self.limit {
            self.flush()?
        }
        self.buf.push(b);
        self.n += 1;
        Ok(())
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        if self.disk.is_none() {
            self.disk = Some(Arc::new(Mutex::new(tempfile::tempfile()?)))
        }
        // Snapshot readers and the append-only writer share a file position
        // on Windows too. Seek and transfer under the same short lock.
        let mut disk = self.disk.as_ref().unwrap().lock().unwrap();
        disk.seek(SeekFrom::End(0))?;
        let mut file = io::BufWriter::new(&mut *disk);
        for b in &self.buf {
            file.write_all(&b.bytes())?
        }
        file.flush()?;
        self.buf = Vec::new();
        self.first = self.n;
        self.limit = 4096;
        Ok(())
    }
    fn snapshot(&mut self) -> io::Result<Self> {
        self.flush()?;
        Ok(Self {
            buckets: self.buckets.clone(),
            buf: Vec::new(),
            disk: self.disk.clone(),
            first: self.n,
            n: self.n,
            limit: 1024,
        })
    }
    pub fn seal(&mut self) -> io::Result<()> {
        if self.disk.is_some() {
            self.flush()?
        }
        Ok(())
    }
    pub fn get(&mut self, i: usize) -> Block {
        if i >= self.n {
            return Block::default();
        }
        if i < self.first || i >= self.first + self.buf.len() {
            let Some(file) = self.disk.as_mut() else {
                return Block::default();
            };
            let mut file = file.lock().unwrap();
            self.first = i / 1024 * 1024;
            let mut bytes = [0; 16384];
            let n = (self.n - self.first).min(1024) * 16;
            self.buf.clear();
            // A short last page read first must not cause geometric growth
            // beyond the snapshot's single 1024-record window on a reverse jump.
            self.buf.reserve_exact(1024);
            if file.seek(SeekFrom::Start(self.first as u64 * 16)).is_err()
                || file.read_exact(&mut bytes[..n]).is_err()
            {
                return Block::default();
            }
            self.buf
                .extend(bytes[..n].chunks_exact(16).map(Block::from));
        }
        self.buf[i - self.first]
    }
}
#[derive(Default)]
pub struct Tree(pub Vec<i64>);
impl Tree {
    pub fn update(&mut self, mut i: usize, d: i64) {
        i += 1;
        while i <= self.0.len() {
            self.0[i - 1] += d;
            i += i & i.wrapping_neg()
        }
    }
    pub fn sum(&self, mut n: usize) -> i64 {
        let mut y = 0;
        while n > 0 {
            y += self.0[n - 1];
            n &= n - 1
        }
        y
    }
    pub fn find(&self, mut y: i64) -> usize {
        let mut bit = self.0.len().next_power_of_two();
        let mut n = 0;
        while bit > 0 {
            if n + bit <= self.0.len() && self.0[n + bit - 1] <= y {
                y -= self.0[n + bit - 1];
                n += bit
            }
            bit >>= 1
        }
        n.min(self.0.len().saturating_sub(1))
    }
}
pub struct Doc {
    pub src: Source,
    _index: crate::budget::Lease,
    pub rows: Records,
    pub groups: Vec<usize>,
    pub tree: Tree,
    pub total: usize,
    pub refs: Records,
    pub notes: crate::notes::Notes,
    pub toc: Records,
    pub heights: Vec<i32>,
    pub indexed: u64,
    pub waiting_for_refs: bool,
}
impl Doc {
    // A blocked viewport depends on the definition table, not on how
    // many rows have accumulated after it. EOF also settles missing labels.
    pub fn still_waiting(&self, update: &Self) -> bool {
        self.partial()
            && self.waiting_for_refs
            && update.partial()
            && self.src.stamp == update.src.stamp
            && self.refs.n == update.refs.n
    }
    pub fn partial(&self) -> bool {
        self.indexed < self.src.stamp.len
    }

    // Snapshot only irrevocably emitted records. Keep one trailing record
    // for inline lookahead and fenced-code continuation. Never finalize the
    // scanner at a page boundary. A snapshot owns only three 16 KiB windows,
    // hash heads, the group directory and the height tree.
    fn prefix(
        src: &Source,
        a: &mut crate::structure::Structure,
        indexed: u64,
        permit: crate::budget::Lease,
    ) -> io::Result<Self> {
        let total = a.rows.n - 1;
        let mut tree = Tree(vec![0; a.estimates.len()]);
        for (i, &n) in a.estimates.iter().enumerate() {
            tree.update(i, n * 100)
        }
        let mut toc = a.toc.snapshot()?;
        if toc.n > 0 && toc.get(toc.n - 1).aux as usize >= total {
            toc.n -= 1
        }
        Ok(Self {
            src: src.clone(),
            _index: permit,
            rows: a.rows.snapshot()?,
            groups: a.groups.clone(),
            tree,
            total,
            refs: a.refs.snapshot()?,
            notes: a.notes.clone().numbered(),
            toc,
            heights: Vec::new(),
            indexed,
            waiting_for_refs: false,
        })
    }
    pub fn new(src: Source, cancel: impl Fn() -> bool) -> io::Result<Self> {
        Self::stream(src, cancel, false, |_| {})
    }
    pub fn stream(
        src: Source,
        cancel: impl Fn() -> bool,
        previews: bool,
        mut publish: impl FnMut(Doc),
    ) -> io::Result<Self> {
        let tier = src.stamp.tier();
        let len = src.stamp.len;
        use crate::budget::{INDEX, PAGED_INDEX, WORK};
        // Three bounded record arrays, hash heads, groups, tree, estimates,
        // heights and headroom for headers. At most two live paged generations.
        let permit = match tier {
            1 => INDEX.take((len as usize * 112 + 65536).min(3400 * 1024))?,
            2 => PAGED_INDEX.take(480 * 1024)?,
            _ => PAGED_INDEX.take(1024)?,
        };
        if tier == 3 {
            return Ok(Self {
                src,
                _index: permit,
                indexed: len,
                waiting_for_refs: false,
                total: len.div_ceil(4096) as usize,
                rows: Records::new(1),
                groups: vec![],
                tree: Tree::default(),
                refs: Records::new(1),
                notes: Default::default(),
                toc: Records::new(1),
                heights: vec![],
            });
        }
        let _scan = WORK.take(3 << 20)?;
        let mut footer = None;
        let a =
            crate::structure::Structure::build(&src, &cancel, previews && tier == 2, |a, at| {
                if cancel() {
                    return Err(io::Error::other("已取消"));
                }
                // Two snapshots at most, including a pending winit event. Skip
                // intermediate publications under backpressure, never the final one.
                if a.rows.n >= 2
                    && let Ok(lease) = PAGED_INDEX.take(240 * 1024)
                {
                    src.checked()?;
                    let mut doc = Self::prefix(&src, a, at, lease)?;
                    if let Some(f) = footer.as_ref() {
                        crate::ahead::Footer::apply(f, &mut doc)?;
                    }
                    publish(doc);
                    // Do not delay unrelated first frames. Only probe once,
                    // after making the ordinary prefix available to the UI.
                    if footer.is_none() && a.refs.n == 0 {
                        let hints = crate::ahead::Footer::probe(&src, &cancel)?;
                        if !hints.is_empty()
                            && let Ok(permit) = PAGED_INDEX.take(240 * 1024)
                        {
                            let mut enriched = Self::prefix(&src, a, at, permit)?;
                            hints.apply(&mut enriched)?;
                            publish(enriched);
                        }
                        footer = Some(hints);
                    }
                }
                Ok(())
            })?;
        if tier == 2 {
            src.checked()?;
        }
        let total = a.rows.n;
        let mut tree = Tree(vec![0; a.groups.len()]);
        for (i, n) in a.estimates.into_iter().enumerate() {
            tree.update(i, n * 100)
        }
        let doc = Self {
            src,
            _index: permit,
            indexed: len,
            waiting_for_refs: false,
            rows: a.rows,
            groups: a.groups,
            tree,
            refs: a.refs,
            notes: a.notes.numbered(),
            toc: a.toc,
            total,
            heights: if tier == 1 && total <= 131072 {
                vec![0; total]
            } else {
                vec![]
            },
        };
        debug_assert!(doc.index_bytes() <= if tier == 1 { 3400 * 1024 } else { 480 * 1024 });
        Ok(doc)
    }
    pub fn measured(&mut self, i: usize, h: i32, size: i32) {
        if i >= self.heights.len() {
            return;
        }
        let prev = if self.heights[i] == 0 {
            self.rows.get(i).lines as i32 * 100
        } else {
            self.heights[i]
        };
        self.heights[i] = (h * 100 / (size * 5 / 3)).max(1);
        self.tree.update(
            self.groups.partition_point(|&v| v <= i).saturating_sub(1),
            (self.heights[i] - prev) as i64,
        );
    }
    pub fn seek(&self, pct: f64) -> usize {
        let n = self.groups.len();
        if n == 0 {
            return (pct * self.total.saturating_sub(1) as f64) as usize;
        }
        let y = (self.tree.sum(n) as f64 * pct) as i64;
        let k = self.tree.find(y);
        let f = self.groups[k];
        let end = self.groups.get(k + 1).copied().unwrap_or(self.total);
        (f + (end - f) * (y - self.tree.sum(k)) as usize
            / (self.tree.sum(k + 1) - self.tree.sum(k)).max(1) as usize)
            .min(self.total.saturating_sub(1))
    }
    pub fn chapter(&mut self, i: usize) -> usize {
        let (mut l, mut r) = (0, self.toc.n);
        while l < r {
            let m = (l + r) / 2;
            if self.toc.get(m).aux as usize <= i {
                l = m + 1
            } else {
                r = m
            }
        }
        l.saturating_sub(1)
    }
    pub fn title(&mut self, i: usize) -> (usize, String) {
        let b = self.toc.get(i);
        let raw = self
            .src
            .read(b.at as u64, b.len.min(512) as usize)
            .unwrap_or_default();
        (
            b.kind as usize,
            crate::html::title(&String::from_utf8_lossy(&raw)),
        )
    }
    pub fn fragment(&mut self, name: &str) -> Option<usize> {
        if let Some(off) = crate::structure::anchor_offset(&self.src, &mut self.refs, name) {
            // Hidden aliases sit in the gap *before* their target, which may
            // also be the very first row. Do not jump to the preceding row.
            let i = self.locate(off as u64);
            let target = i + usize::from(self.rows.get(i).at < off);
            return (target < self.total).then_some(target);
        }
        let slug = name.to_lowercase();
        (0..self.toc.n)
            .find(|&k| self.title(k).1.to_lowercase().replace(' ', "-") == slug)
            .map(|k| self.toc.get(k).aux as usize)
    }
    pub fn code(&mut self, i: usize) -> Option<String> {
        let b = self.rows.get(i);
        let mut start = b.at as u64;
        let mut len = b.len as usize;
        let mut n = i + 1;
        while n < self.total {
            let a = self.rows.get(n);
            if a.aux != b.at || !matches!(a.kind, 14 | 16) {
                break;
            }
            len += a.len as usize;
            n += 1
        }
        let first = self.src.read(start, b.len as usize).ok()?;
        let skip = memchr::memchr(b'\n', &first)? + 1;
        start += skip as u64;
        if len > 16_000_000 {
            return None;
        }
        String::from_utf8(self.src.read(start, len - skip).ok()?).ok()
    }
    pub fn block(&mut self, i: usize) -> (u64, Block) {
        if self.src.stamp.tier() == 3 {
            let at = i as u64 * 4096;
            return (
                at,
                Block {
                    len: self.src.stamp.len.saturating_sub(at).min(4096) as u32,
                    ..Default::default()
                },
            );
        }
        let b = self.rows.get(i);
        (b.at as u64, b)
    }
    pub fn locate(&mut self, off: u64) -> usize {
        if self.src.stamp.tier() == 3 {
            return (off / 4096) as usize;
        }
        let (mut l, mut h) = (0, self.total);
        while l < h {
            let m = (l + h) / 2;
            if self.rows.get(m).at as u64 <= off {
                l = m + 1
            } else {
                h = m
            }
        }
        l.saturating_sub(1)
    }
}
#[test]
fn prefix() {
    let mut t = Tree(vec![0; 4]);
    for i in 0..4 {
        t.update(i, 10)
    }
    assert_eq!(t.sum(4), 40);
    assert_eq!(t.find(20), 2);
    t.update(1, 15);
    assert_eq!(t.find(34), 1);
    assert_eq!(t.find(35), 2);
}

impl Doc {
    pub fn index_bytes(&self) -> usize {
        self.notes.allocated()
            + self.refs.buckets.capacity() * 4
            + self.groups.capacity() * 8
            + self.tree.0.capacity() * 8
            + self.heights.capacity() * 4
            + (self.toc.buf.capacity() + self.rows.buf.capacity() + self.refs.buf.capacity()) * 16
            + std::mem::size_of::<Self>()
    }
}

#[test]
fn cancel_or_replace_after_prefix() {
    let _session = crate::budget::reader_session();
    for replace in [false, true] {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(b"# First\n\nparagraph\n\n").unwrap();
        f.as_file().set_len(40_000_000).unwrap();
        let seen = std::cell::Cell::new(0);
        let result = Doc::stream(
            Source::open(f.path()).unwrap(),
            || !replace && seen.get() > 0,
            true,
            |_| {
                seen.set(seen.get() + 1);
                if replace {
                    f.as_file().set_len(0).unwrap()
                }
            },
        );
        assert_eq!(seen.get(), 1);
        assert!(result.is_err());
        assert_eq!(crate::budget::PAGED_INDEX.live(), 0);
    }
}

#[test]
fn html_anchor_spill_and_partial_snapshots() {
    let _session = crate::budget::reader_session();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    {
        let mut out = io::BufWriter::new(&mut file);
        for id in 0..10000 {
            writeln!(
                out,
                "<a id='alias-{id}'></a>\r\n## <code>Title</code> {id}\r"
            )
            .unwrap();
        }
        // Repeated IDs resolve to the first definition, even after spill.
        writeln!(out, "<a id='alias-0'></a>\n# Last").unwrap();
        out.flush().unwrap();
    }
    file.as_file().set_len(16_500_000).unwrap();
    let mut snapshots = 0;
    let mut d = Doc::stream(
        Source::open(file.path()).unwrap(),
        || false,
        true,
        |mut prefix| {
            snapshots += 1;
            assert_eq!(prefix.fragment("alias-0"), Some(0));
            let end = prefix.toc.n - 1;
            if end < 10000 {
                assert_eq!(prefix.fragment(&format!("alias-{end}")), Some(end));
            }
            assert!(prefix.index_bytes() <= 240 * 1024);
        },
    )
    .unwrap();
    assert!(snapshots >= 2);
    assert_eq!(d.refs.n, 10001);
    assert!(d.refs.disk.is_some());
    for i in (0..10000).rev().step_by(97).chain([0]) {
        assert_eq!(d.fragment(&format!("alias-{i}")), Some(i));
        assert_eq!(d.title(i).1, format!("Title {i}"));
    }
    println!(
        "aliases={} snapshots={snapshots} paged_index_bytes={}",
        d.refs.n,
        d.index_bytes()
    );
    assert!(d.index_bytes() <= 480 * 1024);
}

#[test]
fn incremental_and_whole_indexes_agree_on_different_page_boundaries() {
    use crate::source::SCAN_PAGE;
    let _session = crate::budget::reader_session();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    let piece = format!(
        "## 标题\r\n\r\n[link][end] [^f]\r\n\r\nA|B\n:--|--:\n甲|乙\n\n~~~rust\n/*\n{}*/\n~~~\n\n42. once\n{}\n**bold\n{}end**\n\n",
        "let n=1;\n".repeat(80),
        "1. again\n".repeat(38),
        "continuation 中文\r\n".repeat(200)
    );
    for _ in 0..100 {
        file.write_all(piece.as_bytes()).unwrap()
    }
    file.seek(SeekFrom::Start(16_500_000)).unwrap();
    file.write_all(b"\r\n\r\n[end]:\n  <doc.md>\n\n[^f]: note\n")
        .unwrap();
    file.flush().unwrap();
    let src = Source::open(file.path()).unwrap();
    let mut partials = 0;
    let mut streamed = Doc::stream(
        src.clone(),
        || false,
        true,
        |mut d| {
            partials += 1;
            for i in (0..d.total).rev().step_by(101) {
                let _ = d.rows.get(i);
            }
            assert!(d.index_bytes() <= 240 * 1024);
        },
    )
    .unwrap();
    assert!(partials >= 2);
    SCAN_PAGE.with(|p| p.set(32761));
    let result = Doc::new(src, || false);
    SCAN_PAGE.with(|p| p.set(256000));
    let mut whole = result.unwrap();
    assert_eq!(streamed.total, whole.total);
    assert_eq!(streamed.groups, whole.groups);
    assert_eq!(streamed.tree.0, whole.tree.0);
    assert_eq!(streamed.toc.n, 100);
    assert_eq!(streamed.refs.n, 2);
    for doc in [&streamed, &whole] {
        let note = doc.notes.get("f").unwrap();
        assert_eq!(note.number, 1);
        assert_eq!(
            note.destination(true),
            Some(piece.find("[^f]").unwrap() as u32)
        );
    }
    for (a, b) in [
        (&mut streamed.rows, &mut whole.rows),
        (&mut streamed.toc, &mut whole.toc),
        (&mut streamed.refs, &mut whole.refs),
    ] {
        assert_eq!(a.n, b.n);
        for i in (0..a.n).rev() {
            assert_eq!(a.get(i).bytes(), b.get(i).bytes(), "record {i}")
        }
    }
}
