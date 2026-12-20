use std::{
    fs::File,
    path::{Path, PathBuf},
};
use winit::{
    event::WindowEvent,
    window::{Theme, Window},
};
#[cfg(windows)]
pub fn icon(dpi: f64, logical: u32) -> Option<winit::window::Icon> {
    use winit::{dpi::PhysicalSize, platform::windows::IconExtWindows, window::Icon};
    let n = (dpi * logical as f64).round() as u32;
    Icon::from_resource(1, Some(PhysicalSize::new(n, n))).ok()
}
#[cfg(windows)]
pub fn update_icons(w: &Window, dpi: f64) {
    use winit::platform::windows::WindowExtWindows;
    if let Some(small) = icon(dpi, 16) {
        w.set_window_icon(Some(small));
    }
    if let Some(large) = icon(dpi, 32) {
        w.set_taskbar_icon(Some(large));
    }
}
pub fn dark(w: &Window) -> bool {
    w.theme() == Some(Theme::Dark)
}
pub fn dpi(w: &Window) -> f64 {
    if std::env::var_os("TEST_150").is_some(){1.5}else{w.scale_factor()}
}
pub fn change(e: &WindowEvent) -> bool {
    matches!(
        e,
        WindowEvent::ThemeChanged(_) | WindowEvent::ScaleFactorChanged { .. }
    )
}
pub fn paths() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "mdown", "markdown", "txt"])
        .add_filter("All", &["*"])
        .pick_files()
        .unwrap_or_default()
}
pub fn path(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned())
}
pub fn copy(s: &str) {
    if let Ok(mut c) = arboard::Clipboard::new() {
        let _ = c.set_text(s);
    }
}
#[cfg(windows)]
pub fn file_id(f: &File) -> u64 {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(h: *mut std::ffi::c_void, info: *mut u32) -> i32;
    }
    let mut data = [0u32; 13];
    // BY_HANDLE_FILE_INFORMATION is 13 DWORDs and ends with file index high/low.
    unsafe {
        GetFileInformationByHandle(f.as_raw_handle(), data.as_mut_ptr());
    }
    (data[11] as u64) << 32 | data[12] as u64
}
// Only immutable, OS-managed local fonts. A document path never reaches this function.
pub fn font_path(family: usize) -> PathBuf {
    #[cfg(target_os = "macos")]
    let (root, files) = (
        "/System/Library/Fonts",
        [
            "Supplemental/Arial.ttf",
            "Supplemental/Arial Bold.ttf",
            "Menlo.ttc",
            "Hiragino Sans GB.ttc",
            "STHeiti Light.ttc",
            "SFNS.ttf",
        ],
    );
    #[cfg(windows)]
    let (root, files) = (
        std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts",
        [
            "segoeui.ttf",
            "segoeuib.ttf",
            "consola.ttf",
            "msyh.ttc",
            "simsun.ttc",
            "seguisym.ttf",
        ],
    );
    Path::new(&root).join(files[family])
}
pub fn font(family: usize) -> Option<memmap2::Mmap> {
    let f = File::open(font_path(family)).ok()?;
    unsafe { memmap2::Mmap::map(&f).ok() }
}
#[cfg(target_os = "macos")]
pub fn opened_path(f: &File) -> Option<PathBuf> {
    use std::{
        ffi::{CStr, OsStr},
        os::{fd::AsRawFd, unix::ffi::OsStrExt},
    };
    let mut p = [0i8; libc::PATH_MAX as usize];
    if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_GETPATH, p.as_mut_ptr()) } != 0 {
        return None;
    }
    Some(PathBuf::from(OsStr::from_bytes(
        unsafe { CStr::from_ptr(p.as_ptr()) }.to_bytes(),
    )))
}
#[cfg(windows)]
pub fn opened_path(f: &File) -> Option<PathBuf> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(
            h: *mut std::ffi::c_void,
            p: *mut u16,
            len: u32,
            flags: u32,
        ) -> u32;
    }
    let mut buf = vec![0u16; 32768];
    let n = unsafe {
        GetFinalPathNameByHandleW(f.as_raw_handle(), buf.as_mut_ptr(), buf.len() as u32, 0)
    } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    Some(std::ffi::OsString::from_wide(&buf[..n]).into())
}

pub struct Watch {
    inner: notify::RecommendedWatcher,
    tx: std::sync::mpsc::SyncSender<()>,
    fallback: std::sync::Arc<
        std::sync::Mutex<std::collections::HashMap<PathBuf, Option<crate::source::Stamp>>>,
    >,
    parents: std::collections::HashSet<PathBuf>,
}
impl Watch {
    pub fn new(proxy: winit::event_loop::EventLoopProxy<crate::Msg>) -> notify::Result<Self> {
        // A busy directory must never enqueue its path list on the UI loop.
        let pending = std::sync::Arc::new(std::sync::Mutex::new(Vec::<PathBuf>::new()));
        Self::with_callback(move |paths| {
            let mut batch = pending.lock().unwrap();
            let wake = batch.is_empty();
            for p in paths {
                if !batch.contains(&p) && batch.len() < 256 {
                    batch.push(p);
                }
            }
            drop(batch);
            if wake {
                let _ = proxy.send_event(crate::Msg::Changed(pending.clone()));
            }
        })
    }
    fn with_callback(callback: impl Fn(Vec<PathBuf>) + Send + 'static) -> notify::Result<Self> {
        use std::sync::mpsc;
        let (tx, rx) = mpsc::sync_channel(1);
        let fallback = std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::<
            PathBuf,
            Option<crate::source::Stamp>,
        >::new()));
        let files = fallback.clone();
        let wake = tx.clone();
        let inner = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            if let Ok(event) = result
                && !event.kind.is_access()
            {
                let _ = tx.try_send(());
            }
        })?;
        std::thread::spawn(move || {
            loop {
                let mut paths = std::collections::HashSet::new();
                let first = if files.lock().unwrap().is_empty() {
                    rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                } else {
                    rx.recv_timeout(std::time::Duration::from_millis(600))
                };
                match first {
                    Ok(()) => {
                        // Coalesce changes, then stat only the documents we own.
                        std::thread::sleep(std::time::Duration::from_millis(120));
                        let _ = rx.try_recv();
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => {}
                }
                for (p, old) in files.lock().unwrap().iter_mut() {
                    let curr = File::open(p)
                        .and_then(|f| crate::source::Stamp::of(&f))
                        .ok();
                    if *old != curr {
                        *old = curr;
                        paths.insert(p.clone());
                    }
                }
                paths.retain(|p| !p.as_os_str().is_empty());
                if !paths.is_empty() {
                    callback(paths.into_iter().collect());
                }
            }
        });
        Ok(Self {
            inner,
            fallback,
            tx: wake,
            parents: Default::default(),
        })
    }
    pub fn set(&mut self, paths: impl Iterator<Item = PathBuf>) {
        use notify::Watcher;
        let all: Vec<_> = paths.collect();
        let mut next: std::collections::HashSet<_> = all
            .iter()
            .filter_map(|p| p.parent().map(Path::to_owned))
            .collect();
        for path in self.parents.difference(&next) {
            let _ = self.inner.unwatch(path);
        }
        let mut failed = vec![];
        for path in next.difference(&self.parents) {
            if self
                .inner
                .watch(path, notify::RecursiveMode::NonRecursive)
                .is_err()
            {
                failed.push(path.clone())
            }
        }
        for p in failed {
            next.remove(&p);
        }
        let files: std::collections::HashSet<_> = all.into_iter().collect();
        let mut watched = self.fallback.lock().unwrap();
        watched.retain(|p, _| files.contains(p));
        for path in files {
            watched.entry(path.clone()).or_insert_with(|| {
                File::open(&path)
                    .and_then(|f| crate::source::Stamp::of(&f))
                    .ok()
            });
        }
        if !watched.is_empty() {
            let _ = self.tx.try_send(());
        }
        self.parents = next;
    }
}
pub fn paste() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}
#[cfg(test)]
#[test]
fn atomic_replace() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().canonicalize().unwrap();
    let p = dir.join("watch.md");
    let new = dir.join("atomic.tmp");
    std::fs::write(&p, "original").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut watch = Watch::with_callback(move |v| {
        let _ = tx.send(v);
    })
    .unwrap();
    watch.set([p.clone()].into_iter());
    std::thread::sleep(std::time::Duration::from_millis(150));
    std::fs::write(&new, "prefix\noriginal").unwrap();
    std::fs::rename(new, &p).unwrap();
    let paths = rx.recv_timeout(std::time::Duration::from_secs(4)).unwrap();
    assert!(paths.iter().any(|v| path(v) == p), "{paths:?}");
}
