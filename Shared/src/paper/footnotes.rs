//! Page and column footnotes. Keep the document's reference history across
//! flows, but start a new set of placed lines below each body of text.
//! Label widths, note numbering and endnotes live in notes.rs.
use super::*;

struct PendingNote {
    number: usize,
    lines: std::vec::IntoIter<Line>,
    inset: f64,
    start: bool,
}

pub(super) struct PlacedLine {
    pub(super) number: Option<usize>,
    line: Line,
    gap: f64,
    inset: f64,
}

#[derive(Default)]
pub(super) struct Footnotes<'a> {
    pub(super) definitions: HashMap<usize, &'a [Span]>,
    seen: HashSet<usize>,
    pending: VecDeque<PendingNote>,
    pub(super) lines: Vec<PlacedLine>,
    pub(super) height: f64,
}

impl Footnotes<'_> {
    pub(super) fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(super) fn needs_note(&self, number: usize) -> bool {
        self.definitions.contains_key(&number) && !self.seen.contains(&number)
    }

    fn place(&mut self, note: &mut PendingNote, space: &NoteSpace) {
        while let Some(line) = note.lines.as_slice().first() {
            let substantial =
                self.lines.len() >= 2 && self.lines.last().is_some_and(|row| row.number.is_none());
            let last = (substantial && !note.start && note.lines.len() == 2)
                .then(|| &note.lines.as_slice()[1]);
            let Some((gap, next)) = space.fit(self.height, note.start, line, last) else {
                break;
            };
            self.lines.push(PlacedLine {
                number: std::mem::take(&mut note.start).then_some(note.number),
                line: note.lines.next().unwrap(),
                gap,
                inset: note.inset,
            });
            self.height = next;
        }
    }
}

// The normal allowance can yield to the first line of a new note. During
// lookahead the body has not been placed, so only the allowance is known.
struct NoteSpace {
    style: crate::document_style::Notes,
    limit: f64,
    available: f64,
    at_start: bool,
}

impl NoteSpace {
    // Both lookahead and placement pay for one separator per flow. If the
    // fragment already has enough lines, preserve the last pair as a unit.
    fn fit(&self, used: f64, start: bool, line: &Line, last: Option<&Line>) -> Option<(f64, f64)> {
        let gap = if used == 0. {
            self.style.gap
        } else if start {
            self.style.spacing
        } else {
            0.
        };
        let next = used + gap + line_height(self.style.line, line);
        if last.is_some_and(|tail| next + line_height(self.style.line, tail) > self.limit) {
            return None;
        }
        // An empty flow must make progress even with a tall continuation.
        let first = start || self.at_start && used == 0.;
        (next <= self.limit || first && next <= self.available).then_some((gap, next))
    }
}

impl Composer<'_> {
    pub(super) fn footnote_limit(&self) -> f64 {
        (self.geometry.bottom - self.geometry.top) * 0.34
    }

    fn note_space(&self, main_height: f64) -> NoteSpace {
        let mut body = self.y + main_height;
        if self.columns.shared_notes
            && let Some(left) = self.columns.left_end
        {
            body = body.max(left);
        }
        let available = self.geometry.bottom - body;
        NoteSpace {
            style: self.style.notes,
            limit: self.footnote_limit().min(available),
            available,
            at_start: body == self.flow_top(),
        }
    }

    pub(super) fn new_notes_height(&mut self, numbers: &[usize], existing: f64) -> f64 {
        let space = NoteSpace {
            style: self.style.notes,
            limit: self.footnote_limit(),
            available: f64::INFINITY,
            at_start: false,
        };
        let mut height = existing;
        let mut seen = HashSet::new();
        for &number in numbers {
            if self.footnotes.seen.contains(&number) || !seen.insert(number) {
                continue;
            }
            let Some(spans) = self.footnotes.definitions.get(&number) else {
                continue;
            };
            let lines = self.layout_note(number, spans);
            for (index, line) in lines.iter().enumerate() {
                let last = (index >= 2 && index + 2 == lines.len()).then(|| &lines[index + 1]);
                let Some((_, next)) = space.fit(height, index == 0, line, last) else {
                    break;
                };
                height = next;
            }
        }
        height - existing
    }

    pub(super) fn reserve_notes(
        &mut self,
        notes: impl IntoIterator<Item = usize>,
        main_height: f64,
    ) {
        for number in notes {
            if !self.footnotes.seen.insert(number) {
                continue;
            }
            let Some(spans) = self.footnotes.definitions.get(&number) else {
                continue;
            };
            let mut note = PendingNote {
                number,
                lines: self.layout_note(number, spans).into_iter(),
                inset: self.note_inset(number),
                start: true,
            };
            // The new reference owns its first line even when an earlier
            // continuation exhausted its allowance. Queue only the remainder.
            let space = self.note_space(main_height);
            self.footnotes.place(&mut note, &space);
            if note.lines.len() > 0 {
                self.footnotes.pending.push_back(note);
            }
        }
    }

    pub(super) fn fill_notes(&mut self, main_height: f64) {
        let space = self.note_space(main_height);
        while let Some(mut note) = self.footnotes.pending.pop_front() {
            self.footnotes.place(&mut note, &space);
            if note.lines.len() > 0 {
                self.footnotes.pending.push_front(note);
                break;
            }
        }
    }

    pub(super) fn finish_notes(&mut self) {
        if self.footnotes.lines.is_empty() {
            return;
        }
        self.pages
            .last_mut()
            .unwrap()
            .3
            .footnotes(&self.columns, self.footnotes.height);
        // Shared notes always start at the left margin, even if the final
        // reference was in the right column.
        let column = self.columns.left_end;
        if self.columns.shared_notes {
            self.columns.left_end = None;
        }
        let mut y = self.note_top();
        self.note_rule(y);
        for row in std::mem::take(&mut self.footnotes.lines) {
            y += row.gap;
            y += self.place_note_line(row.number, row.line, y, row.inset);
        }
        self.footnotes.height = 0.0;
        self.columns.left_end = column;
    }
}
