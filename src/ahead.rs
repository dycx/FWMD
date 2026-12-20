//! A conservative shortcut for a block of definitions at EOF. The ordinary
//! scanner remains authoritative. Never assume a suffix is outside a fence
//! or that a matching definition near EOF is the first one.
use crate::{
    index::{Block, Doc},
    source::{Source, Stamp},
    structure::{FOOT, hash},
};
use memchr::{memchr, memmem::Finder, memrchr};
use std::io::{self, Read};

#[derive(Default)]
pub struct Footer(Vec<(Block, String)>);

impl Footer {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn probe(src: &Source, cancel: &impl Fn() -> bool) -> io::Result<Self> {
        let size = src.stamp.len;
        let tail = src.read(size - 65536, 65536)?;
        let Some(end) = memchr(b'\n', &tail) else {
            return Ok(Self::default());
        };
        let Ok(text) = std::str::from_utf8(&tail[end + 1..]) else {
            return Ok(Self::default());
        };
        if !text.contains("]:") {
            return Ok(Self::default());
        }
        let mut defs = Vec::new();
        let mut blank = false;
        let mut off = size - text.len() as u64;
        let mut first = 0;
        for line in text.split_inclusive('\n') {
            let raw = line.trim_end_matches(['\r', '\n']);
            if let Some((label, body)) = raw.strip_prefix('[').and_then(|t| t.split_once("]:")) {
                if !blank
                    || body.trim().is_empty()
                    || label.is_empty()
                    || label.len() > 256
                    || label.contains(['[', ']', '\\'])
                    || line.len() > 8192
                    || defs.len() >= 32
                {
                    return Ok(Self::default());
                }
                let foot = label.starts_with('^');
                if !foot
                    && pulldown_cmark::Parser::new(line)
                        .reference_definitions()
                        .get(label)
                        .is_none()
                {
                    return Ok(Self::default());
                }
                if defs.is_empty() {
                    first = off
                }
                defs.push((
                    Block {
                        at: off as u32,
                        len: line.len() as u32,
                        kind: if foot { FOOT } else { 0 },
                        aux: hash(label),
                        lines: 1,
                    },
                    label.to_owned(),
                ));
            } else if !defs.is_empty() && !raw.is_empty() {
                return Ok(Self::default());
            }
            blank = raw.is_empty();
            off += line.len() as u64;
        }
        if !defs.is_empty() && clear_prefix(src, first, cancel)? {
            Ok(Self(defs))
        } else {
            Ok(Self::default())
        }
    }
    pub fn apply(&self, d: &mut Doc) -> io::Result<()> {
        if self.0.is_empty() || d.refs.n != 0 {
            return Ok(());
        }
        for (b, name) in &self.0 {
            d.refs.reference(*b)?;
            if b.kind == FOOT {
                d.notes.confirm(&name[1..], b.at);
            }
        }
        d.notes = std::mem::take(&mut d.notes).numbered();
        Ok(())
    }
}

// Read whole-line windows with one short-lived shared handle per 8 MiB.
// Search for the three byte sequences that could invalidate the shortcut.
// A prior definition, ambiguous fence, very long line or changed file
// leaves the reader on the normal full-index path.
fn clear_prefix(src: &Source, end: u64, cancel: &impl Fn() -> bool) -> io::Result<bool> {
    let marker = Finder::new(b"]:");
    let ticks = Finder::new(b"\x60\x60\x60");
    let tilde = Finder::new(b"~~~");
    let mut fence = None;
    let mut buf = vec![0u8; 256000];
    let mut carry = 0;
    let mut at = 0;
    let mut f = src.checked()?;
    let mut until = 8 << 20;
    while at < end {
        if cancel() {
            return Err(io::Error::other("已取消"));
        }
        if at >= until {
            f = src.checked()?;
            io::Seek::seek(&mut f, io::SeekFrom::Start(at))?;
            until = at + (8 << 20);
        }
        if Stamp::of(&f)? != src.stamp {
            return Err(io::Error::other("文件已更新"));
        }
        let n = (buf.len() - carry).min((end - at) as usize);
        f.read_exact(&mut buf[carry..carry + n])?;
        at += n as u64;
        let Some(last) = memrchr(b'\n', &buf[..carry + n]) else {
            return Ok(false);
        };
        let page = &buf[..=last];
        if marker.find(page).is_some()
            || page
                .chunks_exact(4096)
                .any(|chunk| memchr(b'\n', chunk).is_none())
        {
            return Ok(false);
        }
        if at == n as u64 && (page.starts_with(b"---") || page.starts_with(b"\xef\xbb\xbf")) {
            return Ok(false);
        }
        let mut backticks = ticks.find_iter(page).peekable();
        let mut tildes = tilde.find_iter(page).peekable();
        let mut through = 0;
        loop {
            let p = match (backticks.peek(), tildes.peek()) {
                (None, None) => break,
                (Some(_), None) => backticks.next().unwrap(),
                (Some(a), Some(b)) if a < b => backticks.next().unwrap(),
                _ => tildes.next().unwrap(),
            };
            if p < through {
                continue;
            }
            let start = memrchr(b'\n', &page[..p]).map_or(0, |x| x + 1);
            let stop = p + memchr(b'\n', &page[p..]).unwrap();
            let before = &page[start..p];
            let line = &page[p..stop];
            through = stop + 1;
            if before.len() > 3 || !before.iter().all(|&c| c == b' ') {
                continue;
            }
            let c = line[0];
            let run = line.iter().take_while(|&&b| b == c).count();
            let info = &line[run..];
            match fence {
                Some((ch, width)) if ch == c && run >= width && info.trim_ascii().is_empty() => {
                    fence = None
                }
                None if c == 126 || !info.contains(&96) => fence = Some((c, run)),
                _ => {}
            }
        }
        let used = last + 1;
        buf.copy_within(used..carry + n, 0);
        carry = carry + n - used;
    }
    src.checked()?;
    Ok(fence.is_none() && carry == 0)
}

#[test]
fn footer_respects_fences_duplicates_and_cancellation() {
    use std::io::Write;
    let _session = crate::budget::reader_session();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    writeln!(
        file,
        "[read][end] [^n]\n\n# section\n\n~~~rust\ncode\n~~~\n"
    )
    .unwrap();
    let lines = "paragraph\n\n".repeat(10000);
    for _ in 0..150 {
        file.write_all(lines.as_bytes()).unwrap();
    }
    writeln!(file, "\n[end]: /first\n\n[^n]: stable\n").unwrap();
    let open = || Source::open(file.path()).unwrap();
    assert!(Footer::probe(&open(), &|| true).is_err());
    let mut ready = false;
    let mut full = Doc::stream(
        open(),
        || false,
        true,
        |mut d| {
            if d.refs.n > 0 {
                assert_eq!(
                    crate::structure::definition(&d.src, &mut d.refs, "end").as_deref(),
                    Some("/first")
                );
                assert_eq!(d.notes.get("n").unwrap().number, 1);
                assert!(d.index_bytes() <= 240 * 1024);
                ready = true;
            }
        },
    )
    .unwrap();
    assert!(ready);
    assert_eq!(full.refs.n, 2);
    assert_eq!(
        crate::structure::definition(&full.src, &mut full.refs, "end").as_deref(),
        Some("/first")
    );
    drop(full);
    for before in [
        "[end]: /earlier\n\n",
        "~~~\n",
        "   \x60\x60\x60\x60text\n\x60\x60\x60\n",
    ] {
        let mut f = file.reopen().unwrap();
        f.write_all(before.as_bytes()).unwrap();
        assert!(Footer::probe(&open(), &|| false).unwrap().is_empty());
    }
}
