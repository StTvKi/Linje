use super::*;

pub(super) const COLUMNS: &[&str] = &["1", "2", "3", "4", "5", "6"];

type Props = BTreeMap<String, String>;

#[derive(Default)]
pub(super) struct Sources {
    defaults: Props,
    styles: Vec<(String, Props)>,
    values: source::values::Values,
}

impl Sources {
    pub(super) fn read(text: &str) -> Self {
        let mut result = Self {
            values: source::values::Values::read(text),
            ..Default::default()
        };
        let mut header = None;
        for r in scan(text) {
            match r.kind {
                Kind::Defaults => header = Some(&mut result.defaults),
                Kind::Style => {
                    let Some(name) = r.content.split_whitespace().nth(1) else {
                        continue;
                    };
                    result.styles.push((name.to_owned(), Props::new()));
                    header = Some(&mut result.styles.last_mut().unwrap().1);
                }
                Kind::Property => {
                    if let Some(h) = &mut header
                        && let Some((key, val)) = r.raw.split_once(':')
                    {
                        h.insert(key.trim().to_ascii_lowercase(), val.trim().to_owned());
                    }
                }
                _ => header = None,
            }
        }
        result
    }
    pub(super) fn style(&self, name: &str, key: &str) -> Option<&str> {
        self.styles
            .iter()
            .find(|(s, _)| s.to_lowercase() == name.to_lowercase())?
            .1
            .get(key)
            .map(String::as_str)
    }
    pub(super) fn inherited<'a>(
        &'a self,
        parent: Option<(&'a Part, Action)>,
        style: &'a str,
        key: &str,
    ) -> Option<(&'a str, &'a str)> {
        if !style.is_empty()
            && let Some(v) = self.style(style, key)
        {
            return Some((style, v));
        }
        if let Some((part, action)) = parent
            && source::style_key(key)
            && !part.get(key).is_empty()
        {
            let label = if action == Action::Layers {
                tr("Layers", "Lag")
            } else {
                tr("Row", "Rad")
            };
            return Some((label, part.get(key)));
        }
        if matches!(key, "width" | "height")
            && let Some(size) = self.defaults.get("size")
            && let Ok((w, h)) = source::measurements(size)
        {
            let value = if key == "width" { w } else { h }.trim();
            return Some((
                tr("Defaults", "Standard"),
                if value.is_empty() { "auto" } else { value },
            ));
        }
        self.defaults
            .get(key)
            .map(|v| (tr("Defaults", "Standard"), v.as_str()))
    }
    pub(super) fn hint(
        &self,
        parent: Option<(&Part, Action)>,
        style: &str,
        key: &str,
    ) -> Option<String> {
        let (label, value) = self.inherited(parent, style, key)?;
        Some(format!("{label} · {}", actions::choice(value)))
    }
}

impl Draft {
    pub(super) fn measured(&self) -> Option<source::Rect> {
        self.preview.as_ref()?.focus.map(|f| f.0)
    }

    pub(super) fn inheritance(&self, key: &str) -> Option<(String, String)> {
        if self.action == Action::Defaults {
            return None;
        }
        let part = &self.parts[self.edit_part];
        // Layers reset inherited fill for thin lines. A local named style
        // still applies, as does a document fill on a standalone line.
        if key == "fill"
            && self.line_tool()
            && self.sources.style(&part.style, key).is_none()
            && (part.group.is_some() || !self.sources.defaults.contains_key(key))
        {
            return Some((actions::choice("black").into(), "black".into()));
        }
        let group = (self.edit_part > 0).then_some((&self.parts[0], self.action));
        let hint = self.sources.hint(group, &part.style, key)?;
        let (_, value) = self.sources.inherited(group, &part.style, key)?;
        Some((
            hint,
            self.sources
                .values
                .resolve(value)
                .unwrap_or(value)
                .to_owned(),
        ))
    }

    fn field(&mut self, ui: &mut Ui, key: &str) -> bool {
        let doc = self.action == Action::Defaults;
        let heading;
        let (name, options): (&str, &[&str]) = match key {
            "margin" => (tr("Outer margin (mm)", "Ytre marg (mm)"), &[]),
            "space" => (tr("Flow spacing (mm)", "Avstand i flyt (mm)"), &[]),
            "align" => (
                tr("Text alignment", "Tekstjustering"),
                &["left", "center", "right"],
            ),
            "valign" => (
                tr("Vertical alignment", "Loddrett justering"),
                &["top", "middle", "bottom"],
            ),
            "text direction" => (tr("Text direction", "Tekstretning"), actions::DIRECTIONS),
            "ink" => (tr("Text color", "Tekstfarge"), &[]),
            "font" => (
                tr("Font size (pt)", "Skriftstørrelse (pt)"),
                &["9", "10", "11", "12", "14", "16", "18", "24", "36", "48"],
            ),
            "body" => (tr("Body font", "Brødtekst"), &[]),
            "headings" => (tr("Heading font", "Skrift for overskrifter"), &["auto"]),
            "fill" if doc => (tr("Box fill", "Fyllfarge i bokser"), &[]),
            "fill" if self.line_tool() => (tr("Color", "Farge"), &[]),
            "fill" => (tr("Fill", "Fyllfarge"), &[]),
            "pad" => (
                tr("Inner padding (mm)", "Innvendig avstand (mm)"),
                actions::PADDING,
            ),
            "radius" => (
                tr("Corner radius (mm)", "Hjørneradius (mm)"),
                &["0", "1", "2", "4", "8"],
            ),
            "opacity" => (tr("Opacity", "Dekkevne"), actions::OPACITIES),
            "rotation" => (tr("Rotation (°)", "Rotasjon (°)"), actions::ROTATIONS),
            "text rotation" => (
                tr("Text rotation (°)", "Tekstrotasjon (°)"),
                &["upright", "0", "45", "90", "-90", "180"],
            ),
            "border" => (tr("Border color", "Kantfarge"), &[]),
            "border width" => (
                tr("Border width (mm)", "Kantbredde (mm)"),
                actions::EDGE_WIDTHS,
            ),
            "border style" => (tr("Border style", "Kantlinjetype"), actions::STROKES),
            "accent" => (tr("Accent color", "Aksentfarge"), &[]),
            "accent side" => (tr("Accent side", "Plassering av aksent"), actions::SIDES),
            "accent width" => (
                tr("Accent width (mm)", "Aksentbredde (mm)"),
                actions::EDGE_WIDTHS,
            ),
            "gradient" => (
                tr(
                    "Gradient · left to right",
                    "Fargeovergang · fra venstre mot høyre",
                ),
                &["navy teal", "teal mint", "gold coral", "mist white"],
            ),
            "path" => (
                tr("Vector path", "Vektorbane"),
                &[
                    "mint M 0 90 L 45 15 L 100 90 Z",
                    "gold M 0 0 L 100 0 L 0 100 Z",
                ],
            ),
            "repeat" => (
                tr("Copies · columns, rows", "Kopier · spalter, rader"),
                &["1, 1", "2, 1", "2, 2", "3, 2", "4, 4"],
            ),
            "line style" => (tr("Line style", "Linjetype"), actions::STROKES),
            "columns" => (tr("Columns", "Spalter"), COLUMNS),
            "gap" => (tr("Gap (mm)", "Mellomrom (mm)"), &["0", "2", "4", "6", "8"]),
            "image height" => (
                tr("Image height (mm)", "Bildehøyde (mm)"),
                &["auto", "20", "40", "60", "80"],
            ),
            "fit" => (tr("Image fit", "Bildetilpasning"), &["contain", "cover"]),
            _ if source::TYPE_KEYS[1..].contains(&key) => {
                heading = key.to_ascii_uppercase();
                (&heading, &["auto", "12", "14", "18", "24", "32", "48"])
            }
            _ => unreachable!(),
        };
        let inherited = self.inheritance(key);
        let val = self.parts[self.edit_part]
            .props
            .entry(key.into())
            .or_default();
        let mut changed = controls::setting(
            ui,
            key,
            name,
            val,
            options,
            inherited.as_ref().map(|(a, b)| (a.as_str(), b.as_str())),
            Some(&self.sources.values),
        );
        if self.group() && self.edit_part == 0 && source::style_key(key) {
            changed |= self.exceptions(ui, key);
        }
        changed
    }

    fn pair(&mut self, ui: &mut Ui, left: &str, right: &str) -> bool {
        if ui.available_width() < 294.
            || self.group() && self.edit_part == 0 && left != "border style"
        {
            return self.field(ui, left) | self.field(ui, right);
        }
        ui.columns(2, |cols| {
            self.field(&mut cols[0], left) | self.field(&mut cols[1], right)
        })
    }

    pub(super) fn edges(&mut self, ui: &mut Ui) -> bool {
        ui.strong(tr("Border", "Kantlinje"));
        let mut changed = self.field(ui, "border");
        changed |= self.pair(ui, "border style", "border width");
        ui.add_space(6.);
        ui.separator();
        ui.strong(tr("Accent stripe", "Aksentstripe"));
        changed |= self.field(ui, "accent");
        changed |= self.field(ui, "accent side");
        changed |= self.field(ui, "accent width");
        ui.weak(tr(
            "Choose a color to show the stripe. Automatic widths draw behind the content. Fixed widths reserve space even without color.",
            "Velg en farge for å vise stripen. Automatisk bredde tegner bak innholdet. Fast bredde setter av plass selv uten farge.",
        ));
        changed
    }

    pub(super) fn text_fields(&mut self, ui: &mut Ui) -> bool {
        let mut changed = self.field(ui, "text direction");
        changed |= self.pair(ui, "align", "valign");
        if self.action != Action::Defaults {
            changed |= self.field(ui, "ink");
        }
        changed |= self.field(ui, "font");
        changed |= self.field(ui, "text rotation");
        egui::CollapsingHeader::new(tr("Fonts and headings", "Skrifttyper og overskrifter")).show(
            ui,
            |ui| {
                changed |= self.field(ui, "body");
                changed |= self.field(ui, "headings");
                ui.weak(tr(
                    "Heading sizes in points. Auto follows the body size.",
                    "Overskrifter i punkt. Automatisk følger brødteksten.",
                ));
                for key in &source::TYPE_KEYS[1..] {
                    changed |= self.field(ui, key);
                }
            },
        );
        changed
    }

    pub(super) fn surface(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let idx = self.edit_part;
        if self.action == Action::Defaults {
            changed |= self.field(ui, "ink");
        }
        changed |= self.field(ui, "fill");
        changed |= self.field(ui, "pad");
        changed |= self.field(ui, "radius");
        changed |= self.field(ui, "opacity");
        egui::CollapsingHeader::new(tr("Shape and rotation", "Figur og rotasjon"))
            .default_open(!self.parts[idx].get("shape").is_empty())
            .show(ui, |ui| {
                changed |= self.shape(ui);
                changed |= self.field(ui, "rotation");
            });
        changed | self.graphics(ui)
    }

    fn graphics(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        egui::CollapsingHeader::new(tr(
            "Gradient and vector art",
            "Fargeovergang og vektorgrafikk",
        ))
        .show(ui, |ui| {
            changed |= self.field(ui, "gradient");
            ui.weak(tr(
                "Enter two color names or hex codes separated by a space.",
                "Skriv to fargenavn eller heksadesimale koder med mellomrom.",
            ));
            changed |= self.field(ui, "path");
            changed |= self.field(ui, "repeat");
            ui.weak(tr(
                "The repeat count applies to the path. Use 1–32 copies in each direction.",
                "Antallet gjelder banen. Bruk 1–32 kopier i hver retning.",
            ));
        });
        changed
    }

    fn shape(&mut self, ui: &mut Ui) -> bool {
        let shape = self.resolved_shape();
        let mut changed = controls::shapes(ui, &mut self.parts[self.edit_part], shape);
        if self.group() && self.edit_part == 0 {
            changed |= self.exceptions(ui, "shape");
        }
        changed
    }

    fn resolved_shape(&self) -> source::Shape {
        let token = self.parts[self.edit_part].get("shape");
        let inherited = self.inheritance("shape");
        let value = if token.is_empty() {
            inherited.as_ref().map_or("", |(_, raw)| raw.as_str())
        } else {
            self.sources.values.resolve(token).unwrap_or(token)
        };
        source::SHAPES
            .iter()
            .find(|(k, _)| *k == value)
            .map(|(_, s)| *s)
            .unwrap_or_default()
    }
    pub(super) fn line_fields(&mut self, ui: &mut Ui) -> bool {
        let mut changed = self.field(ui, "line style");
        changed |= self.field(ui, "fill");
        changed |= self.field(ui, "opacity");
        changed | self.geometry(ui)
    }

    pub(super) fn geometry(&mut self, ui: &mut Ui) -> bool {
        let idx = self.edit_part;
        let line = self.line_tool();
        let mut changed = controls::dimensions(ui, &mut self.parts[idx], line, Some(&self.sources));
        if !(line || self.group() && idx == 0) {
            changed |= self.field(ui, "pad");
        }
        let measured = self.measured();
        changed |= controls::placement(ui, &mut self.parts[idx], measured);
        if self.parts[idx].group.is_none() {
            if !self.parts[idx].positioning || !self.parts[idx].get("space").is_empty() {
                changed |= self.field(ui, "space");
            }
            changed |= self.field(ui, "margin");
        }
        changed
    }

    pub(super) fn box_fields(&mut self, ui: &mut Ui) -> bool {
        let idx = self.edit_part;
        let mut changed = false;
        match self.tab {
            0 => {
                let columns = self.action == Action::Columns
                    || self.columns
                    || !self.parts[idx].get("columns").is_empty()
                    || self.inheritance("columns").is_some();
                if columns {
                    ui.strong(tr("One continuous story", "Én sammenhengende tekst"));
                    changed |= self.pair(ui, "columns", "gap");
                    ui.separator();
                }
                if !self.parts[idx].get("image").is_empty() {
                    changed |= self.pair(ui, "fit", "image height");
                    ui.strong(tr("Caption", "Bildetekst"));
                }
                changed |= story(
                    ui,
                    &mut self.parts[idx].story,
                    std::mem::take(&mut self.focus_story),
                );
                ui.add_space(4.);
                changed |= self.text_fields(ui);
                if !columns
                    && ui
                        .button(tr("Set text columns…", "Angi tekstspalter…"))
                        .clicked()
                {
                    self.columns = true;
                }
            }
            1 => changed |= self.geometry(ui),
            2 => {
                let block = &mut self.parts[idx];
                if !self.sources.styles.is_empty() || !block.style.is_empty() {
                    let none = tr("No style", "Ingen stil");
                    ui.label(tr("Box style", "Boksstil"));
                    egui::ComboBox::from_id_salt("style")
                        .width(ui.available_width())
                        .selected_text(if block.style.is_empty() {
                            none
                        } else {
                            &block.style
                        })
                        .show_ui(ui, |ui| {
                            changed |= ui
                                .selectable_value(&mut block.style, String::new(), none)
                                .changed();
                            for (name, _) in &self.sources.styles {
                                changed |= ui
                                    .selectable_value(&mut block.style, name.clone(), name)
                                    .changed();
                            }
                        });
                }
                changed |= self.shape(ui);
                changed |= self.field(ui, "fill");
                if self.resolved_shape() == source::Shape::Rectangle {
                    changed |= self.field(ui, "radius");
                }
                changed |= self.pair(ui, "opacity", "rotation");
                changed |= self.graphics(ui);
            }
            _ => changed |= self.edges(ui),
        }
        changed
    }
}
