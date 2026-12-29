//! Document and paragraph adjustments in Writer's advanced layout panel.
use super::*;
use crate::document::PageLayout;

// Keep intermediate drag positions out of undo, recovery and Auto Save.
// Each tab owns its drafts. A key press or a typed value commits directly.
#[derive(Default)]
struct Adjustment {
    drag: Option<i16>,
    typing: Option<egui::Id>,
}

impl Adjustment {
    fn slider(
        &mut self,
        ui: &mut egui::Ui,
        value: &mut i16,
        title: &str,
        levels: [(&str, &str); 5],
    ) -> bool {
        let mut step = self.drag.unwrap_or((*value).clamp(-2, 2));
        let (name, hint) = levels[(step + 2) as usize];
        let label = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                let label = ui.label(title).on_hover_text(hint);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(name)
                            .size(12.)
                            .color(chrome::color("muted", ui.visuals().dark_mode)),
                    )
                    .on_hover_text(hint);
                });
                label
            })
            .inner;
        let (slider, reset) = slider_rail(
            ui,
            label.id,
            &mut step,
            -2..=2,
            1.,
            tr(
                "Double-click to return to the middle.",
                "Dobbeltklikk for å gå tilbake til midten.",
            ),
        );

        let changed = if reset {
            self.drag = None;
            std::mem::take(value) != 0
        } else {
            self.commit(&slider, step, value)
        };
        ui.scope(|ui| {
            // Captions do not need the hit area of a slider.
            ui.spacing_mut().interact_size.y = 0.;
            ui.horizontal(|ui| {
                help(ui, levels[0].0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    help(ui, levels[4].0);
                });
            });
        });
        if ui.clip_rect().height() >= 450. {
            help(ui, hint);
        }
        changed
    }

    fn commit(&mut self, response: &egui::Response, shown: i16, value: &mut i16) -> bool {
        if response.dragged() {
            self.drag = Some(shown);
            return false;
        }
        let released = self.drag.take().is_some() && response.drag_stopped();
        if (released || response.changed()) && shown != *value {
            *value = shown;
            return true;
        }
        false
    }

    // DragValue parses its existing text on focus loss even when the user
    // only inspected it. Explicitly entering the inherited value is different:
    // that creates an override, including when the document is already at 0%.
    fn entered_value(&mut self, number: &egui::Response, parsed: bool) -> bool {
        if number.gained_focus() {
            self.typing = None;
        }
        if (number.has_focus() || number.lost_focus())
            && number.ctx.input(|i| {
                i.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Text(_)
                            | egui::Event::Paste(_)
                            | egui::Event::Cut
                            | egui::Event::Key {
                                key: egui::Key::Backspace | egui::Key::Delete,
                                pressed: true,
                                ..
                            }
                    )
                })
            })
        {
            self.typing = Some(number.id);
        }
        if number.has_focus() {
            return false;
        }
        self.typing.take() == Some(number.id) && parsed
    }
}

// Both groups use the same full-width rail and release gesture. Mark
// zero explicitly even for a percentage with an asymmetric range.
fn slider_rail(
    ui: &mut egui::Ui,
    label: egui::Id,
    value: &mut i16,
    range: std::ops::RangeInclusive<i16>,
    unit: f64,
    hint: &str,
) -> (egui::Response, bool) {
    let (lo, hi) = (*range.start(), *range.end());
    // Expose percentages to keyboard and accessibility clients in the
    // same units as the editable number, not the stored integer tenths.
    let mut position = f64::from(*value) * unit;
    let slider = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = ui.available_width();
            ui.add(
                egui::Slider::new(&mut position, f64::from(lo) * unit..=f64::from(hi) * unit)
                    .step_by(unit)
                    .smart_aim(false)
                    .suffix(if unit == 1. { "" } else { " %" })
                    .show_value(false),
            )
            .labelled_by(label)
            .on_hover_text(hint)
        })
        .inner;
    *value = (position / unit).round() as i16;
    let reset = slider.enabled()
        && slider.contains_pointer()
        && ui.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
        });
    let rail = slider.rect.x_range().shrink(slider.rect.height() * 0.35);
    for stop in [lo, lo / 2, 0, hi / 2, hi] {
        let offset = f32::from(stop - lo) / f32::from(hi - lo);
        if stop != *value {
            ui.painter().circle_filled(
                egui::pos2(
                    egui::lerp(rail.min..=rail.max, offset),
                    slider.rect.center().y,
                ),
                if stop == 0 { 2.5 } else { 1.5 },
                chrome::color("muted", ui.visuals().dark_mode),
            );
        }
    }
    (slider, reset)
}

#[derive(Clone, Copy)]
pub struct LocalSpacing {
    pub first: usize,
    pub count: usize,
    pub headings: usize,
    pub overrides: usize,
    pub value: Option<i16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpacingEdit {
    Enable,
    Inherit,
    Override(i16),
}

#[derive(Default)]
pub(super) struct Controls {
    local: Adjustment,
    balance: Adjustment,
    fine: Adjustment,
    body: Adjustment,
    headings: Adjustment,
}

fn reset_arrow(ui: &mut egui::Ui, enabled: bool, label: &str) -> egui::Response {
    let response = ui.add_enabled(
        enabled,
        egui::Button::new(ActionIcon::Reset.atom())
            .min_size(egui::Vec2::splat(CONTROL_HEIGHT))
            .frame(false),
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label));
    response.on_hover_text(label)
}

// Numeric rows place the frameless arrow just to the right of the value.
pub(super) fn field_reset(ui: &mut egui::Ui, enabled: bool, hint: &str) -> egui::Response {
    let width = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 4.;
    let button = reset_arrow(ui, enabled, hint);
    // Leave room for “Avsnittsavstand” even at the minimum panel width.
    ui.spacing_mut().item_spacing.x = if width < 220. { 6. } else { gap };
    ui.spacing_mut().interact_size.x = (width - 134.).clamp(58., MEASURE_WIDTH);
    button
}

impl Controls {
    pub(super) fn pagination(
        &mut self,
        ui: &mut egui::Ui,
        layout: &mut PageLayout,
        feedback: PageFillFeedback,
        adjusted_paragraphs: Option<usize>,
    ) -> bool {
        let mut changed = self.balance.slider(
            ui,
            &mut layout.pagination_balance,
            tr("Page fill", "Sidefylling"),
            [
                (
                    tr("Keep together", "Hold samlet"),
                    tr(
                        "Move whole paragraphs to the next page even if large gaps remain.",
                        "Flytt hele avsnitt til neste side selv om det gir store tomrom.",
                    ),
                ),
                (
                    tr("Fewer splits", "Færre delinger"),
                    tr(
                        "Keep short paragraphs together and split fewer lists and tables.",
                        "Hold korte avsnitt samlet og del lister og tabeller sjeldnere.",
                    ),
                ),
                (
                    tr("Standard", "Standard"),
                    tr(
                        "Balance page fill against the cost of splitting related passages.",
                        "Vei tomrom mot delinger og hold beslektet innhold samlet.",
                    ),
                ),
                (
                    tr("Fuller pages", "Fyll mer"),
                    tr(
                        "Split lists and tables more often to reduce blank space.",
                        "Del lister og tabeller oftere for å redusere tomrom.",
                    ),
                ),
                (
                    tr("Fill pages", "Fyll siden"),
                    tr(
                        "Allow splits with two items or rows per side. With fine-tuning, try smaller paragraph gaps.",
                        "Tillat deling med to punkter eller rader på hver side. Med finjustering prøves også mindre avsnittsavstand.",
                    ),
                ),
            ],
        );
        ui.separator();
        let mut value = layout.fine_tuning_step();
        if self.fine.slider(
            ui,
            &mut value,
            tr("Automatic fine-tuning", "Automatisk finjustering"),
            [
                (
                    tr("Off", "Av"),
                    tr(
                        "Keep your spacing. Page fill still controls where content can split.",
                        "Behold valgte avstander. Sidefylling styrer fortsatt deling.",
                    ),
                ),
                (
                    tr("Subtle", "Forsiktig"),
                    tr(
                        "Try tiny changes to letter spacing and gaps to improve breaks.",
                        "Prøv små endringer i bokstavavstand og luft for å bedre linje- og sideskift.",
                    ),
                ),
                (
                    tr("Standard", "Standard"),
                    tr(
                        "Compare breaks. In one column, adjust line spacing up to 0.5% and shrink auto-sized images up to 1%.",
                        "Vurder brudd og avstander. I én spalte kan linjeavstanden endres opptil 0,5 % og bilder med automatisk bredde krympes opptil 1 %.",
                    ),
                ),
                (
                    tr("Enhanced", "Utvidet"),
                    tr(
                        "Stretch lines further. In one column, adjust line spacing up to 1% and shrink auto-sized images up to 3%.",
                        "Strekk linjene mer. I én spalte kan linjeavstanden endres opptil 1 % og bilder med automatisk bredde krympes opptil 3 %.",
                    ),
                ),
                (
                    tr("Strong", "Kraftig"),
                    tr(
                        "Allow visible changes. In one column, adjust line spacing up to 1.5% and shrink auto-sized images up to 5%.",
                        "Tillat synlige endringer. I én spalte kan linjeavstanden endres opptil 1,5 % og bilder med automatisk bredde krympes opptil 5 %.",
                    ),
                ),
            ],
        ) {
            layout.disable_fine_tuning = value == -2;
            layout.fine_tuning_strength = if value == -2 { 0 } else { value };
            changed = true;
        }
        help(
            ui,
            tr(
                "Manual page breaks and custom spacing are always respected.",
                "Manuelle sideskift og egne avstandsvalg respekteres alltid.",
            ),
        );
        if !changed && self.balance.drag.is_none() && self.fine.drag.is_none() {
            if let Some(count) = adjusted_paragraphs
                && !layout.disable_fine_tuning
                && feedback != PageFillFeedback::Pending
            {
                if count == 1 {
                    help(
                        ui,
                        tr(
                            "Automatic letter spacing in 1 paragraph.",
                            "Automatisk bokstavavstand i 1 avsnitt.",
                        ),
                    );
                } else {
                    help(
                        ui,
                        &tr_format!(
                            "Automatic letter spacing in {count} paragraphs.",
                            "Automatisk bokstavavstand i {count} avsnitt."
                        ),
                    );
                }
            }
            match feedback {
                PageFillFeedback::Idle => {}
                PageFillFeedback::Pending => help(ui, tr("Updating pages…", "Oppdaterer sider…")),
                PageFillFeedback::ColumnChanged(page) => help(
                    ui,
                    &tr_format!(
                        "Column break moved on page {page}.",
                        "Endret spalteskift på side {page}."
                    ),
                ),
                PageFillFeedback::Rewrapped(page) => help(
                    ui,
                    &tr_format!(
                        "First rewrap on page {page}. Same page breaks.",
                        "Nytt linjeskift på side {page}. Samme sideskift."
                    ),
                ),
                PageFillFeedback::Changed(0) => help(
                    ui,
                    tr("Same line and page breaks.", "Samme linje- og sideskift."),
                ),
                PageFillFeedback::Changed(1) => {
                    help(ui, tr("1 page break changed.", "1 sideskift endret."))
                }
                PageFillFeedback::Changed(count) => help(
                    ui,
                    &tr_format!("{count} page breaks changed.", "{count} sideskift endret."),
                ),
            }
        }
        changed
    }

    pub(super) fn tracking(&mut self, ui: &mut egui::Ui, layout: &mut PageLayout) -> bool {
        let mut changed = false;
        for (label, field, draft, range) in [
            (
                tr("Body text", "Brødtekst"),
                &mut layout.body_tracking,
                &mut self.body,
                PageLayout::BODY_TRACKING,
            ),
            (
                tr("Headings", "Overskrifter"),
                &mut layout.heading_tracking,
                &mut self.headings,
                PageLayout::HEADING_TRACKING,
            ),
        ] {
            if let Some(SpacingEdit::Override(value)) = percent_slider(
                ui,
                label,
                Some(*field),
                draft,
                range,
                SpacingEdit::Override(0),
                false,
            ) && *field != value
            {
                *field = value;
                changed = true;
            }
        }
        help(
            ui,
            tr(
                "Applies to the document. Double-click a slider to reset.",
                "Gjelder hele dokumentet. Dobbeltklikk på en glidebryter for å nullstille.",
            ),
        );
        changed
    }

    pub(super) fn local(
        &mut self,
        ui: &mut egui::Ui,
        local: Option<LocalSpacing>,
    ) -> Option<SpacingEdit> {
        let Some(local) = local else {
            self.local = Adjustment::default();
            help(
                ui,
                tr(
                    "Place the cursor in a paragraph or heading to adjust its letter spacing.",
                    "Sett markøren i et avsnitt eller en overskrift for å endre bokstavavstanden der.",
                ),
            );
            return None;
        };
        let count = local.count;
        let title = match (count, local.headings) {
            (1, 0) => tr("Current paragraph", "Gjeldende avsnitt").to_string(),
            (1, _) => tr("Current heading", "Gjeldende overskrift").to_string(),
            (_, 0) => tr_format!("{count} paragraphs", "{count} avsnitt"),
            (_, n) if n == count => tr_format!("{count} headings", "{count} overskrifter"),
            _ => tr_format!("{count} selected blocks", "{count} markerte tekstdeler"),
        };
        ui.label(title);
        let range = if local.headings == count {
            PageLayout::HEADING_TRACKING
        } else {
            PageLayout::BODY_TRACKING
        };
        let mut enabled = local.overrides > 0;
        let mixed = local.value.is_none() || enabled && local.overrides < count;
        let partial = enabled && local.overrides < count;
        help(
            ui,
            if mixed {
                tr(
                    "Mixed values. Changes apply to the selection.",
                    "Ulike verdier. Endringer gjelder hele utvalget.",
                )
            } else if enabled {
                tr("Manually adjusted.", "Manuelt justert.")
            } else {
                tr("Follows the document.", "Følger dokumentet.")
            },
        );
        let mut edit = None;
        ui.push_id(("local-spacing", local.first, count), |ui| {
            if ui
                .add(
                    egui::Checkbox::new(
                        &mut enabled,
                        tr("Custom letter spacing", "Egen bokstavavstand"),
                    )
                    .indeterminate(partial),
                )
                .changed()
            {
                edit = Some(if enabled {
                    SpacingEdit::Enable
                } else {
                    SpacingEdit::Inherit
                });
            }
            // Inherited and explicit zero are distinct states. The rail
            // stays in place and dragging it creates an override directly.
            let adjustment = percent_slider(
                ui,
                tr("Spacing", "Avstand"),
                local.value,
                &mut self.local,
                range,
                SpacingEdit::Inherit,
                local.overrides < count,
            );
            if adjustment != Some(SpacingEdit::Inherit) || local.overrides > 0 {
                edit = adjustment.or(edit);
            }
            if !mixed && local.overrides > 0 && local.value == Some(0) {
                help(
                    ui,
                    tr(
                        "0% keeps normal letter spacing even when fine-tuning is on.",
                        "0 % låser normal bokstavavstand selv når finjustering er på.",
                    ),
                );
            }
            if local.overrides > 0
                && ActionIcon::Reset
                    .button(
                        ui,
                        tr("Follow document", "Følg dokumentet"),
                        tr(
                            "Remove local letter spacing and allow automatic adjustments",
                            "Fjern egen bokstavavstand og tillat automatisk finjustering",
                        ),
                    )
                    .clicked()
            {
                edit = Some(SpacingEdit::Inherit);
            }
        });
        edit
    }
}

fn percent_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: Option<i16>,
    draft: &mut Adjustment,
    range: std::ops::RangeInclusive<i16>,
    reset: SpacingEdit,
    inherited: bool,
) -> Option<SpacingEdit> {
    let mixed = value.is_none();
    let mut field = value.unwrap_or_default();
    let mut step = draft
        .drag
        .unwrap_or(field)
        .clamp(*range.start(), *range.end());
    let hint = if reset == SpacingEdit::Inherit {
        tr(
            "Double-click to follow the document.",
            "Dobbeltklikk for å følge dokumentet.",
        )
    } else {
        tr(
            "Double-click to reset to 0%.",
            "Dobbeltklikk for å nullstille.",
        )
    };
    let (label, number, typed, parsed) = ui
        .horizontal(|ui| {
            let label = ui.label(label);
            let (number, typed, parsed) = ui
                .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().interact_size.x = MEASURE_WIDTH;
                    let percent = |v: i16| f64::from(v) / 10.;
                    let mut shown = percent(step);
                    let valid = std::cell::Cell::new(false);
                    let mut input = egui::DragValue::new(&mut shown)
                        .range(percent(*range.start())..=percent(*range.end()))
                        .speed(0.1)
                        .fixed_decimals(1)
                        .update_while_editing(false)
                        .custom_parser(|text| {
                            let parsed = text
                                .trim()
                                .trim_end_matches('%')
                                .trim()
                                .replace(',', ".")
                                .replace('−', "-")
                                .parse::<f64>()
                                .ok()
                                .filter(|v| v.is_finite());
                            valid.set(parsed.is_some());
                            parsed
                        });
                    if mixed && draft.drag.is_none() {
                        input = input.custom_formatter(|_, _| "—".into());
                    } else {
                        input = input.suffix(" %");
                    }
                    let response = ui.add(input).labelled_by(label.id).on_hover_text(hint);
                    (response, (shown * 10.).round() as i16, valid.get())
                })
                .inner;
            (label, number, typed, parsed)
        })
        .inner;
    let (slider, double) = slider_rail(ui, label.id, &mut step, range, 0.1, hint);
    if double || number.double_clicked() {
        number.surrender_focus();
        *draft = Adjustment::default();
        return Some(reset);
    }
    let editing_number = number.changed() || number.dragged() || number.drag_stopped();
    let (response, shown) = if editing_number {
        (&number, typed)
    } else {
        (&slider, step)
    };
    let explicit = (mixed || inherited)
        && (draft.entered_value(&number, parsed)
            || mixed && slider.drag_stopped()
            || ui.input(|i| {
                [slider.id, number.id].into_iter().any(|id| {
                    i.accesskit_action_requests(id, egui::accesskit::Action::SetValue)
                        .any(|r| matches!(r.data, Some(egui::accesskit::ActionData::NumericValue(v)) if v.is_finite()))
                })
            }));
    (draft.commit(response, shown, &mut field) || explicit).then_some(SpacingEdit::Override(field))
}
