//! Admission for all generations, including objects waiting in the event loop.
//! Pool totals are disjoint except for PAGES, a subset of CACHE.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
pub const M: usize = 1 << 20;
pub const LIMIT: usize = 88 * M;
pub struct Pool {
    limit: usize,
    used: AtomicUsize,
    peak: AtomicUsize,
}
macro_rules! pools {
    ($($id:ident=$limit:expr),*)=>{
        $(pub static $id:Pool=Pool::new($limit);)*
        const _:()=assert!(0 $(+$limit)* <= LIMIT);
        pub fn report(){
            print!("admission_peak={} denied={} rust_live={} rust_peak={}", ALL.peak.load(Relaxed), DENIED.load(Relaxed), LIVE.load(Relaxed), HIGH.load(Relaxed));
            $(print!(" {}={}",stringify!($id),$id.peak.load(Relaxed));)*
            println!(" PAGES={} frame={} media_max_requested={} media_overruns={} media_rejected={}",PAGES.peak.load(Relaxed),FRAME.load(Relaxed),MEDIA_HIGH.load(Relaxed),MEDIA_OVER.load(Relaxed),MEDIA_REJECT.load(Relaxed));
        }
    }
}
pools!(
    SOURCE = 32 * M,
    INDEX = 12 * M,
    PAGED_INDEX = 999_999,
    CACHE = 16 * M,
    SEARCH = M,
    QUEUES = M,
    DRAW = M,
    WORK = 24 * M
);
pub static PAGES: Pool = Pool::new(4 * M);
static ALL: Pool = Pool::new(LIMIT);
static FRAME: AtomicUsize = AtomicUsize::new(0);
// Windows uses one native DIB outside Rust. The macOS test backend allocates
// its presentation surface on the Rust heap and transfers ownership to CG.
pub fn frame(width: u32, height: u32) -> bool {
    let Some(n) = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return false;
    };
    if n > isize::MAX as usize || n / 4 > i32::MAX as usize {
        return false;
    }
    FRAME.store(n, Relaxed);
    true
}
static DENIED: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug)]
pub struct Full;
impl From<Full> for std::io::Error {
    fn from(_: Full) -> Self {
        Self::other("内存配额已满，请稍后重试")
    }
}
pub struct Lease(&'static Pool, usize);
impl Pool {
    const fn new(limit: usize) -> Self {
        Self {
            limit,
            used: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        }
    }
    fn charge(&self, n: usize) -> Result<(), Full> {
        let before = self
            .used
            .try_update(Relaxed, Relaxed, |x| {
                x.checked_add(n).filter(|&y| y <= self.limit)
            })
            .map_err(|_| {
                DENIED.fetch_add(1, Relaxed);
                Full
            })?;
        self.peak.fetch_max(before + n, Relaxed);
        Ok(())
    }
    pub fn take(&'static self, n: usize) -> Result<Lease, Full> {
        // Account for heap pressure outside the cache (including library
        // state) before admitting new work, without inducing allocator aborts.
        let allowance = if cfg!(target_os = "macos") {
            FRAME.load(Relaxed)
        } else {
            0
        };
        if LIVE.load(Relaxed).saturating_add(n) > LIMIT + allowance {
            DENIED.fetch_add(1, Relaxed);
            return Err(Full);
        }
        self.charge(n)?;
        if !std::ptr::eq(self, &PAGES) && ALL.charge(n).is_err() {
            self.used.fetch_sub(n, Relaxed);
            return Err(Full);
        }
        Ok(Lease(self, n))
    }
    pub fn live(&self) -> usize {
        self.used.load(Relaxed)
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if !std::ptr::eq(self.0, &PAGES) {
            ALL.used.fetch_sub(self.1, Relaxed);
        }
        self.0.used.fetch_sub(self.1, Relaxed);
    }
}

// Media is serial. Count *every* successful allocation and the entire new
// size on realloc, never subtracting frees until the job is over. This is a
// conservative upper bound on Rust heap acquired synchronously by that job.
// The TLS slot is const-initialized with no destructor or heap allocation.
pub const MEDIA_LIMIT: usize = 16 * M;
const OFF: usize = usize::MAX;
thread_local! {static REQUESTED:std::cell::Cell<usize>=const{std::cell::Cell::new(OFF)};}
static MEDIA_HIGH: AtomicUsize = AtomicUsize::new(0);
static MEDIA_OVER: AtomicUsize = AtomicUsize::new(0);
static MEDIA_REJECT: AtomicUsize = AtomicUsize::new(0);
fn requested(n: usize) {
    let _ = REQUESTED.try_with(|counter| {
        let used = counter.get();
        if used != OFF {
            counter.set(used.saturating_add(n).min(OFF - 1))
        }
    });
}
pub struct JobBudget {
    limit: usize,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl JobBudget {
    pub fn start(limit: usize) -> Self {
        REQUESTED.with(|c| {
            assert_eq!(c.get(), OFF);
            c.set(0)
        });
        Self {
            limit,
            _thread: std::marker::PhantomData,
        }
    }
    pub fn used(&self) -> usize {
        REQUESTED.with(|c| c.get())
    }
    pub fn check(&self, bytes: usize) -> Option<()> {
        if self
            .used()
            .checked_add(bytes)
            .is_some_and(|n| n <= self.limit)
        {
            Some(())
        } else {
            MEDIA_REJECT.fetch_add(1, Relaxed);
            None
        }
    }
    pub fn buffer(&self, n: usize) -> Option<Vec<u8>> {
        self.check(n)?;
        let mut buf = Vec::new();
        buf.try_reserve_exact(n).ok()?;
        buf.resize(n, 0);
        Some(buf)
    }
}
impl Drop for JobBudget {
    fn drop(&mut self) {
        let used = REQUESTED.with(|c| c.replace(OFF));
        MEDIA_HIGH.fetch_max(used, Relaxed);
        if used > self.limit {
            MEDIA_OVER.fetch_add(1, Relaxed);
        }
    }
}

// Independent telemetry. System includes transitive Rust allocations (also the
// CG provider on macOS), but excludes Windows DIBs and native framework heaps.
// Never make an infallible allocation abort as a means of enforcing a quota.
static LIVE: AtomicUsize = AtomicUsize::new(0);
static HIGH: AtomicUsize = AtomicUsize::new(0);
struct Meter;
#[global_allocator]
static ALLOC: Meter = Meter;
fn add(n: usize) {
    let now = LIVE.fetch_add(n, Relaxed) + n;
    if now > HIGH.load(Relaxed) {
        HIGH.fetch_max(now, Relaxed);
    }
}
// SAFETY: forward each request with unchanged size, pointer and alignment to
// System. No allocation, logging, panic or lock on this path.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            requested(l.size());
            add(l.size())
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            requested(l.size());
            add(l.size())
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
        LIVE.fetch_sub(l.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let p = unsafe { System.realloc(p, l, n) };
        if !p.is_null() {
            requested(n);
            if n > l.size() {
                add(n - l.size())
            } else {
                LIVE.fetch_sub(l.size() - n, Relaxed);
            }
        }
        p
    }
}

// The test runner creates multiple independent readers in one process.
// Give each such test the same single-reader budget as a standalone launch.
// Threads inside the reader (and the contention test) still share the pools.
#[cfg(test)]
pub fn reader_session() -> std::sync::MutexGuard<'static, ()> {
    static READER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    READER.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn concurrent_admission() {
    static TEST: Pool = Pool::new(64);
    assert!(TEST.take(usize::MAX).is_err());
    let held = TEST.take(48).unwrap();
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for _ in 0..1000 {
                    let _guard = TEST.take(8);
                    assert!(TEST.live() <= 64);
                }
            });
        }
    });
    assert_eq!(TEST.live(), 48);
    drop(held);
    assert_eq!(TEST.live(), 0)
}

#[test]
fn job_rejects_before_allocating() {
    let job = JobBudget::start(1024);
    let buf = job.buffer(1024).unwrap();
    assert_eq!(buf.len(), 1024);
    assert!(job.buffer(1).is_none());
    assert_eq!(job.used(), 1024);
    drop(buf);
    assert!(job.buffer(1).is_none());
    drop(job);
    let fresh = JobBudget::start(1024);
    assert!(fresh.buffer(usize::MAX).is_none());
    assert_eq!(fresh.used(), 0);
}
