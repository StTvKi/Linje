use super::*;

pub(super) const SURFACE: &[&str] = &["fill", "pad", "radius", "opacity"];
pub(super) const TEXT: &[&str] = &["ink", "font", "align", "valign"];
pub(super) const BORDER: &[&str] = &["border", "border width", "border style"];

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
        let part = &self.parts[self.edit_part];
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

    pub(super) fn field(&mut self, ui: &mut Ui, key: &str) -> bool {
        let (name, options): (&str, &[&str]) = match key {
            "align" => (
                tr("Text alignment", "Tekstjustering"),
                &["left", "center", "right"],
            ),
            "valign" => (
                tr("Vertical alignment", "Loddrett justering"),
                &["top", "middle", "bottom"],
            ),
            "ink" => (tr("Text color", "Tekstfarge"), &[]),
            "font" => (tr("Font size (pt)", "Skriftstørrelse (pt)"), &[]),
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
                tr("Label rotation (°)", "Tekstrotasjon (°)"),
                &["upright", "0", "45", "90", "-90", "180"],
            ),
            "border" => (tr("Border", "Kantlinje"), &[]),
            "border width" => (
                tr("Border width (mm)", "Kantbredde (mm)"),
                actions::THICKNESSES,
            ),
            "border style" => (tr("Border style", "Kantlinjetype"), actions::STROKES),
            _ => unreachable!(),
        };
        let inherited = self.inheritance(key);
        let val = self.parts[self.edit_part]
            .props
            .entry(key.into())
            .or_default();
        controls::field(
            ui,
            key,
            name,
            val,
            options,
            inherited.as_ref().map(|(a, b)| (a.as_str(), b.as_str())),
        )
    }

    pub(super) fn box_fields(&mut self, ui: &mut Ui) -> bool {
        let idx = self.edit_part;
        let mut changed = false;
        let original = &self.base[idx];
        match self.tab {
            0 => {
                let block = &mut self.parts[idx];
                let columns = self.action == Action::Columns
                    || !block.get("columns").is_empty()
                    || self.columns;
                if columns {
                    ui.strong(tr("One continuous story", "Én sammenhengende tekst"));
                    ui.columns(2, |cols| {
                        changed |= controls::input(
                            &mut cols[0],
                            "columns",
                            tr("Columns", "Spalter"),
                            block.props.entry("columns".into()).or_default(),
                            &["1", "2", "3", "4", "5", "6"],
                        );
                        changed |= controls::input(
                            &mut cols[1],
                            "gap",
                            tr("Gap (mm)", "Mellomrom (mm)"),
                            block.props.entry("gap".into()).or_default(),
                            &[],
                        );
                    });
                    ui.separator();
                }
                changed |= story(ui, &mut block.story, std::mem::take(&mut self.focus_story));
                ui.add_space(5.);
                changed |= self.field(ui, "align");
                changed |= self.field(ui, "valign");
                if !columns
                    && ui
                        .button(tr("Set text columns…", "Angi tekstspalter…"))
                        .clicked()
                {
                    self.columns = true;
                }
            }
            1 => {
                let pad = self.inheritance("pad");
                let measured = self.measured();
                if original.group == Some(Kind::Row) {
                    ui.weak(tr(
                        "Width applies to this box. Clear it to follow the row distribution.",
                        "Bredden gjelder denne boksen. Tøm feltet for å følge radens fordeling.",
                    ));
                }
                changed |= controls::geometry(
                    ui,
                    &mut self.parts[idx],
                    original,
                    false,
                    measured,
                    pad.as_ref().map(|(a, b)| (a.as_str(), b.as_str())),
                );
            }
            _ => {
                let resolved = self
                    .preview
                    .as_ref()
                    .and_then(|p| p.focus)
                    .map(|p| p.2)
                    .unwrap_or_default();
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
                changed |= controls::shapes(ui, block, resolved);
                let rectangle = match block.get("shape") {
                    "" => resolved == source::Shape::Rectangle,
                    s if s.starts_with('$') => resolved == source::Shape::Rectangle,
                    s => s == "rectangle",
                };
                changed |= self.field(ui, "fill");
                if rectangle {
                    changed |= self.field(ui, "radius");
                }
                changed |= self.field(ui, "opacity");
                changed |= self.field(ui, "rotation");
                for (title, keys) in [
                    (tr("Border", "Kantlinje"), BORDER),
                    (tr("Text", "Tekst"), &["ink", "font", "text rotation"][..]),
                ] {
                    egui::CollapsingHeader::new(title)
                        .default_open(keys.iter().any(|key| !self.parts[idx].get(key).is_empty()))
                        .show(ui, |ui| {
                            for key in keys {
                                changed |= self.field(ui, key);
                            }
                        });
                }
            }
        }
        changed
    }
}
