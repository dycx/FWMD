//! Number footnotes by first citation, independent of viewport order.
//! The main definition index spills to disk. This optional numbering
//! overlay holds <= 512 entries and <= 8 KiB of folded labels per index.
//! Further labels stay readable in source notation, without renumbering.
use pulldown_cmark::{Event, Options, Parser};
use unicase::UniCase;

const MISSING: u32 = u32::MAX;
#[derive(Clone)]
pub struct Note {
    name: Box<str>,
    first: u32,
    definition: u32,
    pub number: u16,
}
impl Note {
    pub fn destination(&self, back: bool) -> Option<u32> {
        let dest = if back { self.first } else { self.definition };
        (dest != MISSING).then_some(dest)
    }
}
#[derive(Default, Clone)]
pub struct Notes {
    entries: Vec<Note>,
    bytes: usize,
}
fn key(label: &str) -> String {
    let label = label.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    UniCase::new(label).to_folded_case()
}
#[test]
fn numbering_budget() {
    let mut notes = Notes::default();
    for i in 0..2_000 {
        let name = format!("note{i}");
        notes.record(&name, i, false);
        notes.record(&name, 2000 + i, true);
    }
    let notes = notes.numbered();
    assert!(notes.allocated() <= 24 * 1024);
    assert_eq!(notes.get("note511").unwrap().number, 512);
    assert!(notes.get("note512").is_none());
    assert!(notes.get("unresolved").is_none());
}
impl Notes {
    pub fn allocated(&self) -> usize {
        self.entries.capacity() * std::mem::size_of::<Note>() + self.bytes
    }
    pub fn record(&mut self, label: &str, offset: u32, is_definition: bool) {
        if label.contains(['\r', '\n']) || label.is_empty() {
            return;
        }
        let k = key(label);
        let idx = match self.entries.iter().position(|e| *e.name == k) {
            Some(i) => i,
            None if self.entries.len() < 512 && self.bytes + k.len() <= 8192 => {
                self.bytes += k.len();
                self.entries.push(Note {
                    name: k.into(),
                    first: MISSING,
                    definition: MISSING,
                    number: 0,
                });
                self.entries.len() - 1
            }
            _ => return,
        };
        let e = &mut self.entries[idx];
        if is_definition {
            e.definition = e.definition.min(offset);
        } else {
            e.first = e.first.min(offset);
        }
    }
    // Use old mode solely as a candidate scanner: it emits references even
    // when the definition is outside this block. No layout is performed.
    pub fn references(&mut self, t: &str, base: u32, pad: usize) {
        for (e, p) in Parser::new_ext(t, crate::layout::OPTIONS | Options::ENABLE_OLD_FOOTNOTES)
            .into_offset_iter()
        {
            if let Event::FootnoteReference(label) = e {
                self.record(&label, base + p.start.saturating_sub(pad) as u32, false)
            }
        }
    }
    // Prefix numbering must not reserve entries for uncited future labels.
    pub fn confirm(&mut self, label: &str, offset: u32) {
        let k = key(label);
        if let Some(entry) = self.entries.iter_mut().find(|e| *e.name == k) {
            entry.definition = entry.definition.min(offset)
        }
    }
    pub fn numbered(mut self) -> Self {
        self.entries.sort_unstable_by_key(|e| e.first);
        let mut n = 0;
        for e in &mut self.entries {
            if e.first != MISSING && e.definition != MISSING {
                n += 1;
                e.number = n;
            }
        }
        self
    }
    pub fn get(&self, label: &str) -> Option<&Note> {
        let k = key(label);
        self.entries.iter().find(|e| *e.name == k && e.number > 0)
    }
    // pulldown-cmark resolves GFM footnotes only if the parser input
    // includes a definition. Supply bounded, non-rendered stubs for this
    // fragment's confirmed labels. The clip still indexes original bytes.
    pub fn prefix(&self, t: &str, partial: bool) -> (String, bool) {
        let mut prefix = String::new();
        let mut missing = false;
        let mut seen = [false; 513];
        for (event, range) in
            Parser::new_ext(t, crate::layout::OPTIONS | Options::ENABLE_OLD_FOOTNOTES)
                .into_offset_iter()
        {
            if let Event::FootnoteReference(label) = event {
                if let Some(note) = self.get(&label) {
                    let raw = &t[range];
                    let i = note.number as usize;
                    if !seen[i]
                        && raw.starts_with("[^")
                        && raw.ends_with(']')
                        && !raw.contains(['\r', '\n'])
                        && prefix.len() + raw.len() + 5 <= 8192
                    {
                        prefix.push_str(raw);
                        prefix.push_str(": x\n\n");
                        seen[i] = true;
                    }
                } else if partial {
                    missing = true;
                }
            }
        }
        (prefix, missing)
    }
}
