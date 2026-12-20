use std::io::Error;
use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};
pub const PAGE: usize = 65536;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    pub len: u64,
    mtime: Option<SystemTime>,
    id: u64,
}
impl Stamp {
    pub fn of(f: &File) -> io::Result<Self> {
        let m = f.metadata()?;
        if !m.is_file() {
            return Err(Error::other("需要普通文件"));
        }
        #[cfg(unix)]
        let id = {
            use std::os::unix::fs::MetadataExt;
            m.ino()
        };
        #[cfg(windows)]
        let id = crate::platform::file_id(f);
        Ok(Self {
            len: m.len(),
            mtime: m.modified().ok(),
            id,
        })
    }
    pub fn tier(self) -> u8 {
        match self.len {
            ..=16_000_000 => 1,
            ..=256_000_000 => 2,
            _ => 3,
        }
    }
}
#[derive(Clone)]
pub struct Source {
    pub path: PathBuf,
    pub stamp: Stamp,
    pub data: Option<Arc<[u8]>>,
    _bytes: Option<Arc<crate::budget::Lease>>,
}
impl Source {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut f = File::open(path)?;
        let stamp = Stamp::of(&f)?;
        let mut permit = None;
        let data = if stamp.tier() == 1 {
            permit = Some(Arc::new(
                crate::budget::SOURCE.take(stamp.len as usize + 128)?,
            ));
            let mut b = Arc::<[u8]>::new_uninit_slice(stamp.len as usize);
            // Initialize the single final allocation before handing it to Read.
            Arc::get_mut(&mut b)
                .unwrap()
                .fill(std::mem::MaybeUninit::new(0));
            let mut b = unsafe { b.assume_init() };
            f.read_exact(Arc::get_mut(&mut b).unwrap())?;
            std::str::from_utf8(&b).map_err(|_| Error::other("文件不是有效的 UTF-8"))?;
            if Stamp::of(&f)? != stamp {
                return Err(Error::other("读取期间文件已更新"));
            }
            Some(b)
        } else {
            None
        };
        Ok(Self {
            path: path.into(),
            stamp,
            data,
            _bytes: permit,
        })
    }
    pub fn checked(&self) -> io::Result<File> {
        let f = File::open(&self.path)?;
        if Stamp::of(&f)? != self.stamp {
            return Err(Error::other("文件已更新"));
        }
        Ok(f)
    }
    pub fn read(&self, pos: u64, len: usize) -> io::Result<Vec<u8>> {
        if pos.saturating_add(len as u64) > self.stamp.len {
            return Err(Error::other("无效范围"));
        }
        if let Some(b) = &self.data {
            return Ok(b[pos as usize..pos as usize + len].into());
        }
        let f = self.checked()?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(len)
            .map_err(|_| Error::other("读取缓冲区不足"))?;
        bytes.resize(len, 0);
        let mut i = 0;
        while i < len {
            #[cfg(windows)]
            let n = {
                use std::os::windows::fs::FileExt;
                f.seek_read(&mut bytes[i..], pos + i as u64)?
            };
            #[cfg(unix)]
            let n = {
                use std::os::unix::fs::FileExt;
                f.read_at(&mut bytes[i..], pos + i as u64)?
            };
            if n == 0 {
                return Err(Error::other("文件截断"));
            }
            i += n;
        }
        if Stamp::of(&f)? != self.stamp {
            return Err(Error::other("文件已更新"));
        }
        Ok(bytes)
    }
}
// Tests vary disk boundaries without changing the logical slice policy.
#[cfg(test)]
thread_local! {pub static SCAN_PAGE:std::cell::Cell<usize>=const{std::cell::Cell::new(256000)};}
// The line scanner never allocates a line-sized String, even for a file with no LF.
pub fn scan(
    s: &Source,
    mut feed: impl FnMut(u64, &str, bool) -> io::Result<()>,
    cancel: &impl Fn() -> bool,
) -> io::Result<()> {
    let mut offset = 0u64;
    let mut start = 0u64;
    let mut carry = Vec::new();
    #[cfg(test)]
    let page_len = SCAN_PAGE.with(|p| p.get()) as u64;
    #[cfg(not(test))]
    let page_len = 256000u64;
    let note = memchr::memmem::Finder::new(b"[^");
    while offset < s.stamp.len {
        if cancel() {
            return Err(Error::other("已取消"));
        }
        let n = (s.stamp.len - offset).min(page_len) as usize;
        let page;
        let raw = if let Some(v) = &s.data {
            &v[offset as usize..offset as usize + n]
        } else {
            page = s.read(offset, n)?;
            &page
        };
        // Test the page once, so short ordinary lines take the fast path.
        // Any carried line is always checked, even if the marker straddles pages.
        let possible_notes = note.find(raw).is_some();
        offset += n as u64;
        let mut p = 0;
        // Avoid validating an entire mixed page and then individual lines
        // a second time when a multibyte sequence straddles its edge.
        let text = if s.data.is_none() && raw.is_ascii() {
            std::str::from_utf8(raw).ok()
        } else {
            None
        };
        while p < raw.len() {
            let limit = (raw.len() - p).min(8192 - carry.len());
            let bytes = &raw[p..p + limit];
            let found = memchr::memchr(b'\n', bytes);
            let part = &bytes[..found.map_or(limit, |i| i + 1)];
            p += part.len();
            let whole = carry.is_empty() && found.is_some();
            if whole && let Some(t) = text {
                // A complete line inside a validated page starts and ends
                // at an LF or at a previously validated fragment boundary.
                feed(start, &t[p - part.len()..p], possible_notes)?;
                start += part.len() as u64;
                continue;
            }
            let piece = if whole {
                part
            } else {
                carry.extend_from_slice(part);
                &carry
            };
            if found.is_none() && piece.len() < 8192 && offset < s.stamp.len {
                break;
            }
            let line = match std::str::from_utf8(piece) {
                Ok(t) => t,
                Err(e) if e.error_len().is_none() && piece.len() == 8192 => {
                    std::str::from_utf8(&piece[..e.valid_up_to()]).unwrap()
                }
                Err(_) => return Err(Error::other("文件不是有效的 UTF-8")),
            };
            let used = line.len();
            feed(start, line, possible_notes || !whole)?;
            start += used as u64;
            if !whole {
                carry.drain(..used);
            }
        }
    }
    if !carry.is_empty() {
        feed(
            start,
            std::str::from_utf8(&carry).map_err(|_| Error::other("无效 UTF-8"))?,
            true,
        )?
    }
    Ok(())
}

#[test]
fn reload_and_search_pin_share_quota() {
    use crate::budget::{SOURCE, reader_session};
    let _session = reader_session();
    let file = tempfile::NamedTempFile::new().unwrap();
    file.as_file().set_len(16_000_000).unwrap();
    let old = Source::open(file.path()).unwrap();
    let search = old.clone();
    drop(old);
    let fresh = Source::open(file.path()).unwrap();
    assert_eq!(SOURCE.live(), 32_000_256);
    assert!(Source::open(file.path()).is_err());
    drop(search);
    let next = Source::open(file.path()).unwrap();
    drop((fresh, next));
    assert_eq!(SOURCE.live(), 0);
}
