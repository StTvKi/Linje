//! Visual controls edit source tokens. Empty optional fields keep inheritance.
use super::*;

pub(super) fn input(
    ui: &mut Ui,
    key: &str,
    name: &str,
    val: &mut String,
    options: &[&str],
) -> bool {
    field(ui, key, name, val, options, None)
}

pub(super) fn field(
    ui: &mut Ui,
    key: &str,
    name: &str,
    val: &mut String,
    options: &[&str],
    inherited: Option<(&str, &str)>,
) -> bool {
    let mut changed = false;
    let color = matches!(key, "ink" | "fill" | "border" | "accent");
    let fallback = match key {
        "x" | "y" | "width" | "height" | "size" | "at" => tr("Automatic", "Automatisk"),
        "offset" => "0",
        _ if key.starts_with("pdf ") => "",
        "widths" => tr("Equal shares", "Like andeler"),
        "space" | "gap" | "font" | "ink" | "fill" | "pad" | "border" | "border style"
        | "border width" | "align" | "valign" => tr("Automatic", "Automatisk"),
        "columns" => "1",
        "rotation" | "radius" | "text rotation" => "0",
        "opacity" => "100%",
        _ => tr("Default", "Standard"),
    };
    let hint = inherited.map_or(fallback, |(hint, _)| hint);
    ui.push_id(key, |ui| {
        let label = ui
            .horizontal(|ui| {
                let label = ui.label(name);
                if !val.is_empty() && inherited.is_some() {
                    let reset = tr_format!("× restores {hint}", "× henter {hint}");
                    ui.add(egui::Label::new(RichText::new(&reset).small().weak()).truncate())
                        .on_hover_text(reset);
                }
                label
            })
            .inner;
        ui.horizontal(|ui| {
            if color {
                let tint = source::values::swatch(if val.is_empty() {
                    inherited.map_or("", |(_, raw)| raw)
                } else {
                    val
                })
                .map_or(Color32::TRANSPARENT, |[r, g, b]| Color32::from_rgb(r, g, b));
                let button = egui::Button::new("")
                    .min_size(vec2(24., 22.))
                    .fill(tint)
                    .stroke((1., chrome::secondary_ink(ui)));
                let menu = ark_desktop::toolbar::menu_button(ui, button, |ui| {
                    if let Some(token) = actions::palette(ui) {
                        *val = token.into();
                        changed = true;
                        ui.close();
                    }
                    if key != "ink" && ui.button(tr("None", "Ingen")).clicked() {
                        *val = "none".into();
                        changed = true;
                        ui.close();
                    }
                });
                menu.response
                    .on_hover_text(tr("Pick a color", "Velg en farge"));
            }
            let closed = matches!(
                key,
                "mode"
                    | "orientation"
                    | "line style"
                    | "anchor"
                    | "align"
                    | "valign"
                    | "border style"
                    | "text direction"
            ) && (val.is_empty() || options.contains(&val.as_str()));
            let gap = ui.spacing().item_spacing.x;
            let w = (ui.available_width() - 24. - gap).max(62.);
            if !closed {
                let edit = egui::TextEdit::singleline(val)
                    .hint_text(hint)
                    .desired_width(w - 12. - if options.is_empty() { 0. } else { 28. + gap });
                changed |= ui.add(edit).labelled_by(label.id).changed();
            }
            if !options.is_empty() {
                let current = if val.is_empty() {
                    hint
                } else {
                    actions::choice(val)
                };
                let menu = egui::ComboBox::from_id_salt("choices")
                    .width(if closed { w } else { 26. })
                    .selected_text(if closed { current } else { "" })
                    .show_ui(ui, |ui| {
                        for &s in options {
                            if ui.selectable_label(val == s, actions::choice(s)).clicked() {
                                *val = s.into();
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                menu.response.labelled_by(label.id).on_hover_text(name);
            }
            if ui
                .add_enabled(
                    !val.is_empty(),
                    egui::Button::new("×").min_size(vec2(22., 20.)),
                )
                .on_hover_text(if key.starts_with("pdf ") {
                    tr("Clear field", "Tøm felt").to_owned()
                } else {
                    tr_format!("Clear and use {hint}", "Fjern og bruk {hint}")
                })
                .clicked()
            {
                val.clear();
                changed = true;
            }
        });
    });
    changed
}

fn pair(ui: &mut Ui, val: &mut String, key: &str, labels: [&str; 2]) -> bool {
    let values = if val.is_empty() {
        ("", "")
    } else if let Some(pair) = val.split_once(", ") {
        // The fields below always write this separator. Keep both editors
        // mounted while a decimal comma at either caret is still incomplete.
        pair
    } else if let Ok(pair) = source::measurements(val) {
        pair
    } else {
        return input(ui, key, &labels.join(", "), val, &[]);
    };
    let mut left = values.0.trim().to_owned();
    let mut right = values.1.trim().to_owned();
    let mut changed = false;
    ui.columns(2, |cols| {
        changed |= input(&mut cols[0], key, labels[0], &mut left, &[]);
        changed |= input(&mut cols[1], key, labels[1], &mut right, &[]);
    });
    if changed {
        *val = if left.is_empty() && right.is_empty() {
            String::new()
        } else {
            if key == "offset" {
                if left.is_empty() {
                    left.push('0');
                }
                if right.is_empty() {
                    right.push('0');
                }
            }
            format!("{left}, {right}")
        };
    }
    changed
}

pub(super) fn geometry(
    ui: &mut Ui,
    part: &mut Part,
    original: &Part,
    group_header: bool,
    measured: Option<source::Rect>,
    pad: Option<(&str, &str)>,
) -> bool {
    let mut changed = false;
    let single_size = part.get("size").is_empty();
    let weighted = !part.get("weight").is_empty();
    let mut field = |ui: &mut Ui, k: &str, name: &str, opts: &[&str]| {
        let value = part.props.entry(k.into()).or_default();
        let hint = match k {
            "width" => tr("Row distribution", "Radens fordeling"),
            _ => tr("Row height", "Radens høyde"),
        };
        let row = original.group == Some(Kind::Row) && k != "weight";
        self::field(ui, k, name, value, opts, row.then_some((hint, "")))
    };
    let width = tr("Width (mm)", "Bredde (mm)");
    let height = tr("Height (mm)", "Høyde (mm)");
    if single_size {
        if weighted {
            changed |= field(
                ui,
                "weight",
                tr("Share of free width", "Andel av ledig bredde"),
                &["1", "2", "3"],
            );
        } else if original.group.is_some() {
            changed |= field(
                ui,
                "width",
                tr("Width (mm or %)", "Bredde (mm eller %)"),
                &["auto", "25%", "33%", "50%", "75%", "100%"],
            );
        } else {
            changed |= field(ui, "width", width, &["auto"]);
        }
        changed |= field(ui, "height", height, &["auto"]);
    } else {
        changed |= pair(
            ui,
            part.props.get_mut("size").unwrap(),
            "size",
            [width, height],
        );
    }
    if !group_header {
        changed |= self::field(
            ui,
            "pad",
            tr("Inner padding (mm)", "Innvendig avstand (mm)"),
            part.props.entry("pad".into()).or_default(),
            actions::PADDING,
            pad,
        );
    }
    if original.group == Some(Kind::Layers) {
        changed |= input(
            ui,
            "anchor",
            tr("Layer anchor", "Festepunkt i laget"),
            part.props.entry("anchor".into()).or_default(),
            source::ANCHORS,
        );
        changed |= pair(
            ui,
            part.props.entry("offset".into()).or_default(),
            "offset",
            [
                tr("Offset X (mm)", "Forskyv X (mm)"),
                tr("Offset Y (mm)", "Forskyv Y (mm)"),
            ],
        );
    } else if original.group.is_none() {
        ui.add_space(5.);
        ui.separator();
        ui.strong(tr("Placement", "Plassering"));
        let fixed =
            !part.get("at").is_empty() || !part.get("x").is_empty() || !part.get("y").is_empty();
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(!fixed, tr("Automatic flow", "Automatisk flyt"))
                .clicked()
                && fixed
            {
                for key in ["x", "y", "at"] {
                    part.props.entry(key.into()).or_default().clear();
                }
                changed = true;
            }
            if ui
                .add_enabled(
                    measured.is_some(),
                    egui::Button::selectable(fixed, tr("Set position", "Angi posisjon")),
                )
                .clicked()
                && !fixed
                && let Some(r) = measured
            {
                let mm = |v: f64| (v / source::MM * 10000.).round() / 10000.;
                let (x, y) = (mm(r.x), mm(r.y));
                if original.get("at").is_empty() {
                    part.props.insert("x".into(), x.to_string());
                    part.props.insert("y".into(), y.to_string());
                } else {
                    part.props.insert("at".into(), format!("{x}, {y}"));
                }
                changed = true;
            }
        });
        let labels = [
            tr("From left (mm)", "Fra venstre (mm)"),
            tr("From top (mm)", "Fra toppen (mm)"),
        ];
        if fixed && !original.get("at").is_empty() {
            changed |= pair(ui, part.props.get_mut("at").unwrap(), "at", labels);
        } else if fixed {
            ui.columns(2, |cols| {
                for (i, k) in ["x", "y"].into_iter().enumerate() {
                    changed |= input(
                        &mut cols[i],
                        k,
                        labels[i],
                        part.props.entry(k.into()).or_default(),
                        &[],
                    );
                }
            });
        }
        if part.get("y").is_empty() && part.get("at").is_empty() {
            changed |= input(
                ui,
                "space",
                tr("Flow spacing (mm)", "Avstand i flyt (mm)"),
                part.props.entry("space".into()).or_default(),
                &[],
            );
        }
    }
    changed
}

pub(super) fn shapes(ui: &mut Ui, part: &mut Part, resolved: source::Shape) -> bool {
    use source::Shape;
    let mut changed = false;
    let value = part.props.entry("shape".into()).or_default();
    ui.horizontal(|ui| {
        ui.strong(tr("Shape", "Figur"));
        if ui
            .add_enabled(
                !value.is_empty(),
                egui::Button::new(tr("Reset", "Tilbakestill")),
            )
            .clicked()
        {
            value.clear();
            changed = true;
        }
    });
    let columns = if ui.available_width() >= 330. { 4. } else { 3. };
    let w = ((ui.available_width() + ui.spacing().item_spacing.x) / columns).floor()
        - ui.spacing().item_spacing.x;
    ui.horizontal_wrapped(|ui| {
        for &(token, shape) in source::SHAPES {
            let mut name = actions::choice(token).to_owned();
            name[..1].make_ascii_uppercase();
            let selected = if value.is_empty() || value.starts_with('$') {
                shape == resolved
            } else {
                value == token
            };
            let button = ui.add_sized([w, 52.], egui::Button::selectable(selected, ""));
            let p = ui.painter();
            let color = ui
                .style()
                .interact_selectable(&button, selected)
                .text_color();
            let stroke = Stroke::new(1.5, color);
            let c = button.rect.center() - vec2(0., 8.);
            let r = egui::Rect::from_center_size(c, vec2(24., 19.));
            match shape {
                Shape::Circle => {
                    p.circle_stroke(c, 10., stroke);
                }
                Shape::Ellipse => {
                    p.add(egui::Shape::ellipse_stroke(c, vec2(13., 7.), stroke));
                }
                Shape::Rectangle => {
                    p.rect_stroke(r, 2, stroke, StrokeKind::Inside);
                }
                _ => {
                    let points = shape
                        .vertices()
                        .iter()
                        .map(|&(x, y)| r.min + r.size() * vec2(x as f32, y as f32))
                        .collect();
                    p.add(egui::Shape::closed_line(points, stroke));
                }
            }
            p.text(
                button.rect.center_bottom() - vec2(0., 4.),
                egui::Align2::CENTER_BOTTOM,
                &name,
                FontId::proportional(11.),
                color,
            );
            button.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name)
            });
            if button.clicked() {
                *value = token.into();
                changed = true;
            }
        }
    });
    changed
}
