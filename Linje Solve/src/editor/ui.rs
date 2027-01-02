use super::*;
use crate::Action::{CopyResult, Find, FindNext, FindPrevious};
use crate::locale::{pick as tr, tr_format};
use crate::{
    dialog,
    toolbar::{self, Button, Navigation},
};
use ark_desktop::diagnostics::{self, Kind, Row};
use egui::{Align, Key, Modifiers, RichText, vec2};

#[derive(serde::Deserialize)]
struct Guide {
    sections: Vec<GuideSection>,
}
#[derive(serde::Deserialize)]
struct GuideSection {
    title: String,
    examples: Vec<[String; 2]>,
    tip: String,
}
fn guide() -> &'static Guide {
    static GUIDE: std::sync::OnceLock<Guide> = std::sync::OnceLock::new();
    static GUIDE_NB: std::sync::OnceLock<Guide> = std::sync::OnceLock::new();
    let (cache, source) = if crate::locale::bokmal() {
        (&GUIDE_NB, include_str!("../../assets/guide-nb.json"))
    } else {
        (&GUIDE, include_str!("../../assets/guide.json"))
    };
    cache.get_or_init(|| serde_json::from_str(source).expect("valid Linje Solve guide"))
}

fn guide_blocks() -> &'static [crate::markdown::Block] {
    use std::sync::OnceLock;
    static GUIDE: OnceLock<Vec<crate::markdown::Block>> = OnceLock::new();
    static GUIDE_NB: OnceLock<Vec<crate::markdown::Block>> = OnceLock::new();
    let (cache, source) = if crate::locale::bokmal() {
        (&GUIDE_NB, include_str!("../../help/calculations-nb.md"))
    } else {
        (&GUIDE, include_str!("../../help/calculations.md"))
    };
    cache.get_or_init(|| crate::platform::pool(|| crate::markdown::parse(source, None)))
}

fn show_guide(ui: &mut egui::Ui) {
    let ink = |key| chrome::ink(ui, key);
    let accent = ink("accent");
    let muted = ink("muted");
    for item in &guide().sections {
        chrome::section(ui, &item.title);
        ui.add_space(4.);
        egui::Grid::new(&item.title)
            .min_col_width(0.)
            .spacing(vec2(10., 9.))
            .show(ui, |ui| {
                for [input, explanation] in &item.examples {
                    ui.add_sized(
                        [225., 18.],
                        egui::Label::new(RichText::new(input).monospace().size(13.).color(accent))
                            .selectable(true)
                            .halign(Align::Min),
                    );
                    ui.add(egui::Label::new(explanation).wrap());
                    ui.end_row();
                }
            });
        let tip = item
            .tip
            .replace(
                "{alt}",
                if cfg!(windows) {
                    "Alt"
                } else {
                    tr("Option", "Tilvalg")
                },
            )
            .replace(
                "{layout}",
                if cfg!(windows) {
                    "Ctrl+Shift+,"
                } else {
                    "⇧⌘,"
                },
            )
            .replace("{pdf}", if cfg!(windows) { "Ctrl+E" } else { "⌘E" });
        ui.add_space(5.);
        ui.label(RichText::new(tip).size(13.).color(muted));
        ui.add_space(15.);
    }
    chrome::section(ui, tr("Example notebook", "Eksempelnotatbok"));
    ui.add(
        egui::Label::new(RichText::new(include_str!("../../examples/Studio.solve")).monospace())
            .selectable(true),
    );
}

fn group_caption(group: &std::ops::Range<usize>) -> String {
    tr_format!(
        "Items · {} (lines {}–{})",
        "Poster · {} (linje {}–{})",
        group.len(),
        group.start,
        group.end - 1
    )
}

fn error_row(rows: &[Line], i: usize) -> Row<'_> {
    Row {
        line: Some(i + 1),
        message: &rows[i].problem,
    }
}

fn calculation_hint(ui: &mut egui::Ui, row: &Line) {
    ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
        let hint = if let Some(group) = row.dependencies.group.as_ref().filter(|g| !g.is_empty()) {
            RichText::new(group_caption(group))
        } else {
            let message = if cfg!(windows) {
                tr(
                    "Click a result to copy · Alt-click to insert",
                    "Klikk på et resultat for å kopiere · Alt-klikk for å sette inn",
                )
            } else {
                tr(
                    "Click a result to copy · Option-click to insert",
                    "Klikk på et resultat for å kopiere · Tilvalg-klikk for å sette inn",
                )
            };
            RichText::new(message).color(chrome::ink(ui, "muted"))
        };
        ui.add(egui::Label::new(hint.size(12.)).truncate());
    });
}

fn calculation_options(ui: &mut egui::Ui, digits: &mut Option<u32>, formulas: &mut bool) {
    chrome::setting_row(ui, tr("Decimals", "Desimaler"), |ui| {
        let old = *digits;
        let combo = egui::ComboBox::from_id_salt("digits")
            .width(120.)
            .selected_text(digits.map_or(tr("Automatic", "Automatisk").into(), |n| n.to_string()))
            .show_ui(ui, |ui| {
                ui.selectable_value(digits, None, tr("Automatic", "Automatisk"));
                for n in 0..=notebook::MAX_DIGITS {
                    ui.selectable_value(digits, Some(n), n.to_string());
                }
            });
        (
            combo.response.on_hover_text(tr(
                "Only the display is rounded. Calculations keep up to 12 decimal places.",
                "Bare visningen avrundes. Beregninger beholder opptil 12 desimaler.",
            )),
            old != *digits,
        )
    });
    ui.checkbox(formulas, tr("Show calculations", "Vis beregninger"));
}
// Only vary formatting. TextEdit's cursor positions must still refer to the original characters.
fn source_layout(
    source: &str,
    rows: &[Line],
    theme: chrome::Theme,
    width: f32,
    size: f32,
) -> egui::text::LayoutJob {
    let midnight = theme == chrome::Theme::Midnight;
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let mut add = |s: &str, key: &str| {
        job.append(
            s,
            0.,
            egui::TextFormat {
                font_id: theme.source_font(size),
                line_height: Some(size + 10.),
                color: theme.color(key),
                ..Default::default()
            },
        );
    };
    for (i, line) in source.split_inclusive('\n').enumerate() {
        let Some(row) = rows.get(i) else {
            add(line, "text");
            continue;
        };
        let note = if row.problem.is_empty() {
            "reference"
        } else {
            "error"
        };
        let mut label = |mut text: &str, key: &str| {
            while let Some(start) = text.find("[^")
                && let Some(end) = text[start..].find(']')
            {
                add(&text[..start], key);
                add(&text[start..=start + end], note);
                text = &text[start + end + 1..];
            }
            add(text, key);
        };
        if !row.calculation() {
            match row.kind {
                "title" | "section" => add(line, "definition"),
                "columns" | "document-columns" => add(line, "directive"),
                "text" if line.trim_start().starts_with("//") && row.label.starts_with('@') => {
                    add(line, "directive")
                }
                "text" if midnight && line.trim_start().starts_with("//") => add(line, "muted"),
                _ => label(line, "text"),
            }
            continue;
        }
        let mut rest = line;
        if let Some(eq) = line.find('=') {
            label(
                &line[..eq],
                if row.kind == "total" {
                    "focus"
                } else if midnight {
                    "definition"
                } else {
                    "text"
                },
            );
            rest = &line[eq..];
        }
        while let Some(c) = rest.chars().next() {
            let (end, key) = if rest.starts_with("[^")
                && let Some(end) = rest.find(']')
            {
                (end + 1, note)
            } else if c.is_alphabetic() || c == '_' {
                let end = rest
                    .find(|ch: char| !ch.is_alphanumeric() && ch != '_')
                    .unwrap_or(rest.len());
                (
                    end,
                    if rest[end..].starts_with('(') {
                        "keyword"
                    } else if crate::editor::units::UNITS.contains(&&rest[..end])
                        || crate::editor::units::CODES.contains(&&rest[..end])
                        || &rest[..end] == "kr"
                    {
                        "property"
                    } else {
                        "reference"
                    },
                )
            } else if midnight {
                let number = |ch: char| ch.is_ascii_digit() || matches!(ch, '.' | ',');
                if number(c) {
                    (rest.len() - rest.trim_start_matches(number).len(), "number")
                } else {
                    (
                        c.len_utf8(),
                        if c.is_whitespace() {
                            "text"
                        } else {
                            "directive"
                        },
                    )
                }
            } else {
                let end = rest
                    .find(|ch: char| ch.is_alphabetic() || matches!(ch, '_' | '['))
                    .unwrap_or(rest.len())
                    .max(c.len_utf8());
                (end, "text")
            };
            add(&rest[..end], key);
            rest = &rest[end..];
        }
    }
    if source.is_empty() {
        add("", "text");
    }
    job
}

fn tool_field(ui: &mut egui::Ui, name: &str, value: &mut String, reserve: f32) {
    let label = ui
        .allocate_ui_with_layout(
            vec2(90., 28.),
            egui::Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(90.);
                ui.label(name)
            },
        )
        .inner;
    let width = (ui.available_width() - reserve).max(80.);
    ui.add_sized(
        [width, 28.],
        egui::TextEdit::singleline(value).margin(egui::Margin::symmetric(7, 5)),
    )
    .labelled_by(label.id);
}

impl Workspace {
    pub(super) fn input(&mut self, ctx: &Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2)) {
            self.act(ctx, Action::Suggestions);
        }
        if !self.find.open
            && !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            if self.suggestions {
                self.suggestions = false;
                ctx.memory_mut(|m| m.request_focus(editor_id()));
            } else {
                self.panel = false;
            }
        }
    }

    fn close_find(&mut self, ctx: &Context) {
        self.find.open = false;
        ctx.memory_mut(|m| m.request_focus(editor_id()));
        ctx.request_repaint();
    }

    pub(super) fn workspace(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        let compact = root.available_width() < crate::sidebar::COMPACT_WIDTH;
        let navigator = self.prefs.outline && !(compact && self.panel);
        toolbar::top_panel(ctx, "tools-top").show(root, |ui| {
            ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                toolbar::tools_button(ui, &mut self.tools_open, &mut self.pdf_only);
                if Button::side_panel(
                    ui,
                    tr("Navigator", "Oversikt"),
                    false,
                    navigator && !self.pdf_only,
                )
                .clicked()
                {
                    self.prefs.outline = self.pdf_only || !navigator;
                    if compact && self.prefs.outline {
                        self.panel = false;
                    }
                    self.pdf_only = false;
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if Button::Layout(self.panel).show(ui).clicked() {
                        self.act(ctx, Action::PageLayout);
                    }
                    ui.separator();
                    if ui
                        .add_enabled_ui(self.nearest_result(ctx).is_some(), |ui| {
                            Button::CopyResult.show(ui)
                        })
                        .inner
                        .clicked()
                    {
                        self.act(ctx, CopyResult);
                    }
                    if Button::Find(self.find.open).show(ui).clicked() {
                        if self.find.open {
                            self.close_find(ctx);
                        } else {
                            self.act(ctx, Find);
                        }
                    }
                    toolbar::views(ui, &mut self.split, &mut self.pdf_only);
                    if self.pdf_only {
                        self.find.open = false;
                    }
                });
            });
        });
        if self.note.example {
            egui::Panel::top("example")
                .frame(toolbar::bar_frame(ctx, 7))
                .show(root, |ui| {
                    ui.horizontal(|ui| {
                        ui.weak(tr("Example notebook", "Eksempelnotatbok"));
                        if chrome::control(
                            ui,
                            true,
                            tr("Start with a blank page", "Start med en tom side"),
                        )
                        .clicked()
                        {
                            self.request = Some(Action::New);
                        }
                        let mut example = !self.prefs.blank;
                        if ui
                            .checkbox(
                                &mut example,
                                tr("Show example at startup", "Vis eksempel ved oppstart"),
                            )
                            .changed()
                        {
                            self.prefs.blank = !example;
                        }
                    });
                });
        }
        if let Some(m) = self.message.clone() {
            egui::Panel::top("message").show(root, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Dismiss", "Lukk")).clicked() {
                        self.message = None;
                    }
                    ui.colored_label(ui.visuals().warn_fg_color, m);
                });
            });
        }
        let mut jump = None;
        toolbar::status_panel(ctx, "status").show(root, |ui| {
            if self.watch.changed || self.autosave.recovery_failed() {
                ui.horizontal(|ui| {
                    self.autosave.recovery_warning(ui);
                    if !self.watch.changed {
                        return;
                    }
                    if ui.button(self.watch.conflict_label()).clicked()
                        && let Err(error) = self.resolve_file_change(ctx)
                    {
                        self.message = Some(error.to_string());
                    }
                    if ui.button(tr("Save As…", "Lagre som…")).clicked() {
                        self.request = Some(Action::SaveAs);
                    }
                });
            }
            let row = self.current_row(ctx);
            let col = Self::caret(ctx).saturating_sub(self.rows[row].source_start) + 1;
            let count = self.summary.calculations;
            let unit = if count == 1 {
                tr("calculation", "beregning")
            } else {
                tr("calculations", "beregninger")
            };
            toolbar::status(
                ui,
                &mut self.view.zoom,
                self.split,
                &mut self.scroll_sync,
                (
                    &mut self.prefs.auto_save,
                    &self.autosave,
                    &self.note,
                    &self.watch,
                ),
                !self.summary.errors.is_empty(),
                |ui| {
                    toolbar::counts(ui, Some(format!("{count} {unit}")), (row + 1, col));
                    if let Some(&i) = self.summary.errors.first() {
                        if self.errors.status(
                            ui,
                            Kind::Errors,
                            self.summary.errors.len(),
                            error_row(&self.rows, i),
                        ) {
                            jump = Some(i);
                        }
                    } else if self.summary.calculations > 0 && ui.available_width() >= 120. {
                        calculation_hint(ui, &self.rows[row]);
                    }
                },
            );
        });
        if self.errors.open {
            let rows = self
                .summary
                .errors
                .iter()
                .map(|&i| error_row(&self.rows, i))
                .collect::<Vec<_>>();
            let title = self.note.title();
            match self
                .errors
                .show(root, Kind::Errors, self.revision, &title, Some(&rows))
            {
                Some(diagnostics::Action::Jump(i)) => jump = Some(self.summary.errors[i]),
                Some(diagnostics::Action::Save(report)) => self.errors.save(
                    ctx,
                    Kind::Errors,
                    &title,
                    self.note
                        .path
                        .as_ref()
                        .and_then(|p| p.parent())
                        .map(PathBuf::from),
                    self.note.path.iter().cloned().collect(),
                    report,
                ),
                None => (),
            }
        }
        if let Some(i) = jump {
            self.pdf_only = false;
            self.select_line(ctx, i);
            ctx.request_repaint();
        }
        if self.panel {
            let layout = &mut self.note.layout;
            let old = layout.clone();
            let empty = crate::paper::MarginWarnings::default();
            let warnings = self.preview.as_ref().map_or(&empty, |p| &p.paper.warnings);
            self.layout_panel.empty_source = self.note.text.trim().is_empty();
            let (change, export) = crate::page_layout::show_panel(
                root,
                &mut layout.page,
                warnings,
                &mut self.layout_panel,
                true,
                |ui| {
                    calculation_options(ui, &mut layout.digits, &mut layout.formulas);
                    if ui
                        .button(tr(
                            "Defaults for new notebooks…",
                            "Standarder for nye notatbøker…",
                        ))
                        .clicked()
                    {
                        self.dialog = Some(Dialog::NotebookDefaults);
                    }
                },
            );
            if *layout != old {
                self.scroll_sync
                    .layout_changed(change.unwrap_or(crate::page_layout::Change::Layout));
                if old.digits != layout.digits {
                    self.changed(ctx);
                } else {
                    self.layout_changed(ctx);
                }
            }
            if let Some(action) = export {
                self.request = Some(action);
            }
        }
        if self.pdf_only {
            crate::preview::full_page(root, |ui| self.page(ui));
            if let Some(d) = self.dialog {
                self.show_dialog(ctx, d);
            }
            return;
        }
        let navigator = self.prefs.outline && !(compact && self.panel);
        if self.tools_open
            && let Some(t) = tools::rail(root, self.active_tools(ctx), navigator)
        {
            match t {
                Tool::Columns => {
                    self.local = false;
                    self.headings = self.column_names(ctx);
                    self.local = true;
                    self.other_names = self.column_names(ctx);
                    self.reset_names = [false; 2];
                    self.local = self
                        .table_start(ctx)
                        .is_some_and(|i| i > 0 && self.rows[i - 1].kind == "columns");
                    if self.local {
                        std::mem::swap(&mut self.headings, &mut self.other_names);
                    }
                    self.dialog = Some(Dialog::Columns);
                }
                Tool::Function(_) | Tool::Footnote | Tool::Chart(_) => self.begin_visual(ctx, t),
                Tool::Convert => self.begin_visual(ctx, t),
                _ => self.insert(ctx, t, ""),
            }
        }
        if navigator {
            self.navigator(root);
        }
        if self.split {
            crate::preview::split_panel(root, navigator, |ui| self.page(ui));
        } else {
            self.view.clear();
        }
        crate::preview::editor_panel(
            root,
            self,
            |editor, ui| {
                if editor.find.open {
                    editor.find_bar(ui);
                } else if editor.suggestions
                    && editor.dialog.is_none()
                    && ark_desktop::assist::show(ui, editor_id(), &mut editor.note.text, |s| {
                        suggest(s, &editor.rows)
                    })
                {
                    editor.changed(ui.ctx());
                }
            },
            Self::editor,
        );
        if let Some(d) = self.dialog {
            self.show_dialog(ctx, d);
        }
    }
    fn page(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        if self.note.text.trim().is_empty() && !self.note.layout.page.title_page.enabled {
            if let Some(path) = self.recent.show(
                ui,
                self.note.path.is_none() && !self.note.dirty() && self.dialog.is_none(),
            ) && let Err(error) = self.replace(ctx, Some(&path), false)
            {
                self.message = Some(error.to_string());
            }
            return;
        }
        if let Some(at) = self.render {
            if at <= Instant::now() {
                self.compose();
            } else {
                ctx.request_repaint_after(at.saturating_duration_since(Instant::now()));
            }
        }
        if let Some(p) = &self.preview {
            let current = self.render.is_none();
            self.view.show(
                ui,
                &p.paper,
                &mut self.scroll_sync,
                self.dialog.is_none(),
                current,
            );
        } else {
            ui.centered_and_justified(|ui| {
                ui.label(tr("Preparing preview…", "Klargjør forhåndsvisning…"))
            });
        }
    }
    fn find_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let (nav, replace) = toolbar::find_bar(
            ui,
            &mut self.find,
            editor_id(),
            &self.note.text,
            self.revision,
            self.dialog.is_none(),
        );
        if let Some(all) = replace {
            self.replace_hit(&ctx, all);
        }
        match nav {
            Some(Navigation::Previous) => self.act(&ctx, FindPrevious),
            Some(Navigation::Next) => self.act(&ctx, FindNext),
            Some(Navigation::Done) => self.close_find(&ctx),
            None => {}
        }
    }
    fn replace_hit(&mut self, ctx: &Context, all: bool) {
        if let Some(edit) =
            self.find
                .replace_matches(ctx, editor_id(), &mut self.note.text, self.revision, all)
        {
            self.pending_rename = None;
            self.changed(ctx);
            let range = self.find.after_replace(edit, all);
            self.select(ctx, range);
        }
    }
    fn editor(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut chart = None;
        let mut action = None;
        let target = self.scroll_sync.editor_target(ui, editor_id());
        let area = self
            .scroll_sync
            .editor_area(ui, "source-scroll")
            .auto_shrink([false, false]);
        let scroll = area.show_viewport(ui, |ui, viewport| {
            let width = ui.available_width();
            let result_width = (width * 0.30).clamp(108., 204.).min(width * 0.43);
            let size = self.prefs.editor_size.clamp(11, 22) as f32;
            let theme = chrome::theme(ui);
            let font = theme.source_font(size);
            let margin = crate::preview::text_margin(
                ui,
                &font,
                self.prefs.line_numbers.then_some(self.rows.len()),
            );
            let left = ui.cursor().left();
            let edge = left + width;
            let split = edge - result_width;
            let height = ui.available_height();
            let rename = self.prepare_reference_edit(&ctx);
            let output = egui::TextEdit::multiline(&mut self.note.text)
                .id(editor_id())
                .hint_text(tr("Try Hours = 7.5", "Prøv Timer = 7,5"))
                .frame(egui::Frame::NONE.inner_margin(margin))
                .font(font)
                .layouter(&mut |ui, text, width| {
                    let text = text.as_str();
                    self.history.source(ui.ctx(), text);
                    let job = source_layout(text, &self.rows, theme, width, size);
                    ui.fonts_mut(|fonts| fonts.layout_job(job))
                })
                .desired_width((width - result_width - margin.sum().x - 12.).max(32.))
                .desired_rows(1)
                .min_size(vec2(width - result_width - 12., height))
                .show(ui);
            if self.prefs.line_numbers {
                crate::paint_line_numbers(ui, &output);
            }
            if output.response.changed()
                && let Some(edit) = rename
            {
                self.finish_reference_edit(edit);
            }
            self.history
                .selection(&ctx, editor_id(), output.response.changed());
            if output.response.changed() {
                self.changed(&ctx);
            }
            if self.find.open {
                writing::highlight(ui, &output, &self.find.matches, self.find.current);
            }
            for &index in &self.summary.errors {
                let row = &self.rows[index];
                writing::underline(
                    ui,
                    &output,
                    row.source_start..row.source_start,
                    &row.problem,
                );
            }
            let reveal = self.reveal.take();
            let handled = self
                .scroll_sync
                .editor_response(ui, &output, viewport, target, reveal);
            if let Some(pos) = reveal {
                let rect = output
                    .galley
                    .pos_from_cursor(egui::text::CCursor::new(pos))
                    .translate(output.galley_pos.to_vec2());
                ui.scroll_to_rect(rect, None);
            }
            let mut index = 0;
            let mut first = true;
            for row in &output.galley.rows {
                if row.rect().top() + output.galley_pos.y > ui.clip_rect().bottom() {
                    break;
                }
                if first
                    && let Some(r) = self.rows.get(index)
                    && (!r.result.is_empty() || !r.problem.is_empty())
                {
                    let y = output.galley_pos.y + row.rect().center().y;
                    let rect = egui::Rect::from_min_max(
                        egui::pos2(split + 2., y - row.rect().height() / 2.),
                        egui::pos2(edge, y + row.rect().height() / 2.),
                    );
                    if ui.is_rect_visible(rect) {
                        let error = !r.problem.is_empty();
                        let response = ui.interact(
                            rect,
                            ui.make_persistent_id(("answer", index)),
                            egui::Sense::click(),
                        );
                        let color = theme.color(if error {
                            "error"
                        } else if r.kind == "total" {
                            "focus"
                        } else {
                            "value"
                        });
                        let background = rect.shrink2(vec2(0., 1.5));
                        if r.kind == "total" || response.hovered() {
                            let fill = if response.hovered() {
                                ui.visuals().widgets.hovered.bg_fill
                            } else {
                                ui.visuals().selection.bg_fill
                            };
                            ui.painter().rect_filled(background, 4, fill);
                        } else {
                            ui.painter().vline(
                                split,
                                background.y_range(),
                                ui.visuals().window_stroke,
                            );
                        }
                        let value = if error {
                            tr("Check line", "Sjekk linje")
                        } else {
                            &r.result
                        };
                        let font = egui::FontId::monospace(size);
                        let mut galley = ui.painter().layout_no_wrap(value.into(), font, color);
                        if galley.size().x > rect.width() - 10. {
                            let scale = (rect.width() - 10.) / galley.size().x;
                            galley = ui.painter().layout_no_wrap(
                                value.into(),
                                egui::FontId::monospace((size * scale).max(10.)),
                                color,
                            );
                        }
                        ui.painter().with_clip_rect(rect).galley(
                            egui::pos2(edge - 5. - galley.size().x, y - galley.size().y / 2.),
                            galley,
                            color,
                        );
                        if response.clicked() {
                            if error {
                                action = Some((index, None));
                            } else if ui.input(|i| i.modifiers.alt) {
                                action = Some((
                                    index,
                                    Some(if r.label.is_empty() {
                                        r.result.clone()
                                    } else {
                                        r.label.clone()
                                    }),
                                ));
                            } else {
                                ctx.copy_text(r.result.clone());
                            }
                        }
                        if !error && r.calculation() && !r.label.is_empty() {
                            response.context_menu(|ui| {
                                if ui.button(tr("Copy result", "Kopier resultat")).clicked() {
                                    ctx.copy_text(r.result.clone());
                                    ui.close();
                                }
                                if let Some(labels) = notebook::chart_group(&self.rows, index) {
                                    let n = labels.split(',').count();
                                    for (kind, text) in [
                                        (
                                            "chart",
                                            tr(
                                                "Add bar chart at end",
                                                "Legg til stolpediagram til slutt",
                                            ),
                                        ),
                                        ("line", tr("Add line chart", "Legg til linjediagram")),
                                        (
                                            "grouped",
                                            tr("Add paired bars", "Legg til parvise stolper"),
                                        ),
                                    ] {
                                        if kind != "chart"
                                            && (!(2..=8).contains(&n)
                                                || (kind == "grouped" && !n.is_multiple_of(2)))
                                        {
                                            continue;
                                        }
                                        if ui.button(text).on_hover_text(&labels).clicked() {
                                            chart = Some((kind, labels.clone()));
                                            ui.close();
                                        }
                                    }
                                }
                            });
                        }
                        response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_ui(|ui| {
                                ui.label(if error {
                                    r.problem.clone()
                                } else {
                                    tr_format!(
                                        "Copy {} · {}-click to insert",
                                        "Kopier {} · {}-klikk for å sette inn",
                                        r.result,
                                        if cfg!(windows) {
                                            "Alt"
                                        } else {
                                            tr("Option", "Tilvalg")
                                        }
                                    )
                                });
                                if let Some(group) = &r.dependencies.group {
                                    if !group.is_empty() {
                                        ui.label(group_caption(group));
                                    }
                                    if let Some(previous) =
                                        group.start.checked_sub(2).and_then(|i| self.rows.get(i))
                                    {
                                        let reason = match previous.kind {
                                            "space" => tr("blank line", "tom linje"),
                                            "total" => tr("total", "total"),
                                            "section" | "title" => tr("heading", "overskrift"),
                                            _ => tr("text or separator", "tekst eller skille"),
                                        };
                                        ui.label(tr_format!(
                                            "Group break on line {} · {reason}",
                                            "Gruppeskille på linje {} · {reason}",
                                            group.start - 1
                                        ));
                                    }
                                }
                                if !r.dependencies.lines.is_empty() {
                                    let lines = r
                                        .dependencies
                                        .lines
                                        .iter()
                                        .map(usize::to_string)
                                        .collect::<Vec<_>>()
                                        .join(", ");
                                    ui.label(tr_format!(
                                        "Uses lines {lines}",
                                        "Bruker linje {lines}"
                                    ));
                                }
                            });
                    }
                }
                first = row.ends_with_newline;
                index += usize::from(first);
            }
            (output, viewport.top(), handled)
        });
        self.scroll_sync.editor_scrolled(ui, &scroll);
        if let Some((kind, labels)) = chart {
            self.insert(&ctx, Tool::Chart(kind), &labels);
        }
        if let Some((i, value)) = action {
            if let Some(value) = value {
                self.insert(&ctx, Tool::Reference, &value);
            } else {
                self.select_line(&ctx, i);
            }
        }
    }
    fn settings(&mut self, ctx: &Context) {
        use crate::preferences;
        let action = preferences::document_settings(
            ctx,
            tr("Linje Solve Settings", "Innstillinger for Linje Solve"),
            self.preferences_error.as_deref(),
            |ui| {
                preferences::appearance(ui, &mut self.prefs.theme);
                preferences::document_editor(
                    ui,
                    &mut self.prefs.editor_size,
                    &mut self.prefs.line_numbers,
                );
                let choose = preferences::document_files(
                    ui,
                    &mut self.prefs.auto_save,
                    None,
                    &mut self.prefs.suggested_name,
                    &mut self.prefs.default_folder,
                    "solve",
                );
                let mut example = !self.prefs.blank;
                if ui
                    .checkbox(
                        &mut example,
                        tr("Show example at startup", "Vis eksempel ved oppstart"),
                    )
                    .changed()
                {
                    self.prefs.blank = !example;
                }
                self.prefs.locale.options(ui, true, |_| {});
                preferences::sharing(
                    ui,
                    &mut self.live,
                    crate::PRODUCT,
                    self.note.path.as_deref(),
                );
                choose
            },
        );
        self.finish_settings(ctx, action);
    }

    fn notebook_defaults(&mut self, ctx: &Context) {
        let action = crate::preferences::settings_dialog(
            ctx,
            (
                "notebook-defaults",
                tr(
                    "Defaults for new notebooks",
                    "Standarder for nye notatbøker",
                ),
            ),
            dialog::Size::Small,
            self.preferences_error.as_deref(),
            |ui| {
                dialog::status(
                    ui,
                    tr(
                        "These choices apply to new notebooks. The open notebook stays unchanged.",
                        "Valgene gjelder nye notatbøker. Den åpne notatboken forblir uendret.",
                    ),
                );
                ui.add_space(8.);
                let layout = &mut self.prefs.layout;
                crate::page_layout::style_settings(ui, &mut layout.page, true);
                ui.separator();
                calculation_options(ui, &mut layout.digits, &mut layout.formulas);
                dialog::status(
                    ui,
                    tr(
                        "Decimals affect display and export only.",
                        "Desimaler påvirker bare visning og eksport.",
                    ),
                );
                false
            },
        );
        self.finish_settings(ctx, action);
    }

    fn finish_settings(&mut self, ctx: &Context, action: crate::preferences::SettingsAction) {
        if action.choose_folder
            && let Some(folder) = native::batch_folder()
        {
            self.prefs.default_folder = Some(folder);
        }
        if action.retry {
            self.preferences_changed(ctx);
        }
        if action.close {
            self.dialog = None;
        }
    }

    fn show_dialog(&mut self, ctx: &Context, d: Dialog) {
        match d {
            Dialog::Visual => self.show_visual(ctx),
            Dialog::Columns => self.column_dialog(ctx),
            Dialog::Settings => self.settings(ctx),
            Dialog::NotebookDefaults => self.notebook_defaults(ctx),
            Dialog::Help(page) => {
                let mut selected = page;
                let result = crate::guide::show(
                    ctx,
                    tr("Linje Solve Help", "Hjelp for Linje Solve"),
                    tr("Writing Calculations", "Skrive beregninger"),
                    &mut selected,
                    |_| {},
                    |ui| {
                        if page {
                            dialog::body_frame().show(ui, show_guide);
                        } else {
                            crate::guide::document(ui, guide_blocks());
                        }
                    },
                );
                self.dialog = (!result).then_some(Dialog::Help(selected));
            }
        }
    }
}

impl Workspace {
    fn table_start(&self, ctx: &Context) -> Option<usize> {
        let mut i = self.current_row(ctx);
        if self.rows.get(i)?.columns.is_some() {
            i += 1;
        }
        if !self.rows.get(i)?.calculation() {
            return None;
        }
        while i > 0 && self.rows[i - 1].calculation() {
            i -= 1;
        }
        Some(i)
    }
    fn column_names(&self, ctx: &Context) -> notebook::Fields {
        if self.local
            && let Some(start) = self.table_start(ctx)
            && start > 0
            && let Some(names) = &self.rows[start - 1].columns
        {
            return names.clone();
        }
        notebook::columns(&self.rows, &self.note.layout)
    }
    fn set_columns(&mut self, ctx: &Context, reset: bool) {
        let names = (!reset).then(|| self.headings.clone());
        if self.local {
            let Some(start) = self.table_start(ctx) else {
                return;
            };
            let i = if start > 0 && self.rows[start - 1].kind == "columns" {
                start - 1
            } else {
                start
            };
            writing::edit_with_undo(ctx, editor_id(), &mut self.note.text, |text, _| {
                let at = |n| text.split('\n').take(n).map(|s| s.len() + 1).sum::<usize>();
                let range = at(i)..at(start);
                let tag = names.map_or_else(String::new, |v| {
                    format!(
                        "{}{}\n",
                        notebook::COLUMN_TAG,
                        serde_json::to_string(&v).unwrap()
                    )
                });
                let pos = text[..range.start].chars().count() + tag.chars().count();
                text.replace_range(range, &tag);
                writing::cursors(pos..pos)
            });
            self.changed(ctx);
        } else if let Some(row) = self.rows.iter().find(|r| r.kind == "document-columns") {
            let start = row.source_start;
            writing::edit_with_undo(ctx, editor_id(), &mut self.note.text, |text, _| {
                let at = text
                    .char_indices()
                    .nth(start)
                    .map_or(text.len(), |(i, _)| i);
                let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
                let tag = names.map_or_else(String::new, |v| {
                    format!(
                        "// @document-columns {}",
                        serde_json::to_string(&v).unwrap()
                    )
                });
                text.replace_range(at..end, &tag);
                writing::cursors(start..start)
            });
            self.changed(ctx);
        } else {
            self.note.layout.columns = names;
            self.layout_changed(ctx);
        }
    }
    fn column_dialog(&mut self, ctx: &Context) {
        let title = tr("Column Names", "Kolonnenavn");
        let mut close = !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        dialog::editor(ctx, title, dialog::Size::Small, |ui| {
            dialog::editor_title(ui, title, "");
            ui.add_space(8.);
            let mut body = dialog::editor_body(ui);
            egui::ScrollArea::vertical().show(&mut body, |ui| {
                let old = self.local;
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.local, false, tr("Document", "Dokument"));
                    ui.add_enabled_ui(self.table_start(ctx).is_some(), |ui| {
                        ui.selectable_value(
                            &mut self.local,
                            true,
                            tr("This table", "Denne tabellen"),
                        );
                    });
                });
                if old != self.local {
                    std::mem::swap(&mut self.headings, &mut self.other_names);
                }
                ui.add_space(8.);
                for (name, value) in notebook::default_columns().iter().zip(&mut self.headings) {
                    let before = value.clone();
                    ui.horizontal(|ui| tool_field(ui, name, value, 0.));
                    if *value != before {
                        self.reset_names[self.local as usize] = false;
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .button(if self.local {
                        tr("Use document names", "Bruk navn fra dokumentet")
                    } else {
                        tr("Reset names", "Tilbakestill navn")
                    })
                    .clicked()
                {
                    self.reset_names[self.local as usize] = true;
                    self.headings = if self.local {
                        notebook::columns(&self.rows, &self.note.layout)
                    } else {
                        notebook::default_columns()
                    };
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(chrome::primary(tr("Apply", "Bruk"))).clicked() {
                        {
                            let reset = self.reset_names[self.local as usize];
                            if reset || self.headings != self.column_names(ctx) {
                                self.set_columns(ctx, reset);
                            }
                        }
                        close = true;
                    }
                    if ui.button(tr("Cancel", "Avbryt")).clicked() {
                        close = true;
                    }
                });
            });
        });
        if close {
            self.dialog = None;
            ctx.memory_mut(|m| m.request_focus(editor_id()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_examples_recalculate_in_both_languages() {
        for (guide, hours) in [
            (include_str!("../../help/calculations.md"), "7.5"),
            (include_str!("../../help/calculations-nb.md"), "7,5"),
        ] {
            let example = guide
                .split_once("```text\n")
                .unwrap()
                .1
                .split_once("\n```")
                .unwrap()
                .0;
            for (source, total) in [
                (example.to_owned(), "9 250,00 kr"),
                (example.replacen(hours, "8", 1), "9 762,50 kr"),
            ] {
                let rows = notebook::calculate(&source, Some(2));
                assert!(rows.iter().all(|r| r.problem.is_empty()));
                assert_eq!(rows.last().unwrap().result, total);
                assert!(guide.contains(total));
            }
        }
    }

    #[test]
    fn starts_with_an_empty_calculator() {
        let app = Workspace::new(None);
        assert!(app.note.text.is_empty() && !app.dirty());
        assert_eq!(app.note.layout.digits, Some(2));
    }

    #[test]
    fn source_colors_separate_instructions_formulas_and_prose() {
        let text = "# Pris\nVanlig tekst\n// @columns [\"A\",\"B\",\"C\"]\nA = 2 kr\nB = A * 3\n! Sum = sum()\n// @chart A, B";
        let rows = notebook::calculate(text, None);
        for theme in chrome::Theme::ALL
            .into_iter()
            .filter(|t| *t != chrome::Theme::System)
        {
            let job = source_layout(text, &rows, theme, 200., 14.);
            assert_eq!(job.text, text);
            assert!(
                job.sections
                    .iter()
                    .all(|s| s.format.font_id == theme.source_font(14.))
            );
            let mut fragments = vec![
                ("# Pris", "definition"),
                ("Vanlig tekst", "text"),
                ("// @columns", "directive"),
                ("kr", "property"),
                ("sum", "keyword"),
                ("// @chart A, B", "directive"),
            ];
            if theme == chrome::Theme::Midnight {
                fragments.extend([
                    ("A =", "definition"),
                    ("2", "number"),
                    ("*", "directive"),
                    ("A *", "reference"),
                ]);
            }
            for (fragment, key) in fragments {
                let at = text.find(fragment).unwrap();
                let section = job
                    .sections
                    .iter()
                    .find(|s| s.byte_range.contains(&at.into()))
                    .unwrap();
                assert_eq!(section.format.color, theme.color(key), "{fragment}");
            }
        }
    }

    #[test]
    fn highlighting_keeps_source_offsets() {
        for text in [
            "",
            "# Pris\n\n! Fläche = 3 m × 4 m[^1]\n[^1]: Æøå\n",
            "2 + [ + π + _x",
            "😀\n2 + 3\n\n",
        ] {
            let rows = notebook::calculate(text, None);
            assert_eq!(
                source_layout(text, &rows, chrome::Theme::Dark, 300., 14.).text,
                text
            );
        }
    }
    #[test]
    fn auto_save_preference_and_columns_are_independent_of_the_source() {
        let ctx = Context::default();
        let root = std::env::temp_dir().join(format!("ark-columns-{}", std::process::id()));
        let mut app = Workspace::new(Some(root.clone()));
        app.prefs.auto_save = false;
        app.note.text = "År = 2\nTotal = År * 3".into();
        app.changed(&ctx);
        assert!(app.autosave.pending());
        app.autosave(&ctx).unwrap();
        assert!(root.join("Recovery/draft.json").is_file());
        assert_eq!(app.autosave.label(false, &app.note), "Not saved yet");
        app.prefs.auto_save = true;
        app.select(&ctx, 9..9);
        app.local = true;
        let original = app.note.text.clone();
        app.headings = ["Name", "Steps", "Value"].map(String::from);
        app.set_columns(&ctx, false);
        assert!(app.autosave.pending());
        assert_eq!(app.rows[0].columns.as_ref(), Some(&app.headings));
        app.set_columns(&ctx, true);
        assert_eq!(app.note.text, original);
        assert_eq!(app.rows[1].result, "6,00");
        assert_eq!(
            app.prefs.layout.page.style_id(),
            crate::document::DocumentStyle::Contemporary
        );
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn new_tools_fit_both_themes_and_keep_the_source() {
        for dark in [true, false] {
            let ctx = Context::default();
            let mut app = Workspace::new(None);
            crate::fonts::install_fonts(&ctx);
            chrome::install(&ctx, dark);
            app.prefs.line_numbers = true;
            app.prefs.editor_size = if dark { 22 } else { 11 };
            let source = app.note.text.clone();
            app.headings = ["Material description", "Calculation", "Result"].map(String::from);
            for (dialog, title) in [
                (Dialog::Columns, "Column Names"),
                (Dialog::Visual, "Convert Units"),
            ] {
                if dialog == Dialog::Visual {
                    app.begin_visual(&ctx, Tool::Convert);
                } else {
                    app.dialog = Some(dialog);
                }
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(760., 450.));
                for pass in 0..3 {
                    let output = ark_desktop::desktop::test_frame(
                        &ctx,
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |root| app.workspace(root),
                    );
                    if pass == 2 {
                        let fields = if dialog == Dialog::Columns {
                            &app.headings
                        } else {
                            &app.conversion
                        };
                        let positions = fields.each_ref().map(|value| {
                            output
                                .shapes
                                .iter()
                                .rev()
                                .find_map(|item| {
                                    let egui::Shape::Text(text) = &item.shape else {
                                        return None;
                                    };
                                    let rect =
                                        egui::Rect::from_min_size(text.pos, text.galley.size());
                                    (text.galley.text() == value
                                        && item.clip_rect.contains_rect(rect)
                                        && output.shapes.iter().any(|shape| { matches!(&shape.shape, egui::Shape::Rect(r) if r.rect.contains_rect(rect) && r.rect.width() >= 220. && r.rect.height() < 45.) }))
                                        .then_some(rect.left())
                                })
                                .unwrap_or_else(|| panic!("clipped {value} in {title}"))
                        });
                        assert!(
                            positions.iter().all(|x| (positions[0] - x).abs() < 1.),
                            "{positions:?}"
                        );
                    }
                }
                assert!(
                    screen.contains_rect(
                        ctx.memory(|m| m.area_rect(egui::Id::unique(title)))
                            .unwrap()
                    )
                );
                assert_eq!(source, app.note.text);
            }
        }
    }
    #[test]
    fn suggestions_toggle_from_view_and_f2_and_escape_closes_only_the_row() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        let press = |app: &mut Workspace, key| {
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |root| app.update(root),
            );
        };
        app.pdf_only = true;
        app.act(&ctx, Action::Suggestions);
        assert!(app.suggestions && !app.pdf_only);
        press(&mut app, Key::F2);
        assert!(!app.suggestions);
        press(&mut app, Key::F2);
        assert!(app.suggestions);
        app.panel = true;
        press(&mut app, Key::Escape);
        assert!(!app.suggestions && app.panel);
        assert!(!app.dirty());
    }
    #[test]
    fn replace_all_recalculates_and_one_undo_restores_the_notebook() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        let source = "# Øst\nÅr = 3\nPris = År * 2";
        app.note.text = source.into();
        app.changed(&ctx);
        app.pdf_only = true;
        app.act(&ctx, Action::Replace);
        assert!(app.find.open && app.find.replace && !app.pdf_only);
        app.find.query = "år".into();
        app.find.replacement = "Måneder".into();
        app.find.refresh(&app.note.text, app.revision);
        app.replace_hit(&ctx, true);
        assert_eq!(app.note.text, "# Øst\nMåneder = 3\nPris = Måneder * 2");
        assert_eq!(app.rows[2].result, "6,00");
        assert!(app.find.matches.is_empty());
        let _ = ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Z,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                }],
                ..Default::default()
            },
            |root| app.update(root),
        );
        assert_eq!(app.note.text, source);
        assert_eq!(app.find.matches.len(), 2);
        app.act(&ctx, Action::Find);
        assert!(!app.find.replace);
    }

    #[test]
    fn enter_navigates_in_find_and_inserts_a_newline_in_the_notebook() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        app.note.text = "År = 3\nÅr * 2".into();
        app.changed(&ctx);
        app.act(&ctx, Find);
        let frame = |app: &mut Workspace, events| {
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(990., 720.),
                    )),
                    events,
                    ..Default::default()
                },
                |root| app.update(root),
            );
        };
        let enter = egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![egui::Event::Text("År".into())]);
        assert_eq!(app.find.current, Some(0));
        frame(&mut app, vec![enter.clone()]);
        assert_eq!(app.find.current, Some(1));
        assert_eq!(app.note.text, "År = 3\nÅr * 2");
        app.select(&ctx, 0..0);
        frame(&mut app, vec![enter]);
        assert_eq!(app.note.text, "\nÅr = 3\nÅr * 2");
        assert!(app.find.open);
        assert_eq!(app.summary.calculations, 2);
        assert!(app.summary.errors.is_empty());
    }

    #[test]
    fn idle_frames_settle() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        let mut immediate = 0;
        for i in 0..40 {
            let output = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1180., 790.),
                    )),
                    time: Some(i as f64 / 60.),
                    ..Default::default()
                },
                |root| app.workspace(root),
            );
            if i >= 10
                && output.viewport_output[&egui::ViewportId::ROOT]
                    .repaint_delay
                    .is_zero()
            {
                immediate += 1;
            }
        }
        assert_eq!(immediate, 0);
    }
    #[test]
    fn settings_return_selection_to_the_open_notebook() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        app.replace(&ctx, None, true).unwrap();
        app.select(&ctx, 2..6);
        let frame = |app: &mut Workspace| {
            ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(840., 600.),
                    )),
                    ..Default::default()
                },
                |root| app.update(root),
            )
        };
        frame(&mut app);
        let original = app.note.text.clone();
        app.act(&ctx, Action::Preferences);
        frame(&mut app);
        frame(&mut app);
        app.finish_settings(
            &ctx,
            crate::preferences::SettingsAction {
                close: true,
                ..Default::default()
            },
        );
        frame(&mut app);
        frame(&mut app);
        assert!(ctx.memory(|m| m.has_focus(editor_id())));
        let cursor = TextEditState::load(&ctx, editor_id())
            .unwrap()
            .cursor
            .char_range()
            .unwrap();
        assert_eq!(cursor.sorted_cursors().map(|c| c.index.0), [2, 6]);
        assert_eq!(app.note.text, original);
    }

    #[test]
    fn workspace_preserves_selection_and_calculates() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        app.replace(&ctx, None, true).unwrap();
        app.select(&ctx, 2..6);
        assert!(app.nearest_result(&ctx).is_none());
        for width in [1180., 760.] {
            for panel in [false, true] {
                app.panel = panel;
                let _ = ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(width, 620.),
                        )),
                        ..Default::default()
                    },
                    |root| app.workspace(root),
                );
                let selection = TextEditState::load(&ctx, editor_id())
                    .unwrap()
                    .cursor
                    .char_range()
                    .unwrap()
                    .sorted_cursors();
                assert_eq!(selection.map(|c| c.index.0), [2, 6]);
                assert_eq!(app.rows[13].result, "1 184,33 kr");
            }
        }
    }
}

fn suggest(source: &str, rows: &[Line]) -> ark_desktop::assist::Suggestions {
    use ark_desktop::assist::{Suggestions, function, word};
    let mut out = Suggestions::default();
    let line = source.rsplit('\n').next().unwrap_or_default();
    if line.trim_start().starts_with("//") || line.trim_start().starts_with('#') {
        return out;
    }
    let current = function(line);
    if let Some(hint) = engine::hint(current) {
        out.hint = hint.into();
    }
    let prefix = word(line);
    let number = source.matches('\n').count();
    if prefix.chars().count() >= 2 {
        for (name, hint) in engine::functions()
            .into_iter()
            .chain([("convert", engine::hint("convert").unwrap())])
        {
            out.offer(prefix, &format!("{name}()"), hint);
        }
        for row in rows
            .iter()
            .take(number)
            .rev()
            .filter(|r| r.calculation() && !r.label.is_empty() && r.problem.is_empty())
        {
            out.offer(prefix, &row.label, &row.result);
        }
    }
    if current.eq_ignore_ascii_case("convert") && line.contains(';') && !prefix.is_empty() {
        for unit in units::UNITS {
            out.offer(prefix, unit, engine::hint("convert").unwrap());
        }
    }
    out
}

#[test]
fn offer_preceding_names_functions_and_examples() {
    let rows = notebook::calculate("Timer = 8\nPris = Ti", Some(2));
    assert_eq!(suggest("Timer = 8\nPris = Ti", &rows).options[0].0, "Timer");
    assert_eq!(suggest("=rou", &rows).options[0].0, "round()");
    assert!(!suggest("=round(2; ", &rows).hint.is_empty());
    assert!(suggest("// rou", &rows).options.is_empty());
}
