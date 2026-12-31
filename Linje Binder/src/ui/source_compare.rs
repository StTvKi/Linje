use super::*;
use std::ops::Range;

#[derive(Default)]
pub(super) struct SourceCompare {
    comparison: Option<Result<Comparison, String>>,
}

impl SourceCompare {
    pub(super) fn show(&mut self, ui: &mut Ui, sources: [&Source; 2]) {
        // The parent drops this snapshot when either selection or the library changes.
        match self
            .comparison
            .get_or_insert_with(|| Comparison::read(sources))
        {
            Ok(comparison) => comparison.show(ui),
            Err(error) => {
                ui.colored_label(chrome::ink(ui, "error"), error.as_str());
                ui.label(tr(
                    "Refresh the project to compare the saved files again.",
                    "Oppdater prosjektet for å sammenligne de lagrede filene på nytt.",
                ));
            }
        }
    }
}

struct Pair {
    number: [Option<usize>; 2],
    changed: bool,
}

// Shared's native conflict review omits equal lines. Follow its normalization
// and limited lookahead, but retain context and protect a common suffix even
// when a whole chapter was inserted.
fn lines(text: &str) -> Vec<String> {
    text.trim_start_matches('\u{feff}')
        .split('\n')
        .map(|s| s.strip_suffix('\r').unwrap_or(s).to_owned())
        .collect()
}

fn align([left, right]: &[Vec<String>; 2]) -> Vec<Pair> {
    let common = left
        .iter()
        .rev()
        .zip(right.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (end_a, end_b) = (left.len() - common, right.len() - common);
    let (mut i, mut j) = (0, 0);
    let mut pairs = Vec::with_capacity(left.len().max(right.len()));
    let distance = |rest: &[String], target: &str| {
        rest.iter()
            .take(32)
            .position(|s| s == target)
            .unwrap_or(usize::MAX)
    };
    while i < end_a || j < end_b {
        let (a, b) = match (i < end_a, j < end_b) {
            (true, true) if left[i] != right[j] => {
                let skip_a = distance(&left[i..end_a], &right[j]);
                let skip_b = distance(&right[j..end_b], &left[i]);
                (skip_a <= skip_b, skip_b <= skip_a)
            }
            available => available,
        };
        pairs.push(Pair {
            number: [a.then_some(i), b.then_some(j)],
            changed: !a || !b || left[i] != right[j],
        });
        i += usize::from(a);
        j += usize::from(b);
    }
    pairs.extend((0..common).map(|k| Pair {
        number: [Some(i + k), Some(j + k)],
        changed: false,
    }));
    pairs
}

// Keep UTF-8 boundaries and whitespace intact. A very long source line is
// drawn in small pieces, and blank lines still occupy one row.
fn wrap(text: &str, width: f32, mut measure: impl FnMut(char) -> f32) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let (mut start, mut used) = (0, 0.);
    let mut word_break = None;
    for (i, c) in text.char_indices() {
        let advance = measure(c).max(1.);
        if i > start && used + advance > width {
            let (end, consumed) = word_break.take().unwrap_or((i, used));
            rows.push(start..end);
            start = end;
            used -= consumed;
        }
        used += advance;
        if i > start && c.is_whitespace() {
            word_break = Some((i + c.len_utf8(), used));
        }
    }
    rows.push(start..text.len());
    rows
}

struct VisualRow {
    pair: usize,
    slices: [Option<Range<usize>>; 2],
}

struct Comparison {
    files: [Vec<String>; 2],
    pairs: Vec<Pair>,
    layout: Option<(f32, egui::FontId, f32)>,
    rows: Vec<VisualRow>,
    changes: Vec<usize>,
    selected: Option<usize>,
}

impl Comparison {
    fn read([left, right]: [&Source; 2]) -> Result<Self, String> {
        let load = |source: &Source| {
            source
                .verify_project()
                .and_then(|()| source.read())
                .map(|s| lines(&s))
                .map_err(|e| format!("{} · {e}", source.relative.display()))
        };
        let mut files = [load(left)?, load(right)?];
        let pairs = align(&files);
        // Preserve tab/space differences in the comparison itself.
        for text in files.iter_mut().flatten().filter(|s| s.contains('\t')) {
            *text = text.replace('\t', "    ");
        }
        Ok(Self {
            files,
            pairs,
            layout: None,
            rows: vec![],
            changes: vec![],
            selected: None,
        })
    }

    fn reflow(&mut self, ui: &Ui, width: f32, font: &egui::FontId) {
        let key = (width, font.clone(), ui.ctx().pixels_per_point());
        if self.layout.as_ref() == Some(&key) {
            return;
        }
        self.layout = Some(key);
        self.rows.clear();
        self.changes.clear();
        ui.fonts_mut(|fonts| {
            let mut ascii = [0.; 128];
            for (pair, line) in self.pairs.iter().enumerate() {
                if line.changed && (pair == 0 || !self.pairs[pair - 1].changed) {
                    self.changes.push(self.rows.len());
                }
                let [mut a, mut b] = [0, 1].map(|side| {
                    line.number[side]
                        .map(|index| {
                            wrap(&self.files[side][index], width, |c| {
                                if !c.is_ascii() {
                                    return fonts.glyph_width(font, c);
                                }
                                let width = &mut ascii[c as usize];
                                if *width == 0. {
                                    *width = fonts.glyph_width(font, c);
                                }
                                *width
                            })
                        })
                        .unwrap_or_default()
                        .into_iter()
                });
                for _ in 0..a.len().max(b.len()) {
                    self.rows.push(VisualRow {
                        pair,
                        slices: [a.next(), b.next()],
                    });
                }
            }
        });
    }

    fn show(&mut self, ui: &mut Ui) {
        let theme = chrome::theme(ui);
        let font = theme.source_font(14.);
        let height = ui.fonts_mut(|f| f.row_height(&font)).ceil() + 5.;
        let digits = self
            .files
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or_default()
            .to_string()
            .len();
        let gutter = 28. + 8. * digits as f32;
        let space = ui.spacing().item_spacing.x;
        let column = (ui.available_width() - space - ui.spacing().scroll.allocated_width()) / 2.;
        let mut jump = self.layout.is_none().then_some(0.);
        self.reflow(ui, (column - gutter - 12.).floor().max(12.), &font);
        ui.horizontal(|ui| {
            let count = self.changes.len();
            if count == 0 {
                ui.weak(tr("No text differences", "Ingen tekstforskjeller"))
                    .on_hover_text(tr(
                        "Line ending format and the UTF-8 BOM are ignored.",
                        "Linjeskiftformat og UTF-8 BOM ignoreres.",
                    ));
                return;
            }
            let previous = ui.button(tr("Previous", "Forrige")).clicked();
            let next = ui.button(tr("Next", "Neste")).clicked();
            if previous || next {
                let index = if previous {
                    (self.selected.unwrap_or(0) + count - 1) % count
                } else {
                    self.selected.map_or(0, |i| (i + 1) % count)
                };
                self.selected = Some(index);
                jump = Some(self.changes[index].saturating_sub(2) as f32 * height);
            }
            let summary = match self.selected {
                None => tr_format!("Differences · {count}", "Forskjeller · {count}"),
                Some(i) => tr_format!("Difference {} of {count}", "Forskjell {} av {count}", i + 1),
            };
            line(ui, summary);
            if ui.available_width() > 170. {
                ui.weak(tr("≠ Changed    + Only here", "≠ Endret    + Bare her"));
            }
        });

        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("binder-source-pair")
            .auto_shrink([false, false]);
        if let Some(offset) = jump {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let ink = |name| theme.color(name);
        let selected = self.selected.map(|index| self.changes[index]);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            scroll.show_rows(ui, height, self.rows.len(), |ui, range| {
                ui.columns(2, |columns| {
                    for (side, col) in columns.iter_mut().enumerate() {
                        let area = col.max_rect();
                        let painter = col.painter().with_clip_rect(area);
                        painter.rect_filled(area, 0., ink("source"));
                        for i in range.clone() {
                            let row = &self.rows[i];
                            let pair = &self.pairs[row.pair];
                            let (_, rect) = col.allocate_space(vec2(col.available_width(), height));
                            let (Some(n), Some(slice)) = (pair.number[side], &row.slices[side])
                            else {
                                painter.rect_filled(rect, 0., ink("code"));
                                continue;
                            };
                            let (mark, tone) = if pair.number[1 - side].is_none() {
                                ("+", ink("value"))
                            } else if pair.changed {
                                ("≠", ink("reference"))
                            } else {
                                ("", ink("muted"))
                            };
                            if pair.changed {
                                painter.rect_filled(rect, 0., ink("selected"));
                                painter.rect_filled(rect.with_max_x(rect.left() + 3.), 0., tone);
                                if selected == Some(i) {
                                    painter.hline(
                                        rect.x_range(),
                                        rect.top() + 1.,
                                        (2., ink("focus")),
                                    );
                                }
                            }
                            if slice.start == 0 {
                                painter.text(
                                    rect.left_center() + vec2(gutter - 8., 0.),
                                    egui::Align2::RIGHT_CENTER,
                                    format!("{mark} {}", n + 1),
                                    egui::FontId::monospace(12.),
                                    tone,
                                );
                            }
                            painter.text(
                                rect.left_center() + vec2(gutter, 0.),
                                egui::Align2::LEFT_CENTER,
                                &self.files[side][n][slice.clone()],
                                font.clone(),
                                ink("text"),
                            );
                        }
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_saved_lines_without_losing_blank_lines_or_original_numbers() {
        let pairs = align(&[
            lines("\u{feff}A\r\nØ\r\nB\r\nC\r\nX"),
            lines("A\nB\nC\nY\n"),
        ]);
        let edits = pairs
            .iter()
            .filter(|p| p.changed)
            .map(|p| p.number)
            .collect::<Vec<_>>();
        assert_eq!(
            edits,
            [[Some(1), None], [Some(4), Some(3)], [None, Some(4)]]
        );
        assert_eq!(pairs[2].number, [Some(2), Some(1)]);
        assert!(
            align(&[lines("\r\n"), lines("\n")])
                .iter()
                .all(|p| !p.changed)
        );
    }

    #[test]
    fn realigns_after_a_large_insertion_and_handles_unrelated_text() {
        let added = "Nytt\n".repeat(10_000);
        let right = lines(&format!("A\n{added}B\nC"));
        let pairs = align(&[lines("A\nB\nC"), right]);
        assert_eq!(pairs.len(), 10_003);
        assert_eq!(pairs.iter().filter(|p| p.changed).count(), 10_000);
        assert_eq!(pairs[10_001].number, [Some(1), Some(10_001)]);
        let pairs = align(&[lines(&"a\n".repeat(10_000)), lines(&"b\n".repeat(10_000))]);
        assert_eq!(pairs.iter().filter(|p| p.changed).count(), 10_000);
    }

    #[test]
    fn wraps_unicode_at_character_boundaries_and_keeps_empty_rows() {
        let text = "Ø 中文 abc";
        let pieces = wrap(text, 2., |_| 1.);
        assert_eq!(
            pieces.iter().map(|s| &text[s.clone()]).collect::<Vec<_>>(),
            ["Ø ", "中文", " a", "bc"]
        );
        assert_eq!(wrap("", 2., |_| 1.).len(), 1);
        assert_eq!(wrap("two words", 5., |_| 1.), [0..4, 4..9]);
    }

    #[test]
    fn aligns_after_wrapping_and_refuses_stale_files() {
        let folder = crate::tests::Folder::new("Sammenligning");
        folder.put(
            "01.md",
            &format!("# A\n{}\nFelles", "Øst og vest ".repeat(5)),
        );
        folder.put("02.md", "# B\nKort\nFelles");
        let library = folder.scan();
        let sources = [&library.entries[0].source, &library.entries[1].source];
        let mut comparison = Comparison::read(sources).unwrap();
        let ctx = Context::default();
        for theme in [chrome::Theme::HighContrast, chrome::Theme::Office] {
            theme.apply(&ctx);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(400., 300.),
                )),
                ..Default::default()
            };
            let output = desktop::test_frame(&ctx, input, |ui| comparison.show(ui));
            let positions: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Felles" => Some(t.pos),
                    _ => None,
                })
                .collect();
            assert_eq!(positions.len(), 2);
            assert_eq!(positions[0].y, positions[1].y);
            assert!(positions[0].x < positions[1].x);
            assert!(comparison.rows.len() > comparison.pairs.len());
        }
        folder.put("02.md", "# Updated elsewhere");
        assert!(Comparison::read(sources).is_err());
    }
}
