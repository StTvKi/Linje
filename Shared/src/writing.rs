mod paragraphs;
mod syntax;
pub use crate::footnotes::reserved_note_labels;
use crate::locale::pick as tr;
use std::ops::Range;
use std::sync::{Arc, Weak};

use eframe::egui::{
    self,
    epaint::text::{FontsView, LayoutJob, PlacedRow},
    text::{CCursor, CCursorRange},
    text_edit::{TextEditOutput, TextEditState},
};
#[cfg(target_os = "macos")]
use objc2_foundation::{NSRange, NSString, NSStringCompareOptions};

/// TextEdit collapses a selection as soon as another widget owns input.
/// Keep both ends, including their direction, while Settings has focus.
#[derive(Default)]
pub struct SettingsFocus {
    saved: Option<(egui::Id, u64, CCursorRange)>,
}

impl SettingsFocus {
    pub fn pause(&mut self, ctx: &egui::Context, id: egui::Id, document: u64) {
        self.saved = TextEditState::load(ctx, id)
            .and_then(|state| state.cursor.char_range())
            .filter(|_| ctx.memory(|m| m.has_focus(id)))
            .map(|range| (id, document, range));
        ctx.memory_mut(|m| m.stop_text_input());
    }

    pub fn resume(&mut self, ctx: &egui::Context, id: egui::Id, document: u64) {
        let Some((owner, revision, range)) = self.saved else {
            return;
        };
        // The modal layer can still own input on the first pass after closing.
        if ctx.memory(|m| m.top_modal_layer().is_some()) {
            ctx.request_repaint();
            return;
        }
        self.saved = None;
        if (id, document) == (owner, revision)
            && let Some(mut state) = TextEditState::load(ctx, id)
        {
            state.cursor.set_char_range(Some(range));
            state.store(ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }
}

const CONTINUATION_INDENT: f32 = 12.0;
const LAYOUT_BYTES: usize = 16 * 1024;

// Only reuse complete batches. The discarded last row can depend on
// characters beyond the end of the preceding wrapped row.
struct BatchEnd {
    inspected: usize,
    consumed: usize,
    rows: usize,
}

#[derive(Default)]
pub struct WrappedText {
    cached: Option<Arc<egui::Galley>>,
    batches: Vec<BatchEnd>,
    paragraphs: paragraphs::Paragraphs,
    syntax: Vec<(Range<usize>, &'static str)>,
    syntax_source: String,
    atlas: Weak<egui::Galley>,
    cached_style: Option<(egui::Color32, crate::chrome::Theme)>,
}

impl WrappedText {
    /// Inactive tabs need the parsed colour ranges, but the glyphs and
    /// row meshes for a long document can be rebuilt when it becomes visible.
    pub fn release_rows(&mut self) {
        self.cached = None;
        self.batches.clear();
        self.paragraphs = Default::default();
        self.atlas = Weak::new();
        self.cached_style = None;
    }

    pub fn layout(
        &mut self,
        ui: &egui::Ui,
        text: &str,
        width: f32,
        font: &egui::FontId,
    ) -> Arc<egui::Galley> {
        self.layout_viewport(ui, text, width, font, None)
    }

    pub fn reflow_pending(&self) -> bool {
        self.paragraphs.pending
    }

    pub fn layout_viewport(
        &mut self,
        ui: &egui::Ui,
        text: &str,
        width: f32,
        font: &egui::FontId,
        viewport: Option<egui::Rect>,
    ) -> Arc<egui::Galley> {
        let color = ui
            .visuals()
            .override_text_color
            .unwrap_or_else(|| ui.visuals().widgets.inactive.text_color());
        // The first section may be a heading or directive rather than body text.
        let theme = crate::chrome::theme(ui);
        let style = (color, theme);
        // Match egui's wrap-width rounding. A new atlas invalidates glyph
        // coordinates even if the text, font, scale and color are unchanged.
        let width = (width - CONTINUATION_INDENT).max(12.0).round();
        // Replacing earlier rows during a drag moves its endpoint relative
        // to the pointer before the scroll offset has been adjusted.
        let advance = ui.ctx().current_pass_index() == 0
            && ui.input(|i| !i.pointer.any_down() && !i.pointer.any_released());
        ui.fonts_mut(|fonts| {
            // A cached probe follows egui's font cache lifetime and pixel scale.
            let probe = fonts.layout_no_wrap("M".into(), font.clone(), color);
            let atlas = Arc::downgrade(&probe);
            if !self.atlas.ptr_eq(&atlas) || self.cached_style != Some(style) {
                self.release_rows();
            }
            let previous = self
                .cached
                .take()
                .filter(|g| g.job.sections[0].format.font_id == *font);
            let unchanged = previous.as_ref().is_some_and(|g| g.text() == text);
            let same_width = previous
                .as_ref()
                .is_some_and(|g| g.job.wrap.max_width == width);
            if unchanged && same_width && !self.reflow_pending() {
                self.cached = previous;
                return self.cached.as_ref().unwrap().clone();
            }
            let mut job = LayoutJob::simple(text.to_owned(), font.clone(), color, width);
            self.color_sections(&mut job, theme);
            let galley = Arc::new(if paragraphs::Paragraphs::supports(text) {
                self.batches.clear();
                self.paragraphs.layout(
                    fonts,
                    job,
                    probe.pixels_per_point,
                    viewport.filter(|_| unchanged),
                    advance && same_width,
                )
            } else {
                self.paragraphs = Default::default();
                self.layout_batches(fonts, job, previous.filter(|_| same_width))
            });
            self.atlas = atlas;
            self.cached_style = Some(style);
            self.cached = Some(galley.clone());
            galley
        })
    }

    // An exceptionally long unbroken line can span many batches. Only
    // the prefix whose shaping lookahead is unchanged may be reused.
    fn layout_batches(
        &mut self,
        fonts: &mut FontsView<'_>,
        job: LayoutJob,
        previous: Option<Arc<egui::Galley>>,
    ) -> egui::Galley {
        let text = job.text.as_str();
        let mut prefix = Vec::new();
        let mut start = 0;
        let mut keep = 0usize;
        if let Some(old) = previous.filter(|_| !self.batches.is_empty()) {
            // A change near the end of a long code block can affect the
            // colour of earlier rows even if their bytes are unchanged.
            let styled_until = old
                .job
                .sections
                .iter()
                .zip(&job.sections)
                .find_map(|(a, b)| {
                    if a.format.color != b.format.color {
                        Some(a.byte_range.start.0)
                    } else if a.byte_range.end != b.byte_range.end {
                        Some(a.byte_range.end.0.min(b.byte_range.end.0))
                    } else {
                        None
                    }
                })
                .unwrap_or(text.len());
            let mut inspected = 0;
            for end in &self.batches {
                let next = inspected.max(end.inspected);
                if next >= text.len()
                    || next > styled_until
                    || text.as_bytes()[inspected..next] != old.text().as_bytes()[inspected..next]
                {
                    break;
                }
                inspected = next;
                keep += 1;
            }
            if let Some(last) = keep.checked_sub(1usize).map(|i| &self.batches[i]) {
                start = last.consumed;
                prefix = match Arc::try_unwrap(old) {
                    Ok(mut g) => {
                        g.rows.truncate(last.rows);
                        g.rows
                    }
                    Err(g) => g.rows[..last.rows].to_vec(),
                };
            }
        }
        self.batches.truncate(keep);
        if text.len() > LAYOUT_BYTES {
            layout_in_parts(
                fonts,
                job,
                start,
                prefix,
                &mut self.batches,
                CONTINUATION_INDENT,
            )
        } else {
            wrapped_layout(fonts, job)
        }
    }
}

// epaint builds a temporary glyph vector for each entire paragraph before
// wrapping. Limit that scratch space even when a file has no hard breaks.
fn wrapped_layout(fonts: &mut FontsView<'_>, job: LayoutJob) -> egui::Galley {
    let mut result = (*fonts.layout_job(job)).clone();
    indent(&mut result);
    result
}

fn indent(result: &mut egui::Galley) {
    // TextEdit uses the same rows for hit testing, selection and rendering.
    let mut continuation = false;
    for row in &mut result.rows {
        if continuation {
            translate_row(row, egui::vec2(CONTINUATION_INDENT, 0.0));
            result.mesh_bounds = result
                .mesh_bounds
                .union(row.visuals.mesh_bounds.translate(row.pos.to_vec2()));
            result.rect = result.rect.union(row.rect());
        }
        continuation = !row.ends_with_newline;
    }
}

fn translate_row(row: &mut PlacedRow, offset: egui::Vec2) {
    row.pos += offset;
}

fn section(job: &LayoutJob, bytes: Range<usize>) -> LayoutJob {
    let format = &job.sections[0].format;
    let mut part = LayoutJob::simple(
        job.text[bytes.clone()].to_owned(),
        format.font_id.clone(),
        format.color,
        job.wrap.max_width,
    );
    if job.sections.len() > 1 && !bytes.is_empty() {
        let start = job
            .sections
            .partition_point(|v| v.byte_range.end.0 <= bytes.start);
        part.sections = job.sections[start..]
            .iter()
            .take_while(|v| v.byte_range.start.0 < bytes.end)
            .map(|v| {
                let mut section = v.clone();
                section.byte_range = v.byte_range.start.saturating_sub(bytes.start)
                    ..(v.byte_range.end - bytes.start).min(bytes.len().into());
                section
            })
            .collect();
    }
    part
}

fn layout_in_parts(
    fonts: &mut FontsView<'_>,
    job: LayoutJob,
    start: usize,
    prefix: Vec<PlacedRow>,
    ends: &mut Vec<BatchEnd>,
    indent: f32,
) -> egui::Galley {
    let format = &job.sections[0].format;
    let mut remaining = &job.text[start..];
    let mut completed = prefix.len();
    let mut limit = LAYOUT_BYTES;
    let mut batches = Vec::new();
    loop {
        let end = remaining.floor_char_boundary(limit);
        let from = job.text.len() - remaining.len();
        let part = section(&job, from..from + end);
        // Store compact rows like the prefix copies. Mixing renderer capacities
        // with compact copies raises the footprint across repeated edits.
        let mut rows = fonts.layout_job(part).rows.clone();
        if end == remaining.len() {
            batches.push(rows);
            break;
        }

        // Only the last row can still change when more text arrives. Start
        // there next time, including when the part ended just after a newline.
        let unfinished = rows.pop().unwrap();
        if rows.is_empty() {
            // A very wide editor or a run of zero-width glyphs.
            limit = limit.saturating_mul(2);
            continue;
        }
        let retry: usize = unfinished.glyphs.iter().map(|g| g.chr.len_utf8()).sum();
        // Include lookahead bytes skipped by floor_char_boundary.
        let inspected = job.text.len() - remaining.len() + limit;
        remaining = &remaining[end - retry..];
        completed += rows.len();
        ends.push(BatchEnd {
            inspected,
            consumed: job.text.len() - remaining.len(),
            rows: completed,
        });
        batches.push(rows);
        limit = LAYOUT_BYTES;
    }

    let mut result = (*fonts.layout_job(LayoutJob::simple(
        String::new(),
        format.font_id.clone(),
        format.color,
        job.wrap.max_width,
    )))
    .clone();
    result.job = Arc::new(job);
    result.rows = Vec::with_capacity(completed + batches.last().unwrap().len());
    result.rect = egui::Rect::ZERO;
    result.mesh_bounds = egui::Rect::NOTHING;
    result.num_vertices = 0;
    result.num_indices = 0;
    let mut continuation = false;
    for (batch, rows) in std::iter::once(prefix).chain(batches).enumerate() {
        // Row rectangles are rounded to GUI units. Snap each join back to
        // the pixel grid to avoid accumulating drift at fractional scales.
        let scale = result.pixels_per_point;
        let offset = egui::vec2(0.0, (result.rect.bottom() * scale).round() / scale);
        for mut row in rows {
            if batch > 0 {
                translate_row(
                    &mut row,
                    egui::vec2(if continuation { indent } else { 0. }, offset.y),
                );
            }
            continuation = !row.ends_with_newline;
            result.num_vertices += row.visuals.mesh.vertices.len();
            result.num_indices += row.visuals.mesh.indices.len();
            result.mesh_bounds = result
                .mesh_bounds
                .union(row.visuals.mesh_bounds.translate(row.pos.to_vec2()));
            result.rect = result.rect.union(row.rect());
            result.rows.push(row);
        }
    }
    // Preserve egui's allowance for subpixel rounding at the wrap boundary.
    let limit = result.job.wrap.max_width + indent;
    if result.rect.width() <= limit + 1.0 {
        result.rect.max.x = result.rect.max.x.min(limit);
    }
    result
}

pub struct Match {
    pub bytes: Range<usize>,
    pub chars: Range<usize>,
}

#[derive(Default)]
pub struct Find {
    pub open: bool,
    pub replace: bool,
    pub focus: bool,
    pub query: String,
    pub replacement: String,
    pub matches: Vec<Match>,
    pub current: Option<usize>,
    pub revision: Option<u64>,
}

impl Find {
    pub fn replace_matches(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &mut String,
        revision: u64,
        all: bool,
    ) -> Option<Range<usize>> {
        self.ensure_current(text, revision);
        let index = if all { 0 } else { self.current.unwrap_or(0) };
        let start = self.matches.get(index)?.chars.start;
        let range = start..start + self.replacement.chars().count();
        edit_with_undo(ctx, id, text, |text, _| {
            if all {
                for found in self.matches.iter().rev() {
                    text.replace_range(found.bytes.clone(), &self.replacement);
                }
            } else {
                text.replace_range(self.matches[index].bytes.clone(), &self.replacement);
            }
            cursors(range.clone())
        });
        Some(range)
    }

    /// Call after the editor updates the revision and refreshes the matches.
    pub fn after_replace(&mut self, range: Range<usize>, all: bool) -> Range<usize> {
        if all || self.matches.is_empty() {
            return range;
        }
        let i = self
            .matches
            .partition_point(|hit| hit.chars.start < range.end)
            % self.matches.len();
        self.current = Some(i);
        self.matches[i].chars.clone()
    }

    pub fn status(&self) -> String {
        let total = self.matches.len();
        match self.current {
            Some(index) => crate::locale::tr_format!("{} of {total}", "{} av {total}", index + 1),
            None if total == 1 => tr("1 match", "1 treff").to_owned(),
            None => crate::locale::tr_format!("{total} matches", "{total} treff"),
        }
    }

    pub fn ensure_current(&mut self, text: &str, revision: u64) {
        if self.revision != Some(revision) {
            self.refresh(text, revision);
        }
    }

    pub fn refresh(&mut self, text: &str, revision: u64) {
        self.revision = Some(revision);
        self.current = None;
        self.matches.clear();
        if self.query.is_empty() || text.is_empty() {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            let index = utf16_index(text);
            let document = NSString::from_str(text);
            let query = NSString::from_str(&self.query);
            let end = document.length();
            let mut start = 0;
            while start < end {
                let range = document.rangeOfString_options_range(
                    &query,
                    NSStringCompareOptions::CaseInsensitiveSearch,
                    NSRange::new(start, end - start),
                );
                let Some(found) = from_utf16(&index, range.location, range.length) else {
                    break;
                };
                self.matches.push(found);
                start = range.location + range.length;
            }
        }
        #[cfg(windows)]
        {
            use unicode_normalization::UnicodeNormalization;
            use unicode_segmentation::UnicodeSegmentation;
            let mut folded = String::new();
            let mut offsets = Vec::new();
            let mut chars = 0;
            for (byte, cluster) in text.grapheme_indices(true) {
                offsets.push((folded.len(), byte, chars));
                folded.extend(cluster.nfc().flat_map(char::to_lowercase));
                chars += cluster.chars().count();
            }
            offsets.push((folded.len(), text.len(), chars));
            let query: String = self.query.nfc().flat_map(char::to_lowercase).collect();
            for (at, _) in folded.match_indices(&query) {
                let offset = |n| {
                    offsets
                        .binary_search_by_key(&n, |v| v.0)
                        .ok()
                        .map(|i| offsets[i])
                };
                if let (Some((_, a, b)), Some((_, c, d))) = (offset(at), offset(at + query.len())) {
                    self.matches.push(Match {
                        bytes: a..c,
                        chars: b..d,
                    });
                }
            }
        }
    }

    pub fn next(&mut self, previous: bool) -> Option<&Match> {
        if self.matches.is_empty() {
            return None;
        }
        let next = if previous {
            self.current
                .and_then(|index| index.checked_sub(1))
                .unwrap_or(self.matches.len() - 1)
        } else {
            self.current
                .map_or(0, |index| (index + 1) % self.matches.len())
        };
        self.current = Some(next);
        self.matches.get(next)
    }
}

pub fn utf16_index(text: &str) -> Vec<(usize, usize)> {
    let mut units = 0;
    let mut index = Vec::with_capacity(text.chars().count() + 1);
    for (byte, ch) in text.char_indices() {
        index.push((units, byte));
        units += ch.len_utf16();
    }
    index.push((units, text.len()));
    index
}

pub fn from_utf16(index: &[(usize, usize)], location: usize, length: usize) -> Option<Match> {
    if length == 0 {
        return None;
    }
    let start = index
        .binary_search_by_key(&location, |entry| entry.0)
        .ok()?;
    let end = index
        .binary_search_by_key(&location.checked_add(length)?, |entry| entry.0)
        .ok()?;
    Some(Match {
        bytes: index[start].1..index[end].1,
        chars: start..end,
    })
}

pub fn cursors(range: Range<usize>) -> CCursorRange {
    CCursorRange::two(CCursor::new(range.start), CCursor::new(range.end))
}

// Retain the direction of a selection across disk reloads. Translate positions
// in the unchanged suffix, and clamp positions inside replaced text.
pub fn reloaded_state(ctx: &egui::Context, id: egui::Id, old: &str, new: &str) -> TextEditState {
    let mut state = TextEditState::default();
    if let Some(mut range) = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range()) {
        let prefix = old
            .chars()
            .zip(new.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let old_len = old.chars().count();
        let new_len = new.chars().count();
        let suffix = old
            .chars()
            .rev()
            .zip(new.chars().rev())
            .take(old_len.min(new_len) - prefix)
            .take_while(|(a, b)| a == b)
            .count();
        for c in [&mut range.primary, &mut range.secondary] {
            c.index.0 = if suffix > 0 && c.index.0 >= old_len - suffix {
                new_len - old_len.saturating_sub(c.index.0)
            } else {
                c.index.0.min(new_len - suffix)
            };
        }
        state.cursor.set_char_range(Some(range));
    }
    state
}

#[test]
fn reload_preserves_unicode_selection_and_clamps_deleted_text() {
    let ctx = egui::Context::default();
    let id = egui::Id::unique("reload");
    let mut state = TextEditState::default();
    set_selection(&mut state, 2..5);
    state.store(&ctx, id);
    let s = reloaded_state(&ctx, id, "ø blå", "🌳 ø blå");
    assert_eq!(s.cursor.char_range().unwrap(), cursors(4..7));
    let s = reloaded_state(&ctx, id, "ø blå", "ø");
    assert_eq!(s.cursor.char_range().unwrap(), cursors(1..1));
}

pub fn set_selection(state: &mut TextEditState, range: Range<usize>) {
    state.cursor.set_char_range(Some(cursors(range)));
}

pub fn edit_with_undo(
    ctx: &egui::Context,
    id: egui::Id,
    text: &mut String,
    edit: impl FnOnce(&mut String, CCursorRange) -> CCursorRange,
) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let before = state
        .cursor
        .char_range()
        .unwrap_or_else(|| CCursorRange::one(CCursor::new(0)));
    let mut undoer = state.undoer();
    undoer.add_undo(&(before, text.clone()));
    let selection = edit(text, before);
    state.cursor.set_char_range(Some(selection));
    let updated = (selection, text.clone());
    undoer.feed_state(ctx.input(|input| input.time), &updated);
    undoer.add_undo(&updated);
    state.set_undoer(undoer);
    state.store(ctx, id);
    ctx.request_repaint();
}

pub fn underline(ui: &egui::Ui, out: &TextEditOutput, range: Range<usize>, message: &str) {
    let galley = &out.galley;
    let start = galley.layout_from_cursor(CCursor::new(range.start));
    let end = galley.layout_from_cursor(CCursor::new(range.end));
    let Some(row) = galley.rows.get(start.row) else {
        return;
    };
    let x = out.galley_pos.x + row.pos.x;
    let left = x + row.x_offset(start.column);
    let right = if range.is_empty() || start.row != end.row {
        out.galley_pos.x + row.rect().right()
    } else {
        x + row.x_offset(end.column)
    };
    let y = out.galley_pos.y + row.rect().bottom() - 1.;
    let right = right.max(left + 7.);
    let ink = crate::chrome::ink(ui, "error");
    ui.painter().hline(left..=right, y, (1.5, ink));
    ui.painter().vline(
        out.galley_pos.x - 4.,
        y - row.rect().height() + 2. ..=y,
        (2., ink),
    );
    if out.response.hover_pos().is_some_and(|p| {
        p.x >= left && p.x <= right && p.y >= y - row.rect().height() && p.y <= y + 2.
    }) {
        egui::Response::clone(&out.response).on_hover_text(message);
    }
}

pub fn highlight(
    ui: &egui::Ui,
    output: &TextEditOutput,
    matches: &[Match],
    current: Option<usize>,
) {
    if matches.is_empty() {
        return;
    }
    let clip = ui.clip_rect();
    let viewport = |y| {
        output
            .galley
            .cursor_from_pos(egui::vec2(0.0, y - output.galley_pos.y))
            .index
            .0
    };
    let first = matches.partition_point(|found| found.chars.end < viewport(clip.top() - 25.0));
    let visible_end = viewport(clip.bottom() + 25.0);
    let color = crate::chrome::ink(ui, "match");
    for (index, found) in matches
        .iter()
        .enumerate()
        .skip(first)
        .take_while(|(_, found)| found.chars.start <= visible_end)
    {
        let galley = &output.galley;
        let start = galley.layout_from_cursor(CCursor {
            index: found.chars.start.into(),
            prefer_next_row: true,
        });
        let end = galley.layout_from_cursor(CCursor::new(found.chars.end));
        let active = current == Some(index);
        for (index, row) in galley
            .rows
            .iter()
            .enumerate()
            .take(end.row + 1)
            .skip(start.row)
        {
            let left = if index == start.row {
                row.pos.x + row.x_offset(start.column)
            } else {
                row.rect().left()
            };
            let right = if index == end.row {
                row.pos.x + row.x_offset(end.column)
            } else {
                row.rect().right()
            };
            let rect = egui::Rect::from_min_max(
                egui::pos2(left, row.rect().top()),
                egui::pos2(right.max(left + 1.0), row.rect().bottom()),
            )
            .translate(output.galley_pos.to_vec2());
            if !clip.intersects(rect) {
                continue;
            }
            if active {
                ui.painter()
                    .rect_filled(rect, 2.0, color.gamma_multiply(0.20));
            }
            ui.painter().rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(if active { 1.6_f32 } else { 1.0 }, color),
                egui::StrokeKind::Inside,
            );
        }
    }
}

#[derive(Clone, Copy)]
pub enum Insertion {
    Block(&'static str, &'static str, &'static str),
    Inline(&'static str, &'static str, &'static str),
}

impl Insertion {
    pub fn apply(self, text: &mut String, selection: CCursorRange) -> CCursorRange {
        let byte = insertion_byte(text, selection);
        match self {
            Self::Block(before, placeholder, after) => {
                insert(text, byte, before, placeholder, after, true)
            }
            Self::Inline(before, placeholder, after) => {
                insert(text, byte, before, placeholder, after, false)
            }
        }
    }
}

pub fn insert_note(
    ctx: &egui::Context,
    editor: egui::Id,
    doc: &mut crate::document::Document,
    placement: crate::document::NotePlacement,
) -> Range<usize> {
    let label = crate::footnotes::unused_label(doc);
    let mut at = 0;
    edit_with_undo(ctx, editor, &mut doc.text, |text, selection| {
        text.insert_str(insertion_byte(text, selection), &format!("[^{label}]"));
        text.push_str(block_prefix(text, text.len()));
        text.push_str(&format!("[^{label}]: "));
        doc.settings.notes.set_placement(&label, placement);
        at = text.chars().count();
        CCursorRange::one(CCursor::new(at))
    });
    at..at
}

fn block_prefix(text: &str, at: usize) -> &'static str {
    let preceding = &text[..at];
    if preceding.is_empty() || preceding.ends_with("\n\n") {
        ""
    } else if preceding.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    }
}

fn insertion_byte(text: &str, selection: CCursorRange) -> usize {
    let end = selection.sorted_cursors()[1].index.0;
    text.char_indices()
        .nth(end)
        .map_or(text.len(), |(byte, _)| byte)
}

pub fn insert_element(
    text: &mut String,
    selection: CCursorRange,
    source: &str,
    block: bool,
) -> CCursorRange {
    let byte = insertion_byte(text, selection);
    insert(text, byte, source, "", "", block)
}

fn insert(
    text: &mut String,
    byte: usize,
    before: &str,
    placeholder: &str,
    after: &str,
    block: bool,
) -> CCursorRange {
    let prefix = if block { block_prefix(text, byte) } else { "" };
    let suffix = if block {
        let inserted = [after, placeholder, before]
            .into_iter()
            .find(|part| !part.is_empty())
            .unwrap_or("");
        let after_insert = inserted
            .bytes()
            .rev()
            .take_while(|&byte| byte == b'\n')
            .count();
        let after_caret = text[byte..]
            .bytes()
            .take_while(|&byte| byte == b'\n')
            .count();
        let needed: usize = if byte == text.len() { 1 } else { 2 };
        &"\n\n"[..needed.saturating_sub(after_insert + after_caret)]
    } else {
        ""
    };
    let start = text[..byte].chars().count() + prefix.chars().count() + before.chars().count();
    // A standalone marker leaves the caret after a blank line. Reuse line
    // breaks already following the caret instead of doubling the gap.
    let before = if block && placeholder.is_empty() && after.is_empty() && before.ends_with("\n\n")
    {
        let existing = text[byte..]
            .bytes()
            .take(2)
            .take_while(|&b| b == b'\n')
            .count();
        &before[..before.len() - existing]
    } else {
        before
    };
    text.insert_str(
        byte,
        &format!("{prefix}{before}{placeholder}{after}{suffix}"),
    );
    cursors(start..start + placeholder.chars().count())
}

#[cfg(target_os = "macos")]
pub fn image_destination(path: &std::path::Path, document: Option<&std::path::Path>) -> String {
    use std::fmt::Write;
    let mut destination = String::new();
    let mut relative = std::path::PathBuf::new();
    let path = if let Some(directory) = document.and_then(std::path::Path::parent)
        && let Some((depth, rest)) = directory
            .ancestors()
            .enumerate()
            .find_map(|(depth, parent)| path.strip_prefix(parent).ok().map(|rest| (depth, rest)))
    {
        for _ in 0..depth {
            relative.push("..");
        }
        relative.push(rest);
        &relative
    } else {
        destination.push_str("file://");
        path
    };
    for &byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'.' | b'_' | b'~') {
            destination.push(char::from(byte));
        } else {
            write!(destination, "%{byte:02X}").unwrap();
        }
    }
    destination
}
#[cfg(windows)]
pub fn image_destination(path: &std::path::Path, document: Option<&std::path::Path>) -> String {
    if let Some(base) = document.and_then(|p| url::Url::from_file_path(p).ok())
        && let Ok(target) = url::Url::from_file_path(path)
        && base.path_segments().and_then(|mut s| s.next())
            == target.path_segments().and_then(|mut s| s.next())
        && let Some(relative) = base.make_relative(&target)
    {
        return relative.replace('(', "%28").replace(')', "%29");
    }
    url::Url::from_file_path(path)
        .map(|u| u.to_string().replace('(', "%28").replace(')', "%29"))
        .unwrap_or_default()
}

pub fn line_column(galley: &egui::Galley, cursor: CCursor) -> (usize, usize) {
    let layout = galley.layout_from_cursor(cursor);
    let previous = &galley.rows[..layout.row];
    let line = previous.iter().filter(|row| row.ends_with_newline).count();
    let wrapped = previous
        .iter()
        .rev()
        .take_while(|row| !row.ends_with_newline)
        .map(|row| row.char_count_excluding_newline().0)
        .sum::<usize>();
    (line, wrapped + layout.column.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_reuse_unchanged_paragraphs_on_both_sides_of_a_newline() {
        let ctx = egui::Context::default();
        let _ = crate::desktop::test_frame(&ctx, Default::default(), |ui| {
            let mut wrapped = WrappedText::default();
            let font = egui::FontId::monospace(14.);
            let text = format!("First\n{}\nLast", "Åpen tekst og æøå\n".repeat(1200));
            let before = wrapped.layout(ui, &text, 300., &font);
            let changed = text.replacen("tekst", "🦀\nny tekst", 1);
            let after = wrapped.layout(ui, &changed, 300., &font);
            assert!(Arc::ptr_eq(&before.rows[0].row, &after.rows[0].row));
            assert!(Arc::ptr_eq(
                &before.rows.last().unwrap().row,
                &after.rows.last().unwrap().row
            ));
            let fresh = ui.fonts_mut(|fonts| wrapped_layout(fonts, (*after.job).clone()));
            assert!(after.rows == fresh.rows);
            assert_eq!(after.rect, fresh.rect);
            assert_eq!(after.mesh_bounds, fresh.mesh_bounds);
        });
    }

    #[test]
    fn resizing_back_before_settling_keeps_offscreen_rows_even_for_one_batch() {
        let ctx = egui::Context::default();
        let _ = crate::desktop::test_frame(&ctx, Default::default(), |ui| {
            let mut wrapped = WrappedText::default();
            let font = egui::FontId::monospace(14.);
            let text =
                ["Et avsnitt med nok ord til å bryte ved en smalere bredde."; 500].join("\n");
            let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(240., 400.));
            let original = wrapped.layout(ui, &text, 500., &font);
            let narrow = wrapped.layout_viewport(ui, &text, 240., &font, Some(view));
            assert!(wrapped.reflow_pending());
            assert_ne!(original.rows[0].size, narrow.rows[0].size);
            let last = original.rows.last().unwrap();
            assert!(Arc::ptr_eq(&last.row, &narrow.rows.last().unwrap().row));
            let restored = wrapped.layout_viewport(ui, &text, 500., &font, Some(view));
            assert!(!wrapped.reflow_pending());
            assert!(restored.rows == original.rows);
        });
    }

    #[test]
    fn viewport_reflow_finishes_with_the_same_rows_as_a_full_layout() {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(1.25);
        let _ = crate::desktop::test_frame(&ctx, Default::default(), |ui| {
            let mut wrapped = WrappedText::default();
            let font = egui::FontId::proportional(14.);
            let text = format!(
                "{}Slutt",
                "Før **blå** og 🦀. Åpen tekst og en hel del flere ord med mellomrom.\r\n\n"
                    .repeat(4200)
            );
            let blocks = crate::markdown::parse_shared(&text, None);
            wrapped.markdown(&text, &blocks, &[]);
            let view = egui::Rect::from_min_size(egui::pos2(0., 100.), egui::vec2(360., 600.));
            let first = wrapped.layout(ui, &text, 460., &font);
            let near = wrapped.layout_viewport(ui, &text, 250., &font, Some(view));
            assert!(wrapped.reflow_pending());
            assert_ne!(first.rows[0].row.size, near.rows[0].row.size);
            let fresh = ui.fonts_mut(|fonts| wrapped_layout(fonts, (*near.job).clone()));
            for (row, expected) in near
                .rows
                .iter()
                .zip(&fresh.rows)
                .take_while(|(row, _)| row.pos.y < view.bottom())
            {
                assert!(row == expected);
            }
            let mut last = near;
            for _ in 0..8 {
                if !wrapped.reflow_pending() {
                    break;
                }
                last = wrapped.layout_viewport(ui, &text, 250., &font, Some(view));
            }
            assert!(!wrapped.reflow_pending());
            assert!(last.rows == fresh.rows);
            assert_eq!(last.rect, fresh.rect);
            assert_eq!(last.mesh_bounds, fresh.mesh_bounds);
            assert_eq!(last.num_vertices, fresh.num_vertices);
            assert_eq!(last.num_indices, fresh.num_indices);
            wrapped.layout_viewport(ui, &text, 360., &font, Some(view));
            assert!(wrapped.reflow_pending());
            let edit = format!("ø{text}");
            let full = wrapped.layout_viewport(ui, &edit, 360., &font, Some(view));
            assert!(!wrapped.reflow_pending());
            let cold = ui.fonts_mut(|fonts| wrapped_layout(fonts, (*full.job).clone()));
            assert!(full.rows == cold.rows);
        });
    }

    #[test]
    fn styled_markdown_preserves_text_over_unicode_batch_boundaries() {
        let text = format!("# Æøå\n\n{}\n\n## End", "**Blå** with text. ".repeat(1200));
        let mut wrapped = WrappedText::default();
        let blocks = crate::markdown::parse(&text, None);
        wrapped.markdown(
            &text,
            &blocks,
            &crate::markdown::editor_targets(&text, &blocks),
        );
        let ctx = egui::Context::default();
        let _ = crate::desktop::test_frame(&ctx, Default::default(), |ui| {
            let galley = wrapped.layout(ui, &text, 430., &egui::FontId::monospace(14.));
            assert!(galley.job.sections.len() > 2);
            assert_eq!(galley.text(), text);
            wrapped.release_rows();
            assert!(wrapped.cached.is_none());
            assert!(wrapped.batches.is_empty());
            let restored = wrapped.layout(ui, &text, 430., &egui::FontId::monospace(14.));
            assert_eq!(galley.job.sections, restored.job.sections);
            assert!(galley.rows == restored.rows);
            assert_eq!(
                galley
                    .rows
                    .iter()
                    .map(|r| r.char_count_including_newline().0)
                    .sum::<usize>(),
                text.chars().count()
            );
        });
    }

    #[test]
    fn long_rows_match_uninterrupted_layout_across_utf8_and_newlines() {
        let ctx = egui::Context::default();
        let _ = crate::desktop::test_frame(&ctx, Default::default(), |root| {
            let ctx = &root.ctx().clone();
            ctx.fonts_mut(|fonts| {
                let prefix = "a".repeat(LAYOUT_BYTES - 1);
                for (suffix, width) in [
                    ("🙂 norske ord og tegn. ".repeat(1800), 235.0),
                    ("\n\nØvelse\n".to_owned(), 41.0),
                    ("ø".repeat(500), f32::INFINITY),
                ] {
                    let job = LayoutJob::simple(
                        format!("{prefix}{suffix}"),
                        egui::FontId::monospace(14.0),
                        egui::Color32::WHITE,
                        width,
                    );
                    let reference = fonts.layout_job(job.clone());
                    let actual = layout_in_parts(fonts, job, 0, vec![], &mut vec![], 0.);
                    assert_eq!(actual.rows.len(), reference.rows.len());
                    assert_eq!(actual.num_vertices, reference.num_vertices);
                    assert_eq!(actual.num_indices, reference.num_indices);
                    assert_eq!(actual.mesh_bounds, reference.mesh_bounds);
                    assert_eq!(actual.rect, reference.rect);
                    for (row, expected) in actual.rows.iter().zip(&reference.rows) {
                        // A new shaping run can select a different subpixel
                        // raster for a glyph. Check text and positions directly.
                        assert_eq!(row.text(), expected.text());
                        assert_eq!(row.pos, expected.pos);
                        assert_eq!(row.ends_with_newline, expected.ends_with_newline);
                        assert_eq!(row.size.y, expected.size.y);
                        assert!((row.size.x - expected.size.x).abs() <= 1.);
                        for (a, b) in row.glyphs.iter().zip(&expected.glyphs) {
                            assert_eq!(a.pos.y, b.pos.y);
                            assert!((a.pos.x - b.pos.x).abs() <= 1.);
                            assert_eq!(a.advance_width, b.advance_width);
                        }
                    }
                }
            });
        });
    }

    #[test]
    fn changed_batches_match_full_layout() {
        let ctx = egui::Context::default();
        let _ = crate::desktop::test_frame(&ctx, Default::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let mut layout = WrappedText::default();
                let font = egui::FontId::monospace(14.);
                let mut text = "Åpen tekst 🦀 og korte ord. ".repeat(2100);
                for at in [text.len(), LAYOUT_BYTES * 2, LAYOUT_BYTES + 1, 0] {
                    let previous = layout.layout(ui, &text, 318., &font);
                    text.insert_str(text.floor_char_boundary(at), "ø\n");
                    let edited = layout.layout(ui, &text, 318., &font);
                    let full = WrappedText::default().layout(ui, &text, 318., &font);
                    assert_ne!(previous.text(), edited.text());
                    assert!(edited.rows == full.rows);
                    assert_eq!(edited.rect, full.rect);
                    assert_eq!(edited.mesh_bounds, full.mesh_bounds);
                }
            });
        });
    }
    #[test]
    fn wrapped_layout_reuses_only_the_current_text_style_and_font_atlas() {
        let mut layout = WrappedText::default();
        let font = egui::FontId::monospace(14.0);
        let text = "ord ".repeat(100);
        for scale in [1.0, 1.0, 1.25, 2.0] {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(scale);
            let _ = crate::desktop::test_frame(&ctx, Default::default(), |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    ui.visuals_mut().override_text_color = Some(egui::Color32::WHITE);
                    let previous = layout.cached.as_ref().map(Arc::downgrade);
                    let first = layout.layout(ui, &text, 100.0, &font);
                    let count = ui.fonts(|fonts| fonts.num_galleys_in_cache());
                    assert_eq!(first.pixels_per_point, scale);
                    assert!(previous.is_none_or(|p| p.upgrade().is_none()));
                    assert!(Arc::ptr_eq(&first, &layout.layout(ui, &text, 100.0, &font)));
                    assert_eq!(count, ui.fonts_mut(|fonts| fonts.num_galleys_in_cache()));
                    let wider = layout.layout(ui, &text, 200.0, &font);
                    assert!(wider.rows.len() < first.rows.len());
                    let large = egui::FontId::monospace(22.0);
                    let bigger = layout.layout(ui, &text, 200.0, &large);
                    assert!(bigger.rows.len() > wider.rows.len());
                    ui.visuals_mut().override_text_color = Some(egui::Color32::BLACK);
                    let dark = layout.layout(ui, &text, 200.0, &large);
                    assert_eq!(dark.job.sections[0].format.color, egui::Color32::BLACK);
                    assert_eq!(layout.layout(ui, "", 200.0, &large).text(), "");
                    ui.visuals_mut().override_text_color = Some(egui::Color32::WHITE);
                    layout.layout(ui, &text, 100.0, &font);
                });
            });
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn source_fallback_preserves_wrapping_and_selection_across_scripts() {
        let ctx = egui::Context::default();
        crate::fonts::install_fonts(&ctx);
        let _ = crate::desktop::test_frame(&ctx, Default::default(), |ui| {
            let mut wrapped = WrappedText::default();
            let latin = "Vær og vind";
            let source = "Vær og vind. 船の記録 汉语测试 한국어.\nNeste linje.";
            for font in [
                egui::FontId::monospace(14.),
                egui::FontId::proportional(18.),
            ] {
                let first = wrapped.layout(ui, latin, 300., &font);
                if font.family == egui::FontFamily::Monospace && ctx.current_pass_index() == 0 {
                    ui.fonts(|fonts| assert!(fonts.discovered_fonts().is_empty()));
                }
                for width in [100., 450.] {
                    let galley = wrapped.layout(ui, source, width, &font);
                    ui.fonts_mut(|fonts| {
                        assert!(fonts.has_glyphs(&font, "船の記録汉语测试한국어"));
                    });
                    assert_eq!(galley.text(), source);
                    assert_eq!(galley.rows.len() > 2, width < 200.);
                    let at = |needle: &str| {
                        let offset = source[..source.find(needle).unwrap()].chars().count();
                        let pos = galley.pos_from_cursor(CCursor::new(offset)).center();
                        galley.cursor_from_pos(pos.to_vec2()).index.0
                    };
                    let chars: Vec<_> = source.chars().collect();
                    assert_eq!(
                        chars[at("船")..at(" 한국")].iter().collect::<String>(),
                        "船の記録 汉语测试"
                    );
                    assert_eq!(chars[at("한")], '한');
                }
                let last = wrapped.layout(ui, latin, 300., &font);
                assert_eq!(first.rect, last.rect);
                assert!(first.rows == last.rows);
            }
        });
    }

    #[test]
    fn continuation_rows_keep_source_offsets_and_pointer_positions() {
        let text =
            "Åpen tekst som brytes i flere rader.\nDette er neste linje med mer tekst.\n\nSlutt";
        let ctx = egui::Context::default();
        let mut layout = WrappedText::default();
        let _ = crate::desktop::test_frame(&ctx, Default::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| {
                for width in [112.0, 174.0, 730.0] {
                    let font = egui::FontId::monospace(14.0);
                    let galley = layout.layout(ui, text, width, &font);
                    assert_eq!(galley.text(), text);
                    assert_eq!(galley.rows.len() > 4, width < 200.0);
                    let mut first = true;
                    let mut index = 0;
                    for row in &galley.rows {
                        let inset = if first { 0.0 } else { 12.0 };
                        assert_eq!(row.rect().left(), inset);
                        let at_left =
                            galley.cursor_from_pos(egui::vec2(inset, row.rect().center().y));
                        assert_eq!(at_left.index.0, index);
                        assert_eq!(row.pos.x + row.x_offset(0.into()), inset);
                        index += row.char_count_including_newline().0;
                        first = row.ends_with_newline;
                    }
                    let at = text.split_once('\n').unwrap().0.chars().count() + 34;
                    let paragraph = galley.cursor_begin_of_paragraph(&CCursor::new(at));
                    assert_eq!(at - paragraph.index.0, 33);
                    assert_eq!(index, text.chars().count());
                }
            });
        });
    }

    #[test]
    fn finds_case_insensitive_matches_without_losing_unicode_offsets() {
        let mut find = Find {
            query: "Ærlig".into(),
            ..Find::default()
        };
        let source = "🦀 ærlig\nÆRLIG";
        find.refresh(source, 1);
        assert_eq!(find.matches.len(), 2);
        assert_eq!(find.matches[0].chars, 2..7);
        assert_eq!(&source[find.matches[1].bytes.clone()], "ÆRLIG");
    }

    #[test]
    fn spelling_offsets_use_utf16() {
        let text = "🦀 godt ord";
        let index = utf16_index(text);
        let found = from_utf16(&index, 3, 4).unwrap();
        assert_eq!(&text[found.bytes], "godt");
        assert_eq!(found.chars, 2..6);
    }

    #[test]
    fn insertion_and_undo_preserve_unicode_and_existing_footnotes() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("insert-footnote");
        let original = "🦀 både [^1] og [^from-before]\n\n[^2]: Existing";
        let mut doc = crate::document::Document::from_markdown(original);
        let mut state = TextEditState::default();
        set_selection(&mut state, 2..6);
        state.store(&ctx, id);
        insert_note(&ctx, id, &mut doc, crate::document::NotePlacement::Page);
        let mut text = doc.text;
        assert_eq!(
            text,
            "🦀 både[^n1] [^1] og [^from-before]\n\n[^2]: Existing\n\n[^n1]: "
        );
        let state = TextEditState::load(&ctx, id).unwrap();
        let selection = state.cursor.char_range().unwrap();
        assert_eq!(selection.primary.index.0, text.chars().count());
        let mut undoer = state.undoer();
        let previous = undoer.undo(&(selection, text.clone())).unwrap().clone();
        assert_eq!(previous.1, original);
        assert_eq!(previous.0, cursors(2..6));
        assert_eq!(undoer.redo(&previous).unwrap().1, text);
        text.push_str("Først i teksten.");
        let blocks = crate::markdown::parse(&text, None);
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block.kind, crate::markdown::BlockKind::Footnote(1)))
        );
    }

    #[test]
    fn short_note_names_survive_mixed_placements_reordering_and_reopening() {
        use crate::document::{Document, NotePlacement};
        let ctx = egui::Context::default();
        let editor = egui::Id::unique("mixed-notes");
        let mut doc = Document::from_markdown(
            "<!-- linje:document\n{\"notes\":{\"overrides\":{\"n1\":\"chapter\",\"n8a3f92bc104e\":\"document\"}}}\n-->\n\nØ A B C[^n8a3f92bc104e] D[^kilde].\n\n[^kilde]: Kilde.\n\n[^n8a3f92bc104e]: Original.",
        );
        for (offset, position, text) in [
            (5, NotePlacement::Document, "Bakerst."),
            (3, NotePlacement::Chapter, "Kapittel."),
            (1, NotePlacement::Page, "Fotnote."),
        ] {
            let mut state = TextEditState::default();
            set_selection(&mut state, offset..offset);
            state.store(&ctx, editor);
            insert_note(&ctx, editor, &mut doc, position);
            doc.text.push_str(text);
        }
        let saved = doc.current_source().unwrap();
        let reopened = Document::from_markdown(&saved);
        assert_eq!(reopened.settings.notes, doc.settings.notes);
        assert_eq!(reopened.text, doc.text);
        assert!(
            reopened
                .text
                .starts_with("Ø[^n4] A[^n3] B[^n2] C[^n8a3f92bc104e] D[^kilde].")
        );
        let blocks = crate::markdown::parse(&reopened.text, None);
        let content = crate::markdown::EditorContent::from_blocks(&blocks);
        assert_eq!(content.notes.len(), 5);
        let notes = &reopened.settings.notes;
        assert_eq!(notes.placement_for("n1"), NotePlacement::Chapter);
        for (name, position, text) in [
            ("n4", NotePlacement::Page, "Fotnote."),
            ("n3", NotePlacement::Chapter, "Kapittel."),
            ("n2", NotePlacement::Document, "Bakerst."),
            ("n8a3f92bc104e", NotePlacement::Document, "Original."),
            ("kilde", NotePlacement::Page, "Kilde."),
        ] {
            let note = content.notes.iter().find(|note| note.id == name).unwrap();
            assert_eq!(note.preview, text);
            assert_eq!(notes.placement_for(name), position);
        }
    }

    #[test]
    fn table_insertion_is_one_document_edit() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("insert-table");
        let mut state = TextEditState::default();
        set_selection(&mut state, 0..2);
        state.store(&ctx, id);
        let original = "ø🦀 text";
        let mut text = original.to_string();
        let source = crate::sheet::Sheet::blank().markdown();
        edit_with_undo(&ctx, id, &mut text, |text, selection| {
            insert_element(text, selection, &source, true)
        });
        assert_eq!(text, format!("ø🦀\n\n{source}\n\n text"));
        let state = TextEditState::load(&ctx, id).unwrap();
        let mut history = state.undoer();
        let previous = history
            .undo(&(state.cursor.char_range().unwrap(), text.clone()))
            .unwrap()
            .clone();
        assert_eq!(previous.1, original);
        assert_eq!(history.redo(&previous).unwrap().1, text);
    }

    #[test]
    fn markers_reuse_existing_blank_lines_and_land_at_the_next_paragraph() {
        for gap in ["", "\n", "\n\n"] {
            let mut source = format!("Øy{gap}Neste");
            let after = Insertion::Block("<!-- linje:contents -->\n\n", "", "")
                .apply(&mut source, cursors(2..2));
            assert_eq!(source, "Øy\n\n<!-- linje:contents -->\n\nNeste");
            assert_eq!(
                source
                    .chars()
                    .skip(after.primary.index.0)
                    .collect::<String>(),
                "Neste"
            );
        }
    }

    #[test]
    fn block_insertion_preserves_both_sides_of_a_selection() {
        let mut text = "Étt 🦀 valg".to_owned();
        let selection = CCursorRange::two(CCursor::new(5), CCursor::new(0));
        let after = Insertion::Block("- [ ] ", "Task", "").apply(&mut text, selection);
        assert_eq!(text, "Étt 🦀\n\n- [ ] Task\n\n valg");
        let [start, end] = after.sorted_cursors();
        assert_eq!(
            text.chars()
                .skip(start.index.0)
                .take(end.index.0 - start.index.0)
                .collect::<String>(),
            "Task"
        );
    }

    #[test]
    fn local_image_uses_existing_path_resolution() {
        use std::path::{Path, PathBuf};
        let document = if cfg!(windows) {
            Path::new("C:/tmp/report/main.md")
        } else {
            Path::new("/tmp/report/main.md")
        };
        let image = PathBuf::from(if cfg!(windows) {
            "C:/tmp/images/blå #1.png"
        } else {
            "/tmp/images/blå #1.png"
        });
        for path in [Some(document), None] {
            let destination = image_destination(&image, path);
            assert!(destination.ends_with("bl%C3%A5%20%231.png"));
            if path.is_some() {
                assert!(destination.starts_with("../images/"));
            }
            let source = format!("![Image]({destination})");
            let blocks = crate::markdown::parse(&source, path);
            assert!(matches!(
                &blocks[0].spans[0].image,
                Some(crate::markdown::ImageSource::Local(resolved)) if *resolved == image
            ));
        }
    }
}
