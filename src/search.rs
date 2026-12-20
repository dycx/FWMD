use crate::{
    Msg,
    source::{PAGE, Source},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
    mpsc,
};
use std::time::Duration;
use winit::event_loop::EventLoopProxy;
const WINDOW: usize = 32768;
#[derive(Default)]
pub struct Hits {
    pub first: usize,
    pub count: usize,
    pub offsets: Vec<u64>,
    _window: Option<crate::budget::Lease>,
}
impl Hits {
    pub fn at(&self, i: usize) -> Option<u64> {
        self.offsets.get(i.checked_sub(self.first)?).copied()
    }
}
// Count every match. Keep only a 256 KiB window and re-scan in the background on window misses.
pub fn find(src: &Source, q: &str, want: usize, cancel: impl Fn() -> bool) -> Option<Hits> {
    if q.is_empty() || q.len() > 2048 {
        return None;
    }
    let _scratch = crate::budget::WORK.take(128 << 10).ok()?;
    let finder = memchr::memmem::Finder::new(q);
    let mut result = Hits {
        first: want / WINDOW * WINDOW,
        _window: Some(crate::budget::SEARCH.take(WINDOW * 8 + 128).ok()?),
        ..Default::default()
    };
    let mut pos = 0;
    let mut next = 0u64;
    while pos < src.stamp.len {
        if cancel() {
            return None;
        }
        let n = (src.stamp.len - pos).min(PAGE as u64 + q.len() as u64 - 1) as usize;
        let chunk;
        let bytes = if let Some(data) = &src.data {
            &data[pos as usize..pos as usize + n]
        } else {
            chunk = src.read(pos, n).ok()?;
            &chunk
        };
        let skip = next.saturating_sub(pos) as usize;
        for k in finder.find_iter(&bytes[skip..]) {
            let hit = pos + (k + skip) as u64;
            if hit >= pos + PAGE as u64 {
                break;
            }
            if result.count >= result.first && result.offsets.len() < WINDOW {
                result.offsets.push(hit)
            }
            result.count += 1;
            next = hit + q.len() as u64;
        }
        pos += PAGE as u64;
    }
    Some(result)
}
type Query = (u64, Source, String, usize);
pub struct Search {
    pub version: Arc<AtomicU64>,
    q: Arc<Mutex<Option<Query>>>,
    kick: mpsc::SyncSender<()>,
}
impl Search {
    pub fn new(proxy: EventLoopProxy<Msg>) -> Self {
        let version = Arc::new(AtomicU64::new(0));
        let q = Arc::new(Mutex::new(None::<Query>));
        let (kick, rx) = mpsc::sync_channel(1);
        let (v, t) = (version.clone(), q.clone());
        std::thread::spawn(move || {
            while rx.recv().is_ok() {
                while rx.recv_timeout(Duration::from_millis(65)).is_ok() {}
                let job = t.lock().unwrap().take();
                if let Some((id, src, s, i)) = job {
                    let stop = || v.load(Ordering::Acquire) != id;
                    if let Some(result) = find(&src, &s, i, stop)
                        && !stop()
                    {
                        let _ = proxy.send_event(Msg::Found(id, result));
                    }
                }
            }
        });
        Self { version, q, kick }
    }
    pub fn send(&self, arg: Option<(Source, String, usize)>) {
        let n = self.version.fetch_add(1, Ordering::AcqRel) + 1;
        let mut slot = self.q.lock().unwrap();
        *slot = arg.map(|(s, q, i)| (n, s, q, i));
        if slot.is_some() {
            let _ = self.kick.try_send(());
        }
    }
}
#[test]
fn million_hits_end_window_and_cancellation() {
    let _session = crate::budget::reader_session();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), vec![b'x'; 1_000_000]).unwrap();
    let src = Source::open(file.path()).unwrap();
    let r = find(&src, "x", 999999, || false).unwrap();
    assert_eq!(r.count, 1_000_000);
    assert_eq!(r.at(999999), Some(999999));
    assert!(r.offsets.capacity() <= WINDOW);
    assert_eq!(find(&src, "missing", 0, || false).unwrap().count, 0);
    let scans = std::cell::Cell::new(0);
    assert!(
        find(&src, "x", 0, || {
            scans.set(scans.get() + 1);
            scans.get() > 1
        })
        .is_none()
    );
}
#[test]
fn pages() {
    let _session = crate::budget::reader_session();
    use std::io::Write;
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(&vec![b'a'; PAGE - 1]).unwrap();
    f.write_all("文跨页".as_bytes()).unwrap();
    let s = Source::open(f.path()).unwrap();
    let r = find(&s, "文跨", 0, || false).unwrap();
    assert_eq!(r.at(0), Some(PAGE as u64 - 1));
    let r = find(&s, "a", 50000, || false).unwrap();
    assert_eq!(r.count, PAGE - 1);
    assert_eq!(r.at(50000), Some(50000));
    assert!(find(&s, "a", 1, || true).is_none());
}
