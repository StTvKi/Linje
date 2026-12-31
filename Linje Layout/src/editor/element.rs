//! Local, lossless edits to explicit Layout headers and their Markdown stories.
use super::*;
use ark_desktop::{dialog, tr_format};
use source::{Kind, structure::scan};
use std::collections::BTreeMap;

mod controls;
mod model;
pub(super) use model::image_size;
#[cfg(test)]
use model::render;
use model::{Part, parts, seed};
mod fields;
mod group;
mod preview;

use preview::Preview;
pub(super) struct Draft {
    source: String,
    seed: String,
    action: Action,
    target: Option<usize>,
    caret: usize,
    base: Vec<Part>,
    parts: Vec<Part>,
    preview: Option<Preview>,
    pending: Option<std::time::Instant>,
    typing: dialog::PendingEdit,
    tab: usize,
    edit_part: usize,
    sources: fields::Sources,
    columns: bool,
    adding_member: bool,
    focus_story: bool,
}
impl Draft {
    fn new(text: &str, a: Action, target: Option<usize>, caret: usize) -> Result<Self, String> {
        let (seed, line) =
            target.map_or_else(|| seed(text, a, caret, 2), |line| (text.to_owned(), line));
        let mut base = parts(&seed, line, a)?;
        let mut action = a;
        let mut edit_part = 0;
        // Adding a neighbour is still an insertion, but the existing group
        // determines its widths and inherited values. Keep that context.
        if target.is_none()
            && let Some(kind) = base[0].group
            && let Some(group) = scan(&seed).nth(line - 1).and_then(|r| r.group)
        {
            let parent = if kind == Kind::Row {
                Action::Row
            } else {
                Action::Layers
            };
            if let Ok(group_parts) = parts(&seed, group, parent)
                && let Some(i) = group_parts.iter().position(|p| p.line == line)
            {
                edit_part = i;
                action = parent;
                base = group_parts;
            }
        }
        Ok(Self {
            source: text.to_owned(),
            seed,
            action,
            target,
            caret,
            parts: base.clone(),
            base,
            preview: None,
            pending: None,
            typing: Default::default(),
            tab: match a {
                Action::Shape | Action::Appearance => 2,
                Action::Geometry => 1,
                _ => 0,
            },
            sources: fields::Sources::read(text),
            columns: false,
            focus_story: true,
            edit_part,
            adding_member: edit_part > 0,
        })
    }

    fn line_tool(&self) -> bool {
        self.action == Action::Divider || !self.parts[self.edit_part].get("line style").is_empty()
    }

    // Keep navigation outside the scroll area. Even the last field on a small
    // screen can be edited without losing the current item or the other tabs.
    fn tabs(&mut self, ui: &mut Ui) {
        if self.line_tool() || (self.group() && self.edit_part == 0 && self.tab == 0) {
            return;
        }
        let edges = tr("Border & Accent", "Kant og aksent");
        let text = tr("Text", "Tekst");
        let tabs: &[&str] = if self.action == Action::Defaults {
            &[
                tr("Page", "Side"),
                tr("Colors", "Farger"),
                text,
                edges,
                tr("PDF metadata", "PDF-metadata"),
            ]
        } else if self.group() && self.edit_part == 0 {
            &[tr("Box", "Boks"), text, edges]
        } else {
            &[
                if self.action == Action::Shape {
                    tr("Label", "Tekst")
                } else {
                    tr("Content", "Innhold")
                },
                tr("Size & Position", "Mål og posisjon"),
                tr("Appearance", "Utseende"),
                edges,
            ]
        };
        let shared = self.group() && self.edit_part == 0;
        ui.horizontal_wrapped(|ui| {
            for (i, &title) in tabs.iter().enumerate() {
                let index = i + usize::from(shared);
                if ui.selectable_value(&mut self.tab, index, title).changed() {
                    ui.memory_mut(|m| m.stop_text_input());
                }
            }
        });
        ui.separator();
    }

    fn form(&mut self, ui: &mut Ui) -> bool {
        if self.group() && self.edit_part == 0 {
            return if self.tab == 0 {
                self.group_layout(ui)
            } else {
                self.shared(ui)
            };
        }
        let mut changed = self.group() && self.move_buttons(ui);
        ui.push_id((self.edit_part, self.tab), |ui| {
            changed |= if self.action == Action::Defaults {
                self.document_fields(ui)
            } else if self.line_tool() {
                self.line_fields(ui)
            } else {
                self.box_fields(ui)
            };
        });
        changed
    }

    fn document_fields(&mut self, ui: &mut Ui) -> bool {
        match self.tab {
            1 => return self.surface(ui),
            2 => return self.text_fields(ui),
            3 => return self.edges(ui),
            _ => {}
        }
        let block = &mut self.parts[0];
        let mut changed = false;
        let mut field = |ui: &mut Ui, k: &str, name: &str, options: &[&str]| {
            let default = match k {
                "paper" => source::Page::default().name,
                "mode" => actions::choice("single"),
                "orientation" => tr("As on paper", "Følger papiret"),
                "margin" => "18",
                "space" | "gap" => "6",
                _ => "",
            };
            changed |= controls::field(
                ui,
                k,
                name,
                block.props.entry(k.into()).or_default(),
                options,
                (!default.is_empty()).then_some((default, "")),
            );
        };
        if self.tab == 0 {
            field(
                ui,
                "paper",
                tr("Paper", "Papir"),
                &source::PAPERS.iter().map(|s| s.name).collect::<Vec<_>>(),
            );
            field(
                ui,
                "orientation",
                tr("Orientation", "Retning"),
                &["portrait", "landscape"],
            );
            field(
                ui,
                "mode",
                tr("Page mode", "Sidemodus"),
                &["flow", "single"],
            );
            field(ui, "margin", tr("Margin (mm)", "Marg (mm)"), &[]);
            field(
                ui,
                "space",
                tr("Flow spacing (mm)", "Avstand i flyt (mm)"),
                &[],
            );
            field(
                ui,
                "gap",
                tr(
                    "Row and column gap (mm)",
                    "Mellomrom i rader og spalter (mm)",
                ),
                &[],
            );
            egui::CollapsingHeader::new(tr(
                "Default box size and columns",
                "Standardmål og spalter",
            ))
            .show(ui, |ui| {
                changed |= controls::input(
                    ui,
                    "columns",
                    tr("Columns", "Spalter"),
                    block.props.entry("columns".into()).or_default(),
                    fields::COLUMNS,
                );
                changed |= controls::dimensions(ui, block, false, None);
            });
        } else {
            for (k, n) in [
                ("pdf title", tr("Title", "Tittel")),
                ("pdf author", tr("Author", "Forfatter")),
                ("pdf organization", tr("Organization", "Organisasjon")),
                ("pdf subject", tr("Subject", "Emne")),
                ("pdf keywords", tr("Keywords", "Nøkkelord")),
                ("pdf copyright", tr("Copyright", "Copyright")),
                ("pdf number", tr("Number", "Nummer")),
                ("pdf revision", tr("Revision", "Revisjon")),
                ("pdf language", tr("Language", "Språk")),
            ] {
                field(ui, k, n, &[]);
            }
        }
        changed
    }
}
fn story(ui: &mut Ui, text: &mut String, focus: bool) -> bool {
    let id = ui.make_persistent_id("story");
    let mut changed = false;
    ui.horizontal(|ui| {
        for (name, prefix, suffix) in [
            (tr("Heading", "Overskrift"), "## ", ""),
            (tr("Bold", "Fet"), "**", "**"),
            (tr("Italic", "Kursiv"), "*", "*"),
        ] {
            if ui.button(name).clicked() {
                ark_desktop::writing::edit_with_undo(ui.ctx(), id, text, |s, r| {
                    let [a, b] = r.sorted_cursors();
                    let at = |i| s.char_indices().nth(i).map_or(s.len(), |(p, _)| p);
                    let start = at(a.index.0);
                    let end = at(b.index.0);
                    s.insert_str(end, suffix);
                    s.insert_str(start, prefix);
                    let delta = prefix.len();
                    ark_desktop::writing::cursors(a.index.0 + delta..b.index.0 + delta)
                });
                ui.memory_mut(|m| m.request_focus(id));
                changed = true;
            }
        }
    });
    let r = ui.add(
        egui::TextEdit::multiline(text)
            .id(id)
            .desired_rows(5)
            .desired_width(f32::INFINITY)
            .hint_text(tr("Write here…", "Skriv her…")),
    );
    if focus {
        r.request_focus();
    }
    changed || r.changed()
}
impl Editor {
    pub(super) fn open_element(&mut self, action: Action, target: Option<usize>) {
        if self.element.is_some() {
            return;
        }
        // Layout shortcuts operate on the selected object, including a group
        // header or line. Never start a new box when editing one of those.
        let mut shared = false;
        let mut action = action;
        if matches!(action, Action::Geometry | Action::Appearance)
            && let Some(line) = target
        {
            if let Some(kind @ (Kind::Row | Kind::Layers)) = self
                .outline
                .get(line.saturating_sub(1))
                .map(|item| item.kind)
            {
                shared = action == Action::Appearance;
                action = if kind == Kind::Row {
                    Action::Row
                } else {
                    Action::Layers
                };
            } else if self
                .paper
                .blocks
                .iter()
                .any(|b| b.frame.line == line && b.frame.line_style.is_some())
            {
                action = Action::Divider;
            }
        }
        let target = if action == Action::Defaults {
            self.defaults_line()
        } else {
            target
        };

        // A nested box and its parent share a single draft. Enter on the
        // requested box and section, with the group's other scopes in reach.
        let parent = target
            .filter(|&line| self.explicit(line))
            .and_then(|line| self.outline.get(line - 1)?.group)
            .and_then(|line| match self.outline.get(line - 1)?.kind {
                Kind::Row => Some((line, Action::Row)),
                Kind::Layers => Some((line, Action::Layers)),
                _ => None,
            });
        let draft = if let Some((line, group)) = parent {
            Draft::new(&self.doc.text, group, Some(line), self.line)
                .and_then(|mut d| {
                    if let Some(index) = d.base.iter().position(|p| Some(p.line) == target) {
                        let tab = match action {
                            Action::Shape | Action::Appearance => 2,
                            Action::Geometry => 1,
                            _ => 0,
                        };
                        d.select(index, tab);
                        d.columns = action == Action::Columns;
                        Ok(d)
                    } else {
                        Draft::new(&self.doc.text, action, target, self.line)
                    }
                })
                .or_else(|_| Draft::new(&self.doc.text, action, target, self.line))
        } else {
            Draft::new(&self.doc.text, action, target, self.line)
        };
        match draft {
            Ok(mut d) => {
                if shared {
                    d.select(0, 1);
                }
                self.completion = None;
                self.element = Some(d);
            }
            Err(msg) => {
                self.jump = target;
                self.tool_hint = Some(msg);
            }
        }
    }
    pub(super) fn visual_edit(&mut self, line: usize) {
        let Some(entry) = self.outline.get(line.wrapping_sub(1)) else {
            return;
        };
        let action = match entry.kind {
            Kind::Defaults => Action::Defaults,
            Kind::Row => Action::Row,
            Kind::Layers => Action::Layers,
            Kind::Box => {
                let Some(b) = self.paper.blocks.iter().find(|b| b.frame.line == line) else {
                    self.open_element(Action::Add, Some(line));
                    return;
                };
                if b.frame.image.file.is_some() && self.doc.path.is_some() {
                    self.pictures = Some(pictures::Picker::new(&self.doc.text, line));
                    return;
                }
                if b.frame.line_style.is_some() {
                    Action::Divider
                } else if b.frame.shape != source::Shape::Rectangle {
                    Action::Shape
                } else if b.frame.columns > 1 {
                    Action::Columns
                } else {
                    Action::Add
                }
            }
            _ => return,
        };
        self.open_element(action, Some(line));
    }
    pub(super) fn show_element(&mut self, ctx: &Context) {
        let Some(mut d) = self.element.take() else {
            return;
        };

        let edit = d.target.is_some();
        let defaults = d.action == Action::Defaults;
        let title = match (d.action, edit) {
            (Action::Defaults, _) => tr("Document defaults", "Standardinnstillinger"),
            (Action::Row, false) if d.adding_member => tr("Add to row", "Legg til i rad"),
            (Action::Layers, false) if d.adding_member => tr("Add layer", "Legg til lag"),
            (Action::Row, false) => tr("New row", "Ny rad"),
            (Action::Row, true) => tr("Edit row", "Rediger rad"),
            (Action::Layers, false) => tr("New layer group", "Ny laggruppe"),
            (Action::Layers, true) => tr("Edit layer group", "Rediger laggruppe"),
            (Action::Columns, false) => tr("New text columns", "Nye tekstspalter"),
            (Action::Divider, false) => tr("New line", "Ny linje"),
            (Action::Divider, true) => tr("Edit line", "Rediger linje"),
            (Action::Shape, false) => tr("New shape", "Ny figur"),
            (Action::Shape, true) => tr("Edit shape", "Rediger figur"),
            (_, true) => tr("Edit box", "Rediger boks"),
            _ => tr("New box", "Ny boks"),
        };
        let mut cancel = !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut apply = false;
        if d.preview.is_none() || d.pending.is_some_and(|t| std::time::Instant::now() >= t) {
            d.refresh(self, ctx);
        }
        let stale = self.doc.text != d.source;
        dialog::editor(ctx, title, dialog::Size::Large, |ui| {
            let detail = match d.action {
                Action::Row => tr_format!(
                    "{} boxes · side by side",
                    "{} bokser · side ved side",
                    d.count()
                ),
                Action::Layers => tr_format!(
                    "{} layers · back to front",
                    "{} lag · bakerst først",
                    d.count()
                ),
                Action::Defaults => tr("Entire document", "Hele dokumentet").into(),
                _ if edit => tr_format!("Line {}", "Linje {}", d.base[0].line),
                _ if d.base[0].group.is_some() => {
                    tr("Inside the selected group", "I valgt gruppe").into()
                }
                _ => tr("At the end of the document", "Sist i dokumentet").into(),
            };
            dialog::editor_title(ui, title, &detail);
            if d.group() {
                d.navigation(ui);
            }
            d.tabs(ui);
            let mut body = dialog::editor_body(ui);
            let h = body.available_height();
            let mut selected = None;
            let mut changed = false;
            let w = (body.available_width() * 0.49)
                .max(268.)
                .min(body.available_width() - 100.);
            body.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.;
                ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.;
                    ui.spacing_mut().scroll.floating_allocated_width = 7.;
                    ui.spacing_mut().scroll.dormant_handle_opacity = 0.58;
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_height(h)
                        .id_salt(("fields", d.edit_part, d.tab))
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width());
                            changed = d.form(ui);
                            if changed {
                                let delay = std::time::Duration::from_millis(80);
                                d.pending = Some(std::time::Instant::now() + delay);
                                ctx.request_repaint_after(delay);
                            }
                        });
                });
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.shrink_clip_rect(ui.max_rect());
                        ui.spacing_mut().item_spacing.x = 6.;
                        let p = d.preview.as_ref().unwrap();
                        selected = p.show(ui, &d, stale || d.pending.is_some());
                    },
                );
            });
            if let Some(i) = selected
                && i != d.edit_part
            {
                d.select(i, d.member_tab());
                ui.memory_mut(|m| m.stop_text_input());
                ctx.request_repaint();
            }
            let error = if stale {
                Some(tr(
                    "Source changed. Select the element again.",
                    "Kilden er endret. Velg elementet på nytt.",
                ))
            } else {
                d.preview.as_ref().unwrap().error.as_deref()
            };
            let editing = d.typing.active(ctx, changed);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let valid = error.is_none() && d.pending.is_none();
                let name = if defaults {
                    tr("Apply", "Bruk")
                } else if edit {
                    tr("Update", "Oppdater")
                } else {
                    tr("Insert", "Sett inn")
                };
                apply = ui
                    .add_enabled(valid, ark_desktop::chrome::primary(name))
                    .clicked();
                cancel |= ui.button(tr("Cancel", "Avbryt")).clicked();
                let shown_error = error.filter(|_| stale || !editing && d.pending.is_none());
                let hint = if let Some(e) = shown_error {
                    e
                } else if d.pending.is_some() {
                    tr("Updating preview…", "Oppdaterer forhåndsvisningen…")
                } else if error.is_some() {
                    tr("Editing…", "Redigerer…")
                } else if defaults {
                    tr(
                        "Changes apply throughout the document.",
                        "Endringene gjelder hele dokumentet.",
                    )
                } else if d.group() && d.edit_part > 0 {
                    tr(
                        "Settings here apply only to the selected item.",
                        "Disse innstillingene gjelder bare valgt element.",
                    )
                } else if d.group() {
                    tr(
                        "All edits are applied together.",
                        "Alle endringer tas i bruk samtidig.",
                    )
                } else {
                    tr(
                        "Check the preview before confirming.",
                        "Kontroller forhåndsvisningen før du bekrefter.",
                    )
                };
                dialog::footer_status(ui, hint, shown_error.is_some());
            });
        });
        if cancel {
            return;
        }
        if apply {
            let preview = d.preview.unwrap();
            let next = preview.source;
            if next != self.doc.text {
                let page = self.layout(&next);
                let jump = if !edit || matches!(d.action, Action::Row | Action::Layers) {
                    preview.lines.get(d.edit_part).copied()
                } else {
                    None
                };
                self.transaction(ctx, next, page, jump);
            }
        } else {
            self.element = Some(d);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_touched_fields_change() {
        let s = "\u{feff}Defaults\n  $tone: mint\n\nBox\n  fill: $tone\n  pad: 5\n\n# Blå  \n\nLitt tekst.\n\nEnd Box\n";
        let mut d = Draft::new(s, Action::Add, Some(4), 1).unwrap();
        assert_eq!(render(s, &d.base, &d.parts, d.action).unwrap(), s);
        d.parts[0].props.insert("pad".into(), "8".into());
        assert_eq!(
            render(s, &d.base, &d.parts, d.action).unwrap(),
            s.replace("pad: 5", "pad: 8")
        );
        d.parts[0].story = "Box\n  width: 5".into();
        assert!(render(s, &d.base, &d.parts, d.action).is_err());
    }
    #[test]
    fn draft_groups_preserve_neighbours_and_make_real_pages() {
        for action in [
            Action::Add,
            Action::Row,
            Action::Layers,
            Action::Columns,
            Action::Divider,
        ] {
            let mut d = Draft::new("", action, None, 1).unwrap();
            if action != Action::Divider {
                for p in &mut d.parts {
                    if scan(&d.seed).nth(p.line - 1).unwrap().kind == Kind::Box {
                        p.story = "Første øy\nNeste".into();
                    }
                }
            }
            let s = render(&d.seed, &d.base, &d.parts, action).unwrap();
            let paper = Paper::layout(&s);
            assert!(!paper.blocks.is_empty() && paper.issues.is_empty(), "{s}");
        }
    }
}

#[test]
fn styles_measurements_and_layer_anchors_preserve_other_properties() {
    let text = "Style Card\n  ink: teal\n\nLayers\n  height: 70\n\n  Box\n    anchor: center\n    size: 40, 26\n\n    Æ  \nEnd Layers";
    let mut draft = Draft::new(text, Action::Geometry, Some(7), 7).unwrap();
    let p = &mut draft.parts[0];
    assert_eq!(p.group, Some(Kind::Layers));
    p.style = "Card".into();
    p.props.insert("size".into(), "50, 26".into());
    let result = render(text, &draft.base, &draft.parts, draft.action).unwrap();
    assert_eq!(
        result,
        text.replace("  Box\n", "  Box Card\n")
            .replace("40, 26", "50, 26")
    );
    assert!(Paper::layout(&result).issues.is_empty());
    assert_eq!(
        Paper::layout(&result).blocks[0].frame.ink,
        source::values::swatch("teal")
    );
}

#[test]
fn shape_picker_preserves_natural_proportions_until_height_is_set() {
    let mut draft = Draft::new("", Action::Shape, None, 1).unwrap();
    for &(token, shape) in source::SHAPES {
        draft.parts[0].props.insert("shape".into(), token.into());
        let output = render(&draft.seed, &draft.base, &draft.parts, draft.action).unwrap();
        let paper = Paper::layout(&output);
        assert!(paper.issues.is_empty(), "{token}");
        let f = &paper.blocks[0].frame;
        assert_eq!(shape, f.shape);
        let r = f.shape_rect();
        match shape {
            source::Shape::Ellipse | source::Shape::Arrow => assert!(r.w > r.h * 1.4),
            source::Shape::Circle => assert_eq!(r.w, r.h),
            _ => {}
        }
    }
}

#[test]
fn new_group_preview_follows_each_box_after_earlier_lines_move() {
    let ctx = Context::default();
    let editor = Editor::new(&ctx, None, None);
    for action in [Action::Row, Action::Layers] {
        let mut draft = Draft::new("", action, None, 1).unwrap();
        draft.parts[0].props.insert("pad".into(), "2".into());
        draft.parts[1].story = "One\nTwo\nThree".into();
        draft.parts[1].props.insert("fill".into(), "mint".into());
        draft.parts[2].story = "Siste boks".into();
        draft.edit_part = 2;
        draft.refresh(&editor, &ctx);
        let preview = draft.preview.as_ref().unwrap();
        assert!(preview.error.is_none(), "{:?}", preview.error);
        let paper = editor.layout(&preview.source);
        assert_eq!(paper.blocks.len(), 2);
        let expected = paper.blocks[1].frame.rect;
        let actual = preview.focus.unwrap().0;
        assert_eq!(
            (actual.x, actual.y, actual.w, actual.h),
            (expected.x, expected.y, expected.w, expected.h)
        );
    }
}
