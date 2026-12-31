//! Explicit group layout and inheritance. A box can override one setting
//! without disconnecting its other values from the row or layer group.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Distribution {
    Equal,
    Left,
    Right,
}

impl Distribution {
    fn weights(self, count: usize) -> String {
        if self == Self::Equal {
            return String::new();
        }
        let mut weights = vec!["1"; count];
        weights[if self == Self::Left { 0 } else { count - 1 }] = "2";
        weights.join(", ")
    }
    fn read(value: &str, count: usize) -> Option<Self> {
        if value.is_empty() {
            return Some(Self::Equal);
        }
        let weights: Vec<_> = value.split(',').map(str::trim).collect();
        if weights.len() != count {
            return None;
        }
        [Self::Equal, Self::Left, Self::Right]
            .into_iter()
            .find(|dist| {
                weights.iter().enumerate().all(|(i, &w)| {
                    if (*dist == Self::Left && i == 0) || (*dist == Self::Right && i + 1 == count) {
                        w == "2"
                    } else {
                        w == "1" || w == "auto"
                    }
                })
            })
    }
    fn choice(self, ui: &mut Ui, width: f32, count: usize, selected: bool) -> bool {
        let label = match self {
            Self::Equal => tr("Equal", "Like brede"),
            Self::Left => tr("Wide left", "Bred venstre"),
            Self::Right => tr("Wide right", "Bred høyre"),
        };
        let response = ui.add_sized([width, 64.], egui::Button::selectable(selected, ""));
        let color = ui
            .style()
            .interact_selectable(&response, selected)
            .text_color();
        let rect = response.rect.shrink2(vec2(8., 8.));
        let gap = 3.;
        let count = count.min(10);
        let unit = (rect.width() - gap * (count - 1) as f32)
            / (count + usize::from(self != Self::Equal)) as f32;
        let mut x = rect.left();
        for i in 0..count {
            let wide = (self == Self::Left && i == 0) || (self == Self::Right && i == count - 1);
            let w = if wide { 2. * unit } else { unit };
            ui.painter().rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(w.max(1.), 26.)),
                3,
                color.gamma_multiply(if selected { 0.88 } else { 0.56 }),
            );
            x += w + gap;
        }
        ui.painter().text(
            response.rect.center_bottom() - vec2(0., 6.),
            egui::Align2::CENTER_BOTTOM,
            label,
            FontId::proportional(12.),
            color,
        );
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
        response.clicked()
    }
}

impl Draft {
    pub(super) fn group(&self) -> bool {
        matches!(self.action, Action::Row | Action::Layers)
    }
    pub(super) fn member_name(&self, i: usize) -> String {
        if self.action == Action::Layers {
            tr_format!("Layer {i}", "Lag {i}")
        } else {
            tr_format!("Box {i}", "Boks {i}")
        }
    }
    pub(super) fn member_tab(&self) -> usize {
        if self.edit_part == 0 { 0 } else { self.tab }
    }
    pub(super) fn select(&mut self, i: usize, tab: usize) {
        self.focus_story = i > 0 && tab == 0;
        if self.edit_part != i {
            self.columns = false;
        }
        self.edit_part = i;
        self.tab = tab;
        if let Some(p) = &mut self.preview {
            p.select(i);
        }
    }
    pub(super) fn navigation(&mut self, ui: &mut Ui) {
        let old = (self.edit_part, self.tab);
        let n = self.count();
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            let label = if self.action == Action::Row {
                tr("Row layout", "Radoppsett")
            } else {
                tr("Layer layout", "Lagoppsett")
            };
            if ui.selectable_label(old == (0, 0), label).clicked() {
                next = Some((0, 0));
            }
            if ui
                .selectable_label(
                    old.0 == 0 && old.1 != 0,
                    tr("Shared settings", "Fellesverdier"),
                )
                .clicked()
            {
                next = Some((0, 1));
            }
            ui.separator();
            if ui.available_width() >= n as f32 * 78. {
                for i in 1..=n {
                    let r = ui.selectable_label(old.0 == i, self.member_name(i));
                    if r.clicked() {
                        next = Some((i, self.member_tab()));
                    }
                    if let Some(text) = self.parts[i].story.lines().next() {
                        r.on_hover_text(text);
                    }
                }
            } else {
                let title = if old.0 > 0 {
                    self.member_name(old.0)
                } else if self.action == Action::Row {
                    tr("Choose box", "Velg boks").to_owned()
                } else {
                    tr("Choose layer", "Velg lag").to_owned()
                };
                egui::ComboBox::from_id_salt("member")
                    .selected_text(title)
                    .show_ui(ui, |ui| {
                        for i in 1..=n {
                            let mut label = self.member_name(i);
                            if let Some(text) = self.parts[i].story.lines().next() {
                                label.push_str("  ·  ");
                                label.extend(text.chars().take(25));
                            }
                            if ui.selectable_label(old.0 == i, label).clicked() {
                                next = Some((i, self.member_tab()));
                                ui.close();
                            }
                        }
                    });
            }
        });
        if let Some((i, tab)) = next
            && (i != old.0 || i == 0)
        {
            self.select(i, tab);
            ui.memory_mut(|m| m.stop_text_input());
        }
        ui.separator();
    }
    pub(super) fn count(&self) -> usize {
        self.base.len() - 1
    }

    // Keep hidden drafts until Insert so reducing the count is reversible.
    fn resize(&mut self, count: usize) -> Result<(), String> {
        let old = self.count();
        let widths = self.parts[0].get("widths");
        let distribution = Distribution::read(widths, old);
        let (text, line) = seed(&self.source, self.action, self.caret, count);
        let base = parts(&text, line, self.action)?;
        if let Some(distribution) = distribution
            && !widths.is_empty()
        {
            self.parts[0]
                .props
                .insert("widths".into(), distribution.weights(count));
        }
        self.seed = text;
        for p in base.iter().skip(self.parts.len()) {
            self.parts.push(p.clone());
        }
        self.base = base;
        Ok(())
    }

    fn widths(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let n = self.count();
        let custom: Vec<_> = (1..=n)
            .filter(|&i| {
                ["width", "weight", "size"]
                    .iter()
                    .any(|k| !self.parts[i].get(k).is_empty())
            })
            .collect();
        let widths = self.parts[0].props.entry("widths".into()).or_default();
        let mode = Distribution::read(widths, n);
        ui.strong(tr("Distribution", "Fordeling"));
        if n >= 2 {
            ui.horizontal(|ui| {
                let width =
                    ((ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.).floor();
                for dist in [Distribution::Equal, Distribution::Left, Distribution::Right] {
                    if dist.choice(ui, width, n, mode == Some(dist)) {
                        *widths = dist.weights(n);
                        changed = true;
                    }
                }
            });
        }
        if !custom.is_empty() {
            let list = numbers(&custom);
            ui.weak(tr_format!(
                "Local widths override distribution in boxes {list}.",
                "Egne bredder overstyrer fordelingen i boks {list}."
            ));
            if ui
                .button(tr("Use row widths", "Bruk radens bredder"))
                .clicked()
            {
                for i in custom {
                    self.parts[i].follow_row("width");
                }
                changed = true;
            }
        }
        let block = &mut self.parts[0];
        let hint = self
            .sources
            .hint(None, "", "gap")
            .unwrap_or_else(|| tr("Default · 6", "Standard · 6").into());
        changed |= controls::field(
            ui,
            "gap",
            tr("Gap (mm)", "Mellomrom (mm)"),
            block.props.entry("gap".into()).or_default(),
            &["0", "2", "4", "6", "8", "10", "12"],
            Some((&hint, "")),
        );
        egui::CollapsingHeader::new(tr("Custom widths", "Egendefinerte bredder"))
            .id_salt("custom-widths")
            .default_open(mode.is_none())
            .show(ui, |ui| {
                changed |= controls::input(
                    ui,
                    "widths",
                    tr("One width per box", "Én bredde per boks"),
                    block.props.entry("widths".into()).or_default(),
                    &[],
                );
                ui.weak(tr(
                    "Use mm, %, auto or shares. For example, 2, 1, 1.",
                    "Bruk mm, %, auto eller andeler. For eksempel 2, 1, 1.",
                ));
            });
        changed
    }

    pub(super) fn group_layout(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let row = self.action == Action::Row;
        if self.target.is_none() && !self.adding_member {
            ui.strong(if row {
                tr("Number of boxes", "Antall bokser")
            } else {
                tr("Number of layers", "Antall lag")
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                let w = ((ui.available_width() - 24.) / 7.).floor().min(48.);
                for i in 2..=8 {
                    if ui
                        .add_sized(
                            [w, 28.],
                            egui::Button::selectable(self.count() == i, i.to_string()),
                        )
                        .clicked()
                        && i != self.count()
                    {
                        match self.resize(i) {
                            Ok(()) => changed = true,
                            Err(e) => {
                                if let Some(p) = &mut self.preview {
                                    p.error = Some(e);
                                }
                            }
                        }
                    }
                }
            });
            let n = self.count();
            if self.parts.len() > n + 1 {
                ui.weak(tr_format!(
                    "Only the first {n} will be inserted. Increase the count to restore the others.",
                    "Bare de {n} første settes inn. Øk antallet for å hente tilbake resten.",
                ));
            }
            ui.add_space(4.);
        }
        if row {
            changed |= self.widths(ui);
        } else {
            ui.weak(tr(
                "Layer 1 is at the back. Choose a layer above to position or reorder it.",
                "Lag 1 ligger bakerst. Velg et lag ovenfor for å plassere eller flytte det.",
            ));
        }
        ui.separator();
        ui.strong(if row {
            tr("Row size", "Radens størrelse")
        } else {
            tr("Group size", "Gruppens størrelse")
        });
        if row {
            ui.weak(tr(
                "Automatic height follows the tallest box.",
                "Automatisk høyde følger den høyeste boksen.",
            ));
            let local: Vec<_> = (1..=self.count())
                .filter(|&i| {
                    self.parts[i].fixed_height() && self.parts[i].get("line style").is_empty()
                })
                .collect();
            if !local.is_empty() {
                let list = numbers(&local);
                ui.horizontal_wrapped(|ui| {
                    ui.weak(tr_format!("Own height · {list}", "Egen høyde · {list}"));
                    if ui
                        .small_button(tr("Use row height", "Bruk radens høyde"))
                        .clicked()
                    {
                        for i in local {
                            self.parts[i].follow_row("height");
                        }
                        changed = true;
                    }
                });
            }
        }
        changed | self.geometry(ui)
    }

    pub(super) fn move_buttons(&mut self, ui: &mut Ui) -> bool {
        let i = self.edit_part;
        let mut changed = false;
        let row = self.action == Action::Row;
        ui.horizontal_wrapped(|ui| {
            ui.strong(self.member_name(i));
            let prev = if row {
                tr("Move left", "Flytt til venstre")
            } else {
                tr("Move back", "Flytt bakover")
            };
            let next = if row {
                tr("Move right", "Flytt til høyre")
            } else {
                tr("Move forward", "Flytt fremover")
            };
            for (j, name) in [(i - 1, prev), (i + 1, next)] {
                if ui
                    .add_enabled(j > 0 && j <= self.count(), egui::Button::new(name))
                    .clicked()
                {
                    let (left, right) = self.parts.split_at_mut(i.max(j));
                    left[i.min(j)].exchange(&mut right[0]);
                    self.select(j, self.tab);
                    changed = true;
                }
            }
        });
        changed
    }

    pub(super) fn shared(&mut self, ui: &mut Ui) -> bool {
        let n = self.count();
        ui.strong(if self.action == Action::Row {
            tr_format!("Shared by {n} boxes", "Felles for {n} bokser")
        } else {
            tr_format!("Shared by {n} layers", "Felles for {n} lag")
        });
        ui.weak(tr(
            "Local values and named styles take priority.",
            "Egne verdier og navngitte stiler har forrang.",
        ));
        if self.parts[1..=n]
            .iter()
            .any(|p| !p.get("line style").is_empty())
        {
            ui.weak(tr(
                "Lines only share opacity. Select a line to change its color and thickness.",
                "Linjer deler bare dekkevne. Velg en linje for å endre farge og tykkelse.",
            ));
        }
        if self.tab == 1
            && self.action == Action::Row
            && ui
                .link(tr(
                    "Set height and widths in Row layout",
                    "Angi høyde og bredder i Radoppsett",
                ))
                .clicked()
        {
            self.select(0, 0);
            return false;
        }
        ui.separator();
        match self.tab {
            1 => self.surface(ui),
            2 => self.text_fields(ui),
            _ => self.edges(ui),
        }
    }

    pub(super) fn exceptions(&mut self, ui: &mut Ui, key: &str) -> bool {
        let local: Vec<_> = (1..=self.count())
            .filter(|&i| {
                (key == "opacity" || self.parts[i].get("line style").is_empty())
                    && !self.parts[i].get(key).trim().is_empty()
            })
            .collect();
        let styled: Vec<_> = (1..=self.count())
            .filter(|&i| {
                (key == "opacity" || self.parts[i].get("line style").is_empty())
                    && self.sources.style(&self.parts[i].style, key).is_some()
            })
            .collect();
        if !styled.is_empty() {
            let list = numbers(&styled);
            ui.weak(tr_format!(
                "Style overrides the group · {list}",
                "Stilen overstyrer gruppen · {list}"
            ));
        }
        let Some(&first) = local.first() else {
            return false;
        };
        let mut apply = None;
        ui.horizontal_wrapped(|ui| {
            let list = numbers(&local);
            ui.weak(tr_format!("Local values · {list}", "Egne verdier · {list}"));
            if styled.is_empty() {
                let shared = self.parts[0].get(key).trim();
                let value = self.parts[first].get(key).trim();
                let same = local.iter().all(|&i| self.parts[i].get(key).trim() == value);
                if !shared.is_empty() || same {
                    let label = if !shared.is_empty() {
                        tr("Use for all", "Bruk på alle").to_owned()
                    } else {
                        let v = actions::choice(value);
                        tr_format!("Use {v} for all", "Bruk {v} på alle")
                    };
                    if ui.small_button(label).on_hover_text(tr(
                        "Set this property on the group and remove it from the listed boxes.",
                        "Angi egenskapen for gruppen og fjern den fra de oppgitte boksene.",
                    )).clicked() {
                        apply = Some(if shared.is_empty() {value} else {shared}.to_owned());
                    }
                } else {
                    ui.menu_button(tr("Use value from…", "Bruk verdi fra…"), |ui| {
                        ui.strong(tr("Use for all", "Bruk på alle"));
                        for &i in &local {
                            let value = self.parts[i].get(key);
                            let label = format!("{} · {}", self.member_name(i), actions::choice(value));
                            if ui.button(label).clicked() {
                                apply = Some(value.to_owned());
                                ui.close();
                            }
                        }
                    });
                }
            }
            if (!styled.is_empty() || self.parts[0].get(key).is_empty())
                && ui.small_button(tr("Clear local values", "Fjern lokale verdier"))
                    .on_hover_text(tr(
                        "Clear only this property on the listed boxes. Named styles stay in place.",
                        "Fjern bare denne egenskapen fra de oppgitte boksene. Navngitte stiler beholdes.",
                    )).clicked() {
                apply = Some(self.parts[0].get(key).to_owned());
            }
        });
        let Some(value) = apply else { return false };
        self.parts[0].props.insert(key.into(), value);
        for i in local {
            self.parts[i].props.insert(key.into(), String::new());
        }
        true
    }
}
fn numbers(indices: &[usize]) -> String {
    indices
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_changes_keep_stories_and_distribution_until_insert() {
        let mut draft = Draft::new("", Action::Row, None, 1).unwrap();
        draft.resize(3).unwrap();
        draft.parts[3].story = "Tredje".into();
        draft.parts[0]
            .props
            .insert("widths".into(), "1, 1, 2".into());
        for n in [2, 8, 3] {
            draft.resize(n).unwrap();
            let result = render(&draft.seed, &draft.base, &draft.parts, draft.action).unwrap();
            let page = Paper::layout(&result);
            assert_eq!(page.blocks.len(), n);
            assert!(page.issues.is_empty(), "{result}");
            assert_eq!(result.contains("Tredje"), n >= 3);
            assert!(
                (page.blocks[n - 1].frame.rect.w - 2. * page.blocks[0].frame.rect.w).abs() < 0.01
            );
        }
    }

    #[test]
    fn clearing_one_dimension_keeps_the_other_and_does_not_affect_neighbours() {
        let text = "Row\n  height: 30\n  widths: 2, 1\n\n  Box\n    size: 40, 20\n\n    A\n\n  Box\n    weight: 1\n\n    B\nEnd Row\n";
        for (axis, keep) in [("width", "height: 20"), ("height", "width: 40")] {
            let mut draft = Draft::new(text, Action::Row, Some(1), 1).unwrap();
            draft.parts[1].follow_row(axis);
            let result = render(text, &draft.base, &draft.parts, draft.action).unwrap();
            assert_eq!(result, text.replace("size: 40, 20", keep));
            assert!(Paper::layout(&result).issues.is_empty());
        }
    }

    #[test]
    fn inherited_hints_follow_the_same_scope_as_the_rendered_line() {
        let text = "Defaults\n  $tone: navy\n  fill: $tone\n  size: 120, 15\n\nBox\n  line style: solid\n\nEnd Box\n\nLayers\n\n  Box\n    line style: dashed\n\nEnd Layers\n";
        let line = Draft::new(text, Action::Divider, Some(6), 6).unwrap();
        assert_eq!(line.inheritance("fill").unwrap().1, "navy");
        assert_eq!(line.inheritance("width").unwrap().1, "120");
        assert_eq!(line.inheritance("height").unwrap().1, "15");
        let mut layers = Draft::new(text, Action::Layers, Some(11), 11).unwrap();
        layers.select(1, 0);
        assert_eq!(layers.inheritance("fill").unwrap().1, "black");
        let page = Paper::layout(text);
        assert!(page.issues.is_empty());
        assert_eq!(page.blocks[0].frame.fill, source::values::swatch("navy"));
        assert_eq!(page.blocks[1].frame.fill, Some([0; 3]));
    }

    #[test]
    fn adding_a_neighbour_inherits_the_row_and_preserves_named_styles() {
        let text = "Defaults\n  pad: 1\n\nStyle Card\n  pad: 3\n\nRow\n  pad: 2\n  widths: 2, 1\n\n  Box Card\n\n    A\n\n  Box\n\n    B\nEnd Row\n";
        let mut draft = Draft::new(text, Action::Add, None, 11).unwrap();
        assert!(draft.adding_member);
        assert_eq!(draft.count(), 3);
        assert_eq!(draft.edit_part, 3);
        assert_eq!(draft.inheritance("pad").unwrap().0, "Row · 2");
        draft.select(1, 0);
        assert_eq!(draft.inheritance("pad").unwrap().0, "Card · 3");
        draft.parts[3].story = "C".into();
        let result = render(&draft.seed, &draft.base, &draft.parts, draft.action).unwrap();
        assert!(result.contains("widths: 2, 1, auto"));
        let paper = Paper::layout(&result);
        assert!(paper.issues.is_empty(), "{result}");
        assert_eq!(paper.blocks[0].frame.pad, 3. * source::MM);
        assert_eq!(paper.blocks[2].frame.pad, 2. * source::MM);
    }
}
