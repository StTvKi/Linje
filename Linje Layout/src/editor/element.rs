//! Local, lossless edits to explicit Layout headers and their Markdown stories.
use super::*;
use ark_desktop::{dialog, tr_format};
use source::{Kind, structure::scan};
use std::collections::BTreeMap;

mod model;
pub(super) use model::image_size;
use model::{Part, parts, render, seed};
struct Preview {
    source: String,
    texture: Option<egui::TextureHandle>,
    error: Option<String>,
    number: usize,
    count: usize,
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
            tab: 0,
            count: 2,
            edit_part: 0,
        })
    }
    fn refresh(&mut self, editor: &Editor, ctx: &Context) {
        self.pending = None;
        let result =
            render(&self.seed, &self.base, &self.parts, self.action).and_then(|source| {
                let page = editor.layout(&source);
                let line = self.parts[0].line;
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
            number: 0,
            count: 0,
            error: Some(err),
        }));
    }
    fn form(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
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
                        let story = std::mem::take(&mut self.parts[i].story);
                        self.parts[i].story = std::mem::replace(&mut self.parts[j].story, story);
                        self.edit_part = j;
                        changed = true;
                    }
                }
            });
        }
        let idx = self.edit_part;
        let block = &mut self.parts[idx];
        let doc = a == Action::Defaults;
        let fields = if doc {
            vec![
                tr("Page", "Side"),
                tr("Typography", "Typografi"),
                tr("PDF metadata", "PDF-metadata"),
            ]
        } else if a == Action::Divider || (group && idx == 0) {
            vec![tr("Layout", "Oppsett")]
        } else {
            vec![
                tr("Content", "Innhold"),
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
                let val = block.props.entry(k.into()).or_default();
                ui.label(name);
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - if options.is_empty() { 40. } else { 78. })
                        .clamp(72., 260.);
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(val)
                                .desired_width(w)
                                .hint_text(tr("Inherit", "Arv")),
                        )
                        .changed();
                    if !options.is_empty() {
                        let menu = egui::ComboBox::from_id_salt(k)
                            .width(26.)
                            .selected_text("")
                            .show_ui(ui, |ui| {
                                for &s in options {
                                    if ui.selectable_label(val == s, s).clicked() {
                                        *val = s.into();
                                        changed = true;
                                        ui.close();
                                    }
                                }
                            });
                        menu.response.on_hover_text(name);
                    }
                    if ui
                        .add_enabled(!val.is_empty(), egui::Button::new("×"))
                        .on_hover_text(tr("Remove local value", "Fjern lokal verdi"))
                        .clicked()
                    {
                        val.clear();
                        changed = true;
                    }
                });
            };
            let colors = [
                "navy", "white", "black", "teal", "mint", "gold", "coral", "mist", "blue", "none",
            ];
            let widths = ["auto", "25%", "50%", "75%", "100%"];
            if doc {
                match self.tab {
                    0 => {
                        field(ui, "paper", tr("Paper", "Papir"), &["A4", "A5", "Letter"]);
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
                        field(ui, "body", tr("Body font", "Brødtekst"), &[]);
                        field(ui, "headings", tr("Heading font", "Overskriftsskrift"), &[]);
                        field(ui, "font", tr("Size (pt)", "Størrelse (pt)"), &[]);
                        field(ui, "ink", tr("Text colour", "Tekstfarge"), &colors);
                        field(ui, "fill", tr("Fill", "Fyllfarge"), &colors);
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
                field(ui, "height", tr("Height (mm)", "Høyde (mm)"), &["auto"]);
                field(ui, "space", tr("Spacing (mm)", "Avstand (mm)"), &[]);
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
                    tr("Width (mm or %)", "Bredde (mm eller %)"),
                    &widths,
                );
                field(ui, "fill", tr("Colour", "Farge"), &colors);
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
                changed |= story(ui, &mut block.story);
            } else if self.tab == 1 {
                if original.get("size").is_empty() {
                    field(
                        ui,
                        "width",
                        tr("Width (mm or %)", "Bredde (mm eller %)"),
                        &widths,
                    );
                    field(ui, "height", tr("Height (mm)", "Høyde (mm)"), &["auto"]);
                } else {
                    field(
                        ui,
                        "size",
                        tr("Width, height (mm)", "Bredde, høyde (mm)"),
                        &[],
                    );
                }
                field(ui, "pad", tr("Padding (mm)", "Innvendig avstand (mm)"), &[]);
                if !block.nested {
                    field(ui, "space", tr("Spacing (mm)", "Avstand (mm)"), &[]);
                    field(
                        ui,
                        "at",
                        tr("Position x, y (mm)", "Posisjon x, y (mm)"),
                        &[],
                    );
                } else if a == Action::Layers {
                    field(
                        ui,
                        "anchor",
                        tr("Anchor", "Forankring"),
                        &["top left", "middle right", "center", "bottom right"],
                    );
                }
                field(
                    ui,
                    "align",
                    tr("Align", "Justering"),
                    &["left", "center", "right"],
                );
            } else {
                field(ui, "style", tr("Named style", "Navngitt stil"), &[]);
                field(ui, "font", tr("Size (pt)", "Størrelse (pt)"), &[]);
                field(ui, "ink", tr("Text colour", "Tekstfarge"), &colors);
                field(ui, "fill", tr("Fill", "Fyllfarge"), &colors);
                field(ui, "border", tr("Border", "Kantlinje"), &colors);
                field(
                    ui,
                    "border width",
                    tr("Border width (mm)", "Kantbredde (mm)"),
                    &[],
                );
                field(ui, "radius", tr("Corners (mm)", "Hjørner (mm)"), &[]);
                field(
                    ui,
                    "opacity",
                    tr("Opacity", "Dekkevne"),
                    &["25%", "50%", "75%", "100%"],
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
            self.outline
                .iter()
                .position(|e| e.kind == Kind::Defaults)
                .map(|i| i + 1)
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
    pub(super) fn page_setup_open(&self) -> bool {
        self.element
            .as_ref()
            .is_some_and(|d| d.action == Action::Defaults)
    }
    pub(super) fn show_page_setup(&mut self, root: &mut Ui) {
        if !self.page_setup_open() {
            return;
        }
        let ctx = root.ctx().clone();
        let mut d = self.element.take().unwrap();
        let mut close = false;
        let mut apply = false;
        let mut export = false;
        if d.preview.is_none() || d.pending.is_some_and(|t| std::time::Instant::now() >= t) {
            d.refresh(self, &ctx);
        }
        egui::Panel::right("page-setup")
            .default_size(304.)
            .size_range(260. ..=390.)
            .resizable(true)
            .show(root, |ui| {
                ui.heading(ark_desktop::page_layout::title());
                let stale = self.doc.text != d.source;
                if stale {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr(
                            "The source changed. Reopen settings.",
                            "Kilden er endret. Åpne oppsettet på nytt.",
                        ),
                    );
                }
                if let Some(e) = d.preview.as_ref().and_then(|p| p.error.as_ref()) {
                    ui.add(egui::Label::new(e).truncate()).on_hover_text(e);
                }
                let valid = !stale
                    && d.pending.is_none()
                    && d.preview.as_ref().is_some_and(|p| p.error.is_none());
                ui.horizontal_wrapped(|ui| {
                    apply = ui
                        .add_enabled(valid, ark_desktop::chrome::primary(tr("Apply", "Bruk")))
                        .clicked();
                    export = ui
                        .add_enabled(
                            valid,
                            egui::Button::new(tr("Apply & Export PDF", "Bruk og eksporter PDF")),
                        )
                        .clicked();
                    close = ui.button(tr("Cancel", "Avbryt")).clicked();
                });
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if d.form(ui) {
                        let delay = std::time::Duration::from_millis(100);
                        d.pending = Some(std::time::Instant::now() + delay);
                        ctx.request_repaint_after(delay);
                    }
                    if let Some(t) = d.preview.as_ref().and_then(|p| p.texture.as_ref()) {
                        let size = t.resolution_vec2();
                        ui.image((t.id(), size * (ui.available_width() / size.x)));
                    }
                });
            });
        if apply || export {
            let next = d.preview.unwrap().source;
            if next != self.doc.text {
                let page = self.layout(&next);
                self.transaction(&ctx, next, page, None);
            }
            if export {
                Self::report(self.perform(&ctx, Action::Export));
            }
        } else if !close
            && !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.element = Some(d);
        }
    }
    pub(super) fn show_element(&mut self, ctx: &Context) {
        if self.page_setup_open() {
            return;
        }
        let Some(mut d) = self.element.take() else {
            return;
        };
        let title = match d.action {
            Action::Defaults => ark_desktop::page_layout::title(),
            Action::Columns => tr("Columns", "Spalter"),
            Action::Row => tr("Row", "Rad"),
            Action::Divider => tr("Line", "Linje"),
            Action::Layers => tr("Layers", "Lag"),
            _ => tr("Box", "Boks"),
        };
        let mut cancel = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut apply = false;

        if d.preview.is_none() || d.pending.is_some_and(|t| std::time::Instant::now() >= t) {
            d.refresh(self, ctx);
        }
        let stale = self.doc.text != d.source;
        let edit = d.target.is_some();

        dialog::editor(ctx, title, vec2(800., 575.), |ui| {
            dialog::editor_title(
                ui,
                title,
                if edit {
                    tr("Edit", "Rediger")
                } else {
                    tr("New", "Ny")
                },
            );
            let h = (ui.available_height() - 72.).max(110.);
            ui.horizontal_top(|ui| {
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
                        ui.image((
                            t.id(),
                            size * (ui.available_width() / size.x).min((h - 30.) / size.y),
                        ));
                    });
                }
            });
            ui.add_space((ui.available_height() - 68.).max(0.));
            let p = d.preview.as_ref().unwrap();
            let error = if stale {
                Some(tr(
                    "Source changed. Select the element again.",
                    "Kilden er endret. Velg elementet på nytt.",
                ))
            } else {
                p.error.as_deref()
            };
            if let Some(e) = error {
                ui.add(
                    egui::Label::new(RichText::new(e).color(ui.visuals().error_fg_color))
                        .truncate(),
                )
                .on_hover_text(e);
            }
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let valid = error.is_none() && d.pending.is_none();
                let name = if edit {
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
