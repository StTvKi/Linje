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
    setting(ui, key, name, val, options, inherited, None)
}

pub(super) fn setting(
    ui: &mut Ui,
    key: &str,
    name: &str,
    val: &mut String,
    options: &[&str],
    inherited: Option<(&str, &str)>,
    values: Option<&source::values::Values>,
) -> bool {
    let mut changed = false;
    let font = matches!(key, "body" | "headings");
    let fallback = match key {
        "offset" | "rotation" | "radius" | "text rotation" => "0",
        _ if key.starts_with("pdf ") => "",
        "widths" => tr("Equal shares", "Like andeler"),
        "columns" => "1",
        "font" => "11",
        "body" => source::fonts::HELVETICA.name,
        "border width" | "accent width" | "image height" => "Auto",
        "margin" => "18",
        "space" | "gap" => "6",
        "border" | "accent" | "fill" | "gradient" | "path" => tr("None", "Ingen"),
        "repeat" => "1, 1",
        "border style" | "line style" => actions::choice("solid"),
        "anchor" => actions::choice("top left"),
        "fit" => actions::choice("contain"),
        "opacity" => "100%",
        "text direction" => actions::choice("horizontal"),
        "accent side" => actions::choice("left"),
        _ => tr("Automatic", "Automatisk"),
    };
    let hint = inherited.map_or(fallback, |(hint, _)| hint);
    let chips = matches!(key, "text direction" | "accent side");
    let options_only = matches!(
        key,
        "mode"
            | "orientation"
            | "line style"
            | "anchor"
            | "align"
            | "valign"
            | "border style"
            | "fit"
            | "columns"
    );
    ui.push_id(key, |ui| {
        let label = ui
            .horizontal(|ui| {
                let label = ui.label(name);
                if chips && val.starts_with('$') {
                    ui.weak(val.as_str());
                }
                if let Some((source, _)) = inherited {
                    let reset = if val.is_empty() {
                        source.to_owned()
                    } else {
                        tr_format!("× restores {source}", "× henter {source}")
                    };
                    if !val.is_empty() || chips {
                        ui.add(egui::Label::new(RichText::new(&reset).small().weak()).truncate())
                            .on_hover_text(reset);
                    }
                }
                label
            })
            .inner;
        let raw = if val.is_empty() {
            inherited.map_or("", |(_, raw)| raw)
        } else {
            val.as_str()
        };
        let effective = values.and_then(|v| v.resolve(raw).ok()).unwrap_or(raw);
        let tint = matches!(key, "ink" | "fill" | "border" | "accent")
            .then(|| source::values::swatch(effective));
        let selected = if effective.is_empty() {
            options.first()
        } else {
            options.iter().find(|s| s.eq_ignore_ascii_case(effective))
        };
        ui.horizontal(|ui| {
            if let Some(rgb) = tint {
                changed |= color_menu(ui, key, label.id, rgb, val, values);
            }
            let closed = options_only
                && (val.is_empty() || options.contains(&val.as_str()) || val.starts_with('$'));
            let gap = ui.spacing().item_spacing.x;
            let reset = key != "line style";
            // Budget the full buttons, including horizontal theme padding, so
            // a dropdown never widens subsequent rows or crowds the preview.
            let reset_width = 2. * ui.spacing().button_padding.x + 10.;
            let menu_width = 2. * ui.spacing().button_padding.x + ui.spacing().icon_width + gap;
            let w = (ui.available_width() - if reset { reset_width + gap } else { 0. }).max(62.);
            let has_menu = !options.is_empty() || font;
            if chips {
                ui.allocate_ui_with_layout(
                    vec2(w, 24.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 3.;
                        let width = ((w + 3.) / options.len() as f32 - 3.).floor().min(142.);
                        for &token in options {
                            let mut title = actions::choice(token).to_owned();
                            if let Some(first) = title.get_mut(..1) {
                                first.make_ascii_uppercase();
                            }
                            let button = ui.add_sized(
                                [width, 25.],
                                egui::Button::selectable(selected == Some(&token), title),
                            );
                            if button.labelled_by(label.id).clicked() {
                                *val = token.into();
                                changed = true;
                            }
                        }
                    },
                );
            } else {
                if !closed {
                    let edit = egui::TextEdit::singleline(val)
                        .hint_text(hint)
                        .desired_width(w - if has_menu { menu_width + gap } else { 0. });
                    changed |= ui.add(edit).labelled_by(label.id).changed();
                }
                if has_menu {
                    let current = if val.is_empty() {
                        hint
                    } else {
                        actions::choice(val)
                    };
                    let menu = egui::ComboBox::from_id_salt("choices")
                        .width(if closed { w } else { menu_width })
                        .truncate()
                        .selected_text(if closed { current } else { "" })
                        .show_ui(ui, |ui| {
                            shared_choices(ui, key, val, values, &mut changed);
                            for &s in options {
                                if ui.selectable_label(val == s, actions::choice(s)).clicked() {
                                    *val = s.into();
                                    changed = true;
                                    ui.close();
                                }
                            }
                            if font {
                                ui.set_min_width(195.);
                                let names: Vec<_> = source::fonts::names().collect();
                                let h = ui.spacing().interact_size.y;
                                egui::ScrollArea::vertical().max_height(230.).show_rows(
                                    ui,
                                    h,
                                    names.len(),
                                    |ui, rows| {
                                        for &s in &names[rows] {
                                            if ui.selectable_label(val == s, s).clicked() {
                                                *val = s.into();
                                                changed = true;
                                                ui.close();
                                            }
                                        }
                                    },
                                );
                            }
                        });
                    menu.response.labelled_by(label.id).on_hover_text(name);
                }
            }
            if reset
                && ui
                    .add_enabled(
                        !val.is_empty(),
                        egui::Button::new("×").min_size(vec2(reset_width, 20.)),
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
        if key == "text direction" {
            ui.weak(tr(
                "Vertical stacks upright letters from top to bottom.",
                "Ved loddrett tekst står bokstavene oppreist og leses ovenfra og ned.",
            ));
        }
    });
    changed
}

fn color_menu(
    ui: &mut Ui,
    key: &str,
    label: egui::Id,
    rgb: Option<source::Color>,
    val: &mut String,
    values: Option<&source::values::Values>,
) -> bool {
    let mut changed = false;
    let tint = rgb.map_or(Color32::TRANSPARENT, |[r, g, b]| Color32::from_rgb(r, g, b));
    let button = egui::Button::new("")
        .min_size(vec2(24., 22.))
        .fill(tint)
        .stroke((1., chrome::secondary_ink(ui)));
    let menu = ark_desktop::toolbar::menu_button(ui, button, |ui| {
        egui::ScrollArea::vertical()
            .max_height(320.)
            .show(ui, |ui| {
                let reset = if key == "ink" { "auto" } else { "none" };
                if ui.button(actions::choice(reset)).clicked() {
                    *val = reset.into();
                    changed = true;
                    ui.close();
                }
                shared_choices(ui, key, val, values, &mut changed);
                ui.separator();
                if let Some(token) = actions::palette(ui) {
                    *val = token.into();
                    changed = true;
                    ui.close();
                }
            });
    });
    let c = menu.response.rect.center();
    let ink = if rgb.is_none() {
        ui.visuals().text_color()
    } else if tint.intensity() > 0.5 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    ui.painter().add(egui::Shape::line(
        vec![c + vec2(-4., -2.), c + vec2(0., 2.), c + vec2(4., -2.)],
        Stroke::new(1.5, ink),
    ));
    menu.response
        .labelled_by(label)
        .on_hover_text(tr("Pick a color", "Velg en farge"));
    changed
}

fn shared_choices(
    ui: &mut Ui,
    key: &str,
    val: &mut String,
    values: Option<&source::values::Values>,
    changed: &mut bool,
) {
    if let Some(values) = values {
        for def in values.iter().filter(|v| v.fits(key, false)) {
            if ui
                .selectable_label(val == &def.name, format!("{} · {}", def.name, def.value))
                .clicked()
            {
                val.clone_from(&def.name);
                *changed = true;
                ui.close();
            }
        }
    }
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

pub(super) fn dimensions(
    ui: &mut Ui,
    part: &mut Part,
    line: bool,
    defaults: Option<&fields::Sources>,
) -> bool {
    let mut changed = false;
    let width = if part.group.is_some() {
        tr("Width (mm or %)", "Bredde (mm eller %)")
    } else {
        tr("Width (mm)", "Bredde (mm)")
    };
    let height = if line {
        tr("Thickness (mm)", "Tykkelse (mm)")
    } else {
        tr("Height (mm)", "Høyde (mm)")
    };
    if !part.get("size").is_empty() {
        return pair(
            ui,
            part.props.get_mut("size").unwrap(),
            "size",
            [tr("Width (mm)", "Bredde (mm)"), height],
        );
    }
    // Defaults size the group itself. Its members follow the group layout.
    let defaults = defaults.filter(|_| part.group.is_none());
    let width_hint = defaults.and_then(|s| s.hint(None, "", "width"));
    let height_hint = defaults.and_then(|s| s.hint(None, "", "height"));
    let row = part.group == Some(Kind::Row);
    if row {
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(!part.weighted, tr("Width", "Bredde"))
                .clicked()
                && part.weighted
            {
                part.follow_row("width");
                changed = true;
            }
            if ui
                .selectable_label(part.weighted, tr("Proportional", "Proporsjonal"))
                .clicked()
                && !part.weighted
            {
                part.follow_row("width");
                part.weighted = true;
                part.props.insert("weight".into(), "1".into());
                changed = true;
            }
        });
        ui.weak(if part.weighted {
            tr(
                "A share of 2 gets twice as much free space as a share of 1.",
                "Andel 2 får dobbelt så mye av den ledige bredden som andel 1.",
            )
        } else {
            tr(
                "Leave width empty to follow the row distribution.",
                "La bredden stå tom for å følge radens fordeling.",
            )
        });
    }
    if part.weighted {
        changed |= input(
            ui,
            "weight",
            tr("Share of free width", "Andel av ledig bredde"),
            part.props.entry("weight".into()).or_default(),
            &["1", "2", "3"],
        );
    } else {
        let options: &[&str] = if part.group.is_some() {
            &["auto", "25%", "33%", "50%", "75%", "100%"]
        } else {
            &["auto"]
        };
        changed |= field(
            ui,
            "width",
            width,
            part.props.entry("width".into()).or_default(),
            options,
            row.then_some(tr("Row distribution", "Radens fordeling"))
                .or(width_hint.as_deref())
                .map(|s| (s, "")),
        );
    }
    changed |= field(
        ui,
        "height",
        height,
        part.props.entry("height".into()).or_default(),
        if line {
            actions::THICKNESSES
        } else {
            &["auto"]
        },
        row.then_some(tr("Row height", "Radens høyde"))
            .or(height_hint.as_deref())
            .or(line.then_some("0.5"))
            .map(|s| (s, "")),
    );
    changed
}

pub(super) fn placement(ui: &mut Ui, part: &mut Part, measured: Option<source::Rect>) -> bool {
    let mut changed = false;
    if part.group == Some(Kind::Layers) {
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
    } else if part.group.is_none() {
        ui.add_space(5.);
        ui.separator();
        ui.strong(tr("Placement", "Plassering"));
        let fixed = part.positioning;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(!fixed, tr("Automatic flow", "Automatisk flyt"))
                .clicked()
                && fixed
            {
                part.positioning = false;
                for key in ["x", "y", "at"] {
                    part.props.entry(key.into()).or_default().clear();
                }
                changed = true;
            }
            if ui
                .selectable_label(fixed, tr("Set position", "Angi posisjon"))
                .clicked()
                && !fixed
            {
                part.positioning = true;
                if let Some(r) = measured {
                    let mm = |v: f64| (v / source::MM * 10000.).round() / 10000.;
                    let (x, y) = (mm(r.x), mm(r.y));
                    part.props.insert("x".into(), x.to_string());
                    part.props.insert("y".into(), y.to_string());
                    changed = true;
                }
            }
        });
        let labels = [
            tr("From left (mm)", "Fra venstre (mm)"),
            tr("From top (mm)", "Fra toppen (mm)"),
        ];
        if fixed && !part.get("at").is_empty() {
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
