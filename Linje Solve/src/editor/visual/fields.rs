use super::*;
pub(super) fn chart(
    ui: &mut Ui,
    rows: &[Line],
    settings: &ark_desktop::document::Settings,
    kind: &mut Plot,
    labels: &mut Vec<String>,
    hint: &mut &'static str,
) -> Result<Option<String>, &'static str> {
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(kind, Plot::Bars, tr("Bars", "Stolper"));
        ui.selectable_value(kind, Plot::Line, tr("Line", "Linje"));
        ui.selectable_value(kind, Plot::Grouped, tr("Pairs", "Par"));
    });
    let index = notebook::named(rows);
    ui.separator();
    let mut swap = None;
    let mut remove = None;
    // Split the space in the resized tool between the lists and preview.
    let list_height = (ui.available_height() * 0.44).max(103.);
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        ui.strong(tr("Results", "Resultater"));
        egui::ScrollArea::vertical()
            .id_salt("results")
            .max_height(list_height)
            .show(ui, |ui| {
                for r in rows
                    .iter()
                    .filter(|r| r.calculation() && !r.label.is_empty())
                {
                    let id = engine::key(&r.label);
                    let mut chosen = labels.iter().any(|s| engine::key(s) == id);
                    let error = notebook::bars(
                        &index,
                        labels
                            .first()
                            .map(String::as_str)
                            .into_iter()
                            .chain([r.label.as_str()]),
                    )
                    .err();
                    let response = ui.add_enabled(
                        chosen || error.is_none(),
                        egui::Checkbox::new(
                            &mut chosen,
                            format!("{}    {}", r.label, r.display_result()),
                        ),
                    );
                    if response.changed() {
                        if chosen {
                            labels.push(r.label.clone())
                        } else {
                            labels.retain(|s| engine::key(s) != id)
                        }
                    }
                    if let Some(reason) = error
                        && response.contains_pointer()
                    {
                        *hint = reason;
                    }
                }
            });
        let ui = &mut cols[1];
        ui.strong(tr("Order", "Rekkefølge"));
        egui::ScrollArea::vertical()
            .id_salt("chart-order")
            .max_height(list_height)
            .show(ui, |ui| {
                for (i, s) in labels.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            if ui.add_enabled(i > 0, egui::Button::new("↑")).clicked() {
                                swap = Some((i, i - 1));
                            }
                            if ui
                                .add_enabled(i + 1 < labels.len(), egui::Button::new("↓"))
                                .clicked()
                            {
                                swap = Some((i, i + 1));
                            }
                            if ui.button("×").clicked() {
                                remove = Some(i);
                            }
                            ui.add(egui::Label::new(s).truncate()).on_hover_text(s);
                        });
                    });
                }
            });
    });
    ui.separator();
    if let Some(i) = remove {
        labels.remove(i);
    }
    if let Some((i, j)) = swap {
        labels.swap(i, j);
    }
    if labels.is_empty() {
        if index.is_empty() {
            *hint = tr(
                "Name a result first, for example North = 45.",
                "Gi et resultat navn først, for eksempel Nord = 45.",
            );
        } else if hint.is_empty() {
            *hint = tr(
                "Select the results to include.",
                "Velg resultatene som skal være med.",
            );
        }
        return Ok(None);
    }
    let values = notebook::bars(&index, labels.iter().map(String::as_str))?;
    let mut sample = rows[0].clone();
    sample.set_chart(*kind, values)?;
    let bars = sample.bars;
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), ui.available_height().max(104.)),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 4., egui::Color32::WHITE);
    let mut rect = rect.shrink(7.);
    let captions = rect.width() / bars.len() as f32 >= 54.;
    if captions {
        rect.max.y -= 18.;
    }
    let color = |ink| {
        let [r, g, b] = ark_desktop::paper::print_color(settings.style(), ink);
        egui::Color32::from_rgb(r, g, b)
    };
    let ink = color(ark_desktop::paper::Ink::Body);
    let accent = color(ark_desktop::paper::Ink::Accent);
    let w = rect.width() / bars.len() as f32;
    let y = |v: f64| rect.bottom() - rect.height() * v as f32;
    let mut previous = None;
    for (i, b) in bars.iter().enumerate() {
        let mut x = rect.left() + (i as f32 + 0.5) * w;
        if *kind == Plot::Grouped {
            x += if i % 2 == 0 { w * 0.1 } else { -w * 0.1 };
        }
        if captions {
            let galley =
                painter.layout_no_wrap(labels[i].clone(), egui::FontId::proportional(12.), ink);
            let center = egui::pos2(rect.left() + (i as f32 + 0.5) * w, rect.bottom() + 11.);
            let clip = egui::Rect::from_center_size(center, vec2(w - 6., 19.));
            painter
                .with_clip_rect(clip)
                .galley(center - galley.size() * 0.5, galley, ink);
        }
        let pt = egui::pos2(x, y(b.end));
        if *kind == Plot::Line {
            if let Some(p) = previous {
                painter.line_segment([p, pt], (2., accent));
            }
            painter.circle_filled(pt, 3., accent);
            previous = Some(pt);
        } else {
            let area = egui::Rect::from_two_pos(
                egui::pos2(x - w * 0.35, y(b.zero)),
                egui::pos2(x + w * 0.35, pt.y),
            );
            painter.rect_filled(
                area,
                1.,
                if *kind == Plot::Grouped && i % 2 == 1 {
                    ink
                } else {
                    accent
                },
            );
        }
    }
    painter.hline(rect.x_range(), y(bars[0].zero), (1., ink));
    Ok(Some(chart_source(*kind, labels)))
}

pub(super) fn function_fields(
    ui: &mut Ui,
    name: &mut String,
    args: &mut Vec<String>,
    raw: &mut Option<String>,
    previous: &[Line],
) -> (String, bool) {
    let convert = name == "convert";
    if !convert {
        egui::ComboBox::from_id_salt("function")
            .selected_text(&*name)
            .show_ui(ui, |ui| {
                for (n, h) in engine::functions() {
                    if ui.selectable_label(n == name, n).on_hover_text(h).clicked() && n != name {
                        if name == "round" && args.len() == 2 {
                            args.pop();
                        }
                        *name = n.into();
                        if group(n) && args.first().is_some_and(String::is_empty) {
                            args.clear();
                        }
                        if !group(n) {
                            args.resize(1, String::new());
                        }
                        if n == "round" {
                            args.push("2".into());
                        }
                        *raw = None;
                    }
                }
            });
    }
    if let Some(h) = engine::hint(name) {
        ui.weak(h);
    }
    if let Some(source) = raw {
        let changed = ui
            .add(egui::TextEdit::singleline(source).desired_width(f32::INFINITY))
            .changed();
        let formula = source.clone();
        let fields = call(&formula).filter(|(n, _)| (*n == "convert") == convert);
        if ui
            .add_enabled(
                fields.is_some(),
                egui::Button::new(tr("Show fields", "Vis felt")),
            )
            .clicked()
            && let Some((n, v)) = fields
        {
            *name = n.into();
            *args = v;
            *raw = None;
        }
        return (formula, changed);
    }
    if args.is_empty() {
        ui.label(tr("Use the current group", "Bruk gjeldende gruppe"));
    }
    let from = if convert { args.get(1).cloned() } else { None };
    let mut changed = false;
    for (i, value) in args.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            let label = match (name.as_str(), i) {
                ("convert", 1) => tr("From", "Fra"),
                ("convert", 2) => tr("To", "Til"),
                ("round", 1) => tr("Decimals", "Desimaler"),
                _ => tr("Value", "Verdi"),
            };
            ui.horizontal(|ui| {
                ui.add_sized([80., 20.], egui::Label::new(label));
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(value)
                            .desired_width((ui.available_width() - 135.).max(110.)),
                    )
                    .changed();
                if convert && i > 0 {
                    ui.menu_button(tr("Units", "Enheter"), |ui| {
                        let key = ui.scope_id().with("unit-filter");
                        let mut query = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
                        ui.add(
                            egui::TextEdit::singleline(&mut query)
                                .hint_text(tr("Search units", "Søk etter enheter")),
                        );
                        let filter = query.to_lowercase();
                        ui.data_mut(|d| d.insert_temp(key, query));
                        egui::ScrollArea::vertical()
                            .max_height(210.)
                            .show(ui, |ui| {
                                for unit in units::UNITS.iter().chain(units::CODES) {
                                    if !unit.to_lowercase().contains(&filter) {
                                        continue;
                                    }
                                    if i == 2
                                        && let Some(from) = &from
                                        && (units::UNITS.contains(&from.as_str())
                                            || units::CODES.contains(&from.as_str()))
                                        && !units::compatible(from, unit)
                                    {
                                        continue;
                                    }
                                    if ui.button(*unit).clicked() {
                                        *value = (*unit).into();
                                        ui.close();
                                    }
                                }
                            });
                    });
                } else {
                    ui.menu_button(tr("Results", "Resultater"), |ui| {
                        for row in previous.iter().filter(|r| {
                            r.calculation() && r.problem.is_empty() && !r.label.is_empty()
                        }) {
                            if ui
                                .button(format!("{}   {}", row.label, row.display_result()))
                                .clicked()
                            {
                                value.clone_from(&row.label);
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
    }
    if group(name) {
        ui.horizontal(|ui| {
            if ui.button(tr("Add value", "Legg til verdi")).clicked() {
                args.push(String::new());
            }
            if ui
                .add_enabled(
                    !args.is_empty(),
                    egui::Button::new(tr("Remove last", "Fjern siste")),
                )
                .clicked()
            {
                args.pop();
            }
        });
    }
    if convert && args.len() == 3 && ui.button(tr("Swap units", "Bytt enheter")).clicked() {
        args.swap(1, 2);
    }
    let formula = format!("{}({})", name, args.join("; "));
    if ui
        .button(tr("Edit expression", "Rediger uttrykk"))
        .clicked()
    {
        *raw = Some(formula.clone());
    }
    (formula, changed)
}
