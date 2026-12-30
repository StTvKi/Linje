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
struct Preview {
    source: String,
    texture: Option<egui::TextureHandle>,
    error: Option<String>,
    number: usize,
    count: usize,
    focus: Option<(source::Rect, source::Page, source::Shape)>,
}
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
    tab: usize,
    count: usize,
    edit_part: usize,
    styles: Vec<String>,
}
impl Draft {
    fn new(text: &str, a: Action, target: Option<usize>, caret: usize) -> Result<Self, String> {
        let (seed, line) =
            target.map_or_else(|| seed(text, a, caret, 2), |line| (text.to_owned(), line));
        let base = parts(&seed, line, a)?;
        Ok(Self {
            source: text.to_owned(),
            seed,
            action: a,
            target,
            caret,
            parts: base.clone(),
            base,
            preview: None,
            pending: None,
            tab: match a {
                Action::Shape | Action::Appearance => 2,
                Action::Geometry => 1,
                _ => 0,
            },
            styles: scan(text)
                .filter(|e| e.kind == Kind::Style)
                .filter_map(|e| e.content.split_whitespace().nth(1).map(String::from))
                .collect(),
            count: 2,
            edit_part: 0,
        })
    }
    fn refresh(&mut self, editor: &Editor, ctx: &Context) {
        self.pending = None;
        let result = model::render_with_lines(&self.seed, &self.base, &self.parts, self.action)
            .and_then(|(source, lines)| {
                let page = editor.layout(&source);
                let line = lines[self.edit_part];
                let block = page
                    .blocks
                    .iter()
                    .find(|b| b.frame.line == line || b.group_line == line);
                if block.is_none() && self.action != Action::Defaults {
                    return Err(page.issues.first().map(ToString::to_string).unwrap_or_else(
                        || {
                            tr(
                                "Add content to preview.",
                                "Legg til innhold for å se forhåndsvisningen.",
                            )
                            .into()
                        },
                    ));
                }
                let number = block.map_or(0, |b| b.page);
                let texture = (page.pages > 0).then(|| {
                    ctx.load_texture(
                        "layout-draft",
                        page.preview_page(number, 620),
                        Default::default(),
                    )
                });
                Ok(Preview {
                    focus: block.map(|b| {
                        (
                            if b.group_line == line && b.frame.line != line {
                                b.group_rect
                            } else {
                                b.frame.rect
                            },
                            page.sheet,
                            b.frame.shape,
                        )
                    }),
                    source,
                    texture,
                    number,
                    count: page.pages,
                    error: page.issues.first().map(ToString::to_string),
                })
            });
        self.preview = Some(result.unwrap_or_else(|err| Preview {
            source: String::new(),
            texture: None,
            focus: None,
            number: 0,
            count: 0,
            error: Some(err),
        }));
    }
    fn form(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let previous_part = self.edit_part;
        let a = self.action;
        let group = matches!(a, Action::Layers | Action::Row);
        if group {
            ui.label(if a == Action::Row {
                tr(
                    "Separate boxes side by side",
                    "Selvstendige bokser ved siden av hverandre",
                )
            } else {
                tr(
                    "Overlapping boxes, back to front",
                    "Overlappende bokser, bakerst først",
                )
            });
            if self.target.is_none() {
                let mut count = self.count;
                ui.horizontal(|ui| {
                    ui.label(tr("Boxes", "Bokser"));
                    ui.add(egui::DragValue::new(&mut count).range(2..=8));
                });
                if count != self.count {
                    let (text, line) = seed(&self.source, a, self.caret, count);
                    if let Ok(new) = parts(&text, line, a) {
                        self.seed = text;
                        self.count = count;
                        self.edit_part = self.edit_part.min(count);
                        self.base = new;
                        for p in self.base.iter().skip(self.parts.len()) {
                            self.parts.push(p.clone());
                        }
                        changed = true;
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.edit_part, 0, tr("Group", "Gruppe"));
                for i in 1..self.base.len() {
                    ui.selectable_value(&mut self.edit_part, i, i.to_string());
                }
            });
        }
        if group && self.edit_part > 0 {
            ui.horizontal(|ui| {
                for (delta, label) in [
                    (-1, tr("Move earlier", "Flytt bakover")),
                    (1, tr("Move later", "Flytt fremover")),
                ] {
                    let i = self.edit_part;
                    let j = i.saturating_add_signed(delta);
                    if ui
                        .add_enabled(j > 0 && j < self.base.len(), egui::Button::new(label))
                        .clicked()
                    {
                        // Move complete per-box settings, including unknown local properties.
                        let keys = self.parts[i]
                            .props
                            .keys()
                            .chain(self.parts[j].props.keys())
                            .cloned()
                            .collect::<Vec<_>>();
                        for k in keys {
                            let x = self.parts[i].get(&k).to_owned();
                            let y = self.parts[j].get(&k).to_owned();
                            self.parts[i].props.insert(k.clone(), y);
                            self.parts[j].props.insert(k, x);
                        }
                        let style = std::mem::take(&mut self.parts[i].style);
                        self.parts[i].style = std::mem::replace(&mut self.parts[j].style, style);
                        let story = std::mem::take(&mut self.parts[i].story);
                        self.parts[i].story = std::mem::replace(&mut self.parts[j].story, story);
                        self.edit_part = j;
                        changed = true;
                    }
                }
            });
        }
        let idx = self.edit_part;
        changed |= idx != previous_part;
        let resolved = self
            .preview
            .as_ref()
            .and_then(|p| p.focus)
            .map(|(_, _, s)| s)
            .unwrap_or_default();
        let measured = self
            .preview
            .as_ref()
            .and_then(|p| p.focus)
            .map(|(rect, _, _)| rect);
        let block = &mut self.parts[idx];
        let doc = a == Action::Defaults;
        let fields = if doc {
            vec![
                tr("Page", "Side"),
                tr("Colors", "Farger"),
                tr("PDF metadata", "PDF-metadata"),
            ]
        } else if a == Action::Divider || (group && idx == 0) {
            vec![tr("Layout", "Oppsett")]
        } else {
            vec![
                if a == Action::Shape {
                    tr("Label", "Tekst")
                } else {
                    tr("Content", "Innhold")
                },
                tr("Size & position", "Størrelse og plassering"),
                tr("Appearance", "Utseende"),
            ]
        };
        if self.tab >= fields.len() {
            self.tab = 0;
        }
        ui.horizontal_wrapped(|ui| {
            for (i, label) in fields.iter().enumerate() {
                ui.selectable_value(&mut self.tab, i, *label);
            }
        });
        ui.separator();
        ui.push_id((idx, self.tab), |ui| {
            let original = &self.base[idx];
            let mut field = |ui: &mut Ui, k: &str, name: &str, options: &[&str]| {
                changed |= controls::input(
                    ui,
                    k,
                    name,
                    block.props.entry(k.into()).or_default(),
                    options,
                );
            };
            let widths: &[&str] = if original.group.is_some() {
                &["auto", "25%", "50%", "75%", "100%"]
            } else {
                &["auto"]
            };
            if doc {
                match self.tab {
                    0 => {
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
                        field(ui, "space", tr("Spacing (mm)", "Avstand (mm)"), &[]);
                        field(ui, "gap", tr("Gap (mm)", "Mellomrom (mm)"), &[]);
                    }
                    1 => {
                        field(ui, "ink", tr("Text color", "Tekstfarge"), &[]);
                        field(ui, "fill", tr("Box fill", "Fyllfarge i bokser"), &[]);
                    }
                    _ => {
                        for (k, n) in [
                            ("pdf title", tr("Title", "Tittel")),
                            ("pdf author", tr("Author", "Forfatter")),
                            ("pdf organization", tr("Organization", "Organisasjon")),
                            ("pdf subject", tr("Subject", "Emne")),
                            ("pdf keywords", tr("Keywords", "Nøkkelord")),
                            ("pdf copyright", tr("Copyright", "Opphavsrett")),
                            ("pdf number", tr("Number", "Nummer")),
                            ("pdf revision", tr("Revision", "Revisjon")),
                            ("pdf language", tr("Language", "Språk")),
                        ] {
                            field(ui, k, n, &[]);
                        }
                    }
                }
            } else if group && idx == 0 {
                if a == Action::Row {
                    field(
                        ui,
                        "widths",
                        tr(
                            "Widths in order (mm, % or auto)",
                            "Bredder i rekkefølge (mm, % eller auto)",
                        ),
                        &[],
                    );
                    field(ui, "gap", tr("Gap (mm)", "Mellomrom (mm)"), &[]);
                }
                changed |= controls::geometry(ui, block, original, true, measured);
            } else if a == Action::Divider {
                field(
                    ui,
                    "line style",
                    tr("Line style", "Linjetype"),
                    &["solid", "dashed", "dotted"],
                );
                field(
                    ui,
                    "height",
                    tr("Thickness (mm)", "Tykkelse (mm)"),
                    &["0.25", "0.5", "1", "2"],
                );
                field(
                    ui,
                    "width",
                    if original.group.is_some() {
                        tr("Width (mm or %)", "Bredde (mm eller %)")
                    } else {
                        tr("Width (mm)", "Bredde (mm)")
                    },
                    widths,
                );
                field(ui, "fill", tr("Colour", "Farge"), &[]);
                if !block.nested {
                    field(ui, "space", tr("Spacing (mm)", "Avstand (mm)"), &[]);
                }
            } else if self.tab == 0 {
                if a == Action::Columns || !original.get("columns").is_empty() {
                    ui.weak(tr("One continuous story", "Én sammenhengende tekst"));
                    field(
                        ui,
                        "columns",
                        tr("Columns", "Spalter"),
                        &["1", "2", "3", "4", "5", "6"],
                    );
                    field(ui, "gap", tr("Gap (mm)", "Mellomrom (mm)"), &[]);
                }
                field(
                    ui,
                    "align",
                    tr("Text alignment", "Tekstjustering"),
                    &["left", "center", "right"],
                );
                field(
                    ui,
                    "valign",
                    tr("Vertical alignment", "Loddrett justering"),
                    &["top", "middle", "bottom"],
                );
                changed |= story(ui, &mut block.story);
            } else if self.tab == 1 {
                changed |= controls::geometry(ui, block, original, false, measured);
            } else {
                changed |= controls::shapes(ui, block, resolved);
                let rectangle = match block.get("shape") {
                    "" => resolved == source::Shape::Rectangle,
                    s if s.starts_with('$') => resolved == source::Shape::Rectangle,
                    s => s == "rectangle",
                };
                if !self.styles.is_empty() || !block.style.is_empty() {
                    let none = tr("No style", "Ingen stil");
                    ui.label(tr("Box style", "Boksstil"));
                    egui::ComboBox::from_id_salt("style")
                        .selected_text(if block.style.is_empty() {
                            none
                        } else {
                            &block.style
                        })
                        .show_ui(ui, |ui| {
                            changed |= ui
                                .selectable_value(&mut block.style, String::new(), none)
                                .changed();
                            for name in &self.styles {
                                changed |= ui
                                    .selectable_value(&mut block.style, name.clone(), name)
                                    .changed();
                            }
                        });
                }
                let mut field = |ui: &mut Ui, k: &str, name: &str, options: &[&str]| {
                    changed |= controls::input(
                        ui,
                        k,
                        name,
                        block.props.entry(k.into()).or_default(),
                        options,
                    );
                };
                field(ui, "fill", tr("Fill", "Fyllfarge"), &[]);
                if rectangle {
                    field(
                        ui,
                        "radius",
                        tr("Corner radius (mm)", "Hjørneradius (mm)"),
                        &["0", "1", "2", "4", "8"],
                    );
                }
                field(
                    ui,
                    "rotation",
                    tr("Rotation (°)", "Rotasjon (°)"),
                    actions::ROTATIONS,
                );
                field(ui, "opacity", tr("Opacity", "Dekkevne"), actions::OPACITIES);
                field(ui, "border", tr("Border", "Kantlinje"), &[]);
                field(
                    ui,
                    "border width",
                    tr("Border width (mm)", "Kantbredde (mm)"),
                    actions::THICKNESSES,
                );
                field(
                    ui,
                    "border style",
                    tr("Border style", "Kantlinjetype"),
                    actions::STROKES,
                );
                field(ui, "ink", tr("Text color", "Tekstfarge"), &[]);
                field(
                    ui,
                    "font",
                    tr("Font size (pt)", "Skriftstørrelse (pt)"),
                    &[],
                );
                field(
                    ui,
                    "text rotation",
                    tr("Label rotation (°)", "Tekstrotasjon (°)"),
                    &["upright", "0", "45", "90", "-90", "180"],
                );
            }
        });
        changed
    }
}

fn story(ui: &mut Ui, text: &mut String) -> bool {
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
            .desired_rows(8)
            .desired_width(f32::INFINITY)
            .hint_text(tr("Write here…", "Skriv her…")),
    );
    if ui.data(|d| d.get_temp::<bool>(id.with("focus"))).is_none() {
        r.request_focus();
        ui.data_mut(|d| d.insert_temp(id.with("focus"), true));
    }
    changed || r.changed()
}
impl Editor {
    pub(super) fn open_element(&mut self, action: Action, target: Option<usize>) {
        if self.element.is_some() {
            return;
        }
        let target = if action == Action::Defaults {
            self.defaults_line()
        } else {
            target
        };
        match Draft::new(&self.doc.text, action, target, self.line) {
            Ok(d) => {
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
        let title = match d.action {
            Action::Defaults => tr("Document defaults", "Standardinnstillinger"),
            Action::Shape => tr("Shape", "Figur"),
            Action::Appearance => tr("Box appearance", "Boksens utseende"),
            Action::Geometry => tr("Size & position", "Størrelse og plassering"),
            Action::Columns => tr("Columns", "Spalter"),
            Action::Row => tr("Row", "Rad"),
            Action::Divider => tr("Line", "Linje"),
            Action::Layers => tr("Layers", "Lag"),
            _ => tr("Box", "Boks"),
        };
        let mut cancel = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut apply = false;
        let defaults = d.action == Action::Defaults;

        if d.preview.is_none() || d.pending.is_some_and(|t| std::time::Instant::now() >= t) {
            d.refresh(self, ctx);
        }
        let stale = self.doc.text != d.source;
        let edit = d.target.is_some();

        dialog::editor(ctx, title, dialog::Size::Large, |ui| {
            dialog::editor_title(
                ui,
                title,
                if edit {
                    tr("Edit", "Rediger")
                } else {
                    tr("New", "Ny")
                },
            );
            let mut body = dialog::editor_body(ui);
            let mut h = body.available_height();
            if stale || d.preview.as_ref().is_some_and(|p| p.error.is_some()) {
                h -= body.text_style_height(&egui::TextStyle::Body) + body.spacing().item_spacing.y;
            }
            body.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2((ui.available_width() * 0.51).max(254.), h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(h)
                            .id_salt("fields")
                            .show(ui, |ui| {
                                if d.form(ui) {
                                    let delay = std::time::Duration::from_millis(90);
                                    d.pending = Some(std::time::Instant::now() + delay);
                                    ctx.request_repaint_after(delay);
                                }
                            });
                    },
                );
                if let Some(p) = &d.preview
                    && let Some(t) = &p.texture
                {
                    ui.vertical(|ui| {
                        let (n, total) = (p.number + 1, p.count);
                        ui.weak(tr_format!("Page {n} of {total}", "Side {n} av {total}"));
                        let size = t.resolution_vec2();
                        let response = ui.image((
                            t.id(),
                            size * (ui.available_width() / size.x).min((h - 58.).max(1.) / size.y),
                        ));
                        if let Some((r, sheet, _)) = p.focus {
                            let scale = response.rect.width() / sheet.width as f32;
                            let top = response.rect.min + vec2(r.x as f32, r.y as f32) * scale;
                            let rect = egui::Rect::from_min_size(
                                top,
                                vec2(r.w as f32, r.h as f32) * scale,
                            );
                            ui.painter().rect_stroke(
                                rect.expand(2.),
                                1,
                                (1.5, Color32::from_rgb(59, 136, 210)),
                                StrokeKind::Outside,
                            );
                            let mm = source::MM;
                            ui.weak(format!(
                                "{:.1} × {:.1} mm   ·   X {:.1}   Y {:.1}",
                                r.w / mm,
                                r.h / mm,
                                r.x / mm,
                                r.y / mm
                            ));
                        }
                    });
                }
            });
            let error = if stale {
                Some(tr(
                    "Source changed. Select the element again.",
                    "Kilden er endret. Velg elementet på nytt.",
                ))
            } else {
                d.preview.as_ref().unwrap().error.as_deref()
            };
            if let Some(e) = error {
                body.add(
                    egui::Label::new(RichText::new(e).color(body.visuals().error_fg_color))
                        .truncate(),
                )
                .on_hover_text(e);
            }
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
            });
        });
        if cancel {
            return;
        }
        if apply {
            let next = d.preview.unwrap().source;
            if next != self.doc.text {
                let page = self.layout(&next);
                self.transaction(
                    ctx,
                    next,
                    page,
                    if edit { None } else { Some(d.base[0].line) },
                );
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
