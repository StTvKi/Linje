//! Document and paragraph adjustments in Writer's advanced layout panel.
use super::*;
use crate::document::PageLayout;

// Keep intermediate drag positions out of undo, recovery and Auto Save.
// Each tab owns its drafts. A key press or a typed value commits directly.
#[derive(Default)]
struct Adjustment(Option<i16>);

impl Adjustment {
    fn slider(
        &mut self,
        ui: &mut egui::Ui,
        value: &mut i16,
        title: &str,
        left: &str,
        right: &str,
    ) -> (i16, bool) {
        let mut step = self.0.unwrap_or((*value).clamp(-2, 2));
        let label = ui.label(title);
        let slider = ui
            .scope(|ui| {
                ui.spacing_mut().slider_width = ui.available_width();
                ui.add(
                    egui::Slider::new(&mut step, -2..=2)
                        .step_by(1.)
                        .show_value(false),
                )
                .labelled_by(label.id)
                .on_hover_text(tr(
                    "Double-click to return to the middle.",
                    "Dobbeltklikk for å gå tilbake til midten.",
                ))
            })
            .inner;
        // The slider senses drags only. Read the primary double-click on
        // release without adding a click target that would steal drags.
        let reset = slider.contains_pointer()
            && ui.input(|i| {
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary)
            });
        if reset {
            step = 0;
        }
        // Show the five stops on the standard slider rail.
        let rail = slider.rect.x_range().shrink(slider.rect.height() * 0.35);
        for stop in -2..=2 {
            if stop != step {
                let x = egui::lerp(rail.min..=rail.max, f32::from(stop + 2) / 4.);
                ui.painter().circle_filled(
                    egui::pos2(x, slider.rect.center().y),
                    1.5,
                    chrome::color("muted", ui.visuals().dark_mode),
                );
            }
        }
        let changed = if reset {
            self.0 = None;
            std::mem::take(value) != 0
        } else {
            self.commit(&slider, step, value)
        };
        ui.horizontal(|ui| {
            help(ui, left);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                help(ui, right);
            });
        });
        (step, changed)
    }

    fn commit(&mut self, response: &egui::Response, shown: i16, value: &mut i16) -> bool {
        if response.dragged() {
            self.0 = Some(shown);
            return false;
        }
        let released = self.0.take().is_some() && response.drag_stopped();
        if (released || response.changed()) && shown != *value {
            *value = shown;
            return true;
        }
        false
    }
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
        let (step, mut changed) = self.balance.slider(
            ui,
            &mut layout.pagination_balance,
            tr("Page fill", "Sidefylling"),
            tr("Keep together", "Hold samlet"),
            tr("Fill pages", "Fyll siden"),
        );
        help(
            ui,
            match step {
                -2 => tr(
                    "Keep together. Move whole paragraphs to the next page even if large gaps remain.",
                    "Hold samlet. Flytt hele avsnitt til neste side selv om det gir store tomrom.",
                ),
                -1 => tr(
                    "Fewer splits. Keep short paragraphs together and split fewer lists and tables.",
                    "Færre delinger. Hold korte avsnitt samlet og del lister og tabeller sjeldnere.",
                ),
                0 => tr(
                    "Standard. Balance page fill against splitting text and tables.",
                    "Standard. Vei tomrom mot deling av tekst og tabeller.",
                ),
                1 => tr(
                    "Fuller pages. Split lists and tables more often to reduce blank space.",
                    "Fyll mer. Del lister og tabeller oftere for å redusere tomrom.",
                ),
                _ => tr(
                    "Fill pages. Allow splits with only two items or rows on each side.",
                    "Fyll siden. Tillat deling med bare to punkter eller rader på hver side.",
                ),
            },
        );
        ui.separator();
        let mut value = layout.fine_tuning_step();
        let (level, adjusted) = self.fine.slider(
            ui,
            &mut value,
            tr("Automatic fine-tuning", "Automatisk finjustering"),
            tr("Off", "Av"),
            tr("Strong", "Kraftig"),
        );
        if adjusted {
            layout.disable_fine_tuning = value == -2;
            layout.fine_tuning_strength = if value == -2 { 0 } else { value };
            changed = true;
        }
        help(
            ui,
            match level {
                -2 => tr(
                    "Off. Keep your spacing. Page fill still controls where content can split.",
                    "Av. Behold valgte avstander. Sidefylling styrer fortsatt deling.",
                ),
                -1 => tr(
                    "Subtle. Try tiny changes to letter spacing and gaps to improve breaks.",
                    "Forsiktig. Prøv små endringer i bokstavavstand og luft for å bedre linje- og sideskift.",
                ),
                0 => tr(
                    "Standard. Adjust letter spacing and gaps for better line and page breaks.",
                    "Standard. Juster bokstavavstand og luft for bedre linje- og sideskift.",
                ),
                1 => tr(
                    "Enhanced. Vary letter spacing and gaps more to save lines.",
                    "Utvidet. Varier bokstavavstand og luft mer for å spare linjer.",
                ),
                _ => tr(
                    "Strong. Allow visible changes to letter spacing and smaller paragraph gaps.",
                    "Kraftig. Tillat synlige endringer i bokstavavstand og mindre luft mellom avsnitt.",
                ),
            },
        );
        help(
            ui,
            tr(
                "Manual breaks and local spacing take priority.",
                "Manuelle sideskift og lokale valg har forrang.",
            ),
        );
        if !changed && self.balance.0.is_none() && self.fine.0.is_none() {
            if let Some(count) = adjusted_paragraphs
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
        ui.separator();
        let mut changed = ui
            .horizontal(|ui| {
                ui.label(
                    RichText::new(tr("Letter spacing", "Bokstavavstand"))
                        .font(setting_heading_font(ui)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    reset_arrow(
                        ui,
                        layout.body_tracking != 0 || layout.heading_tracking != 0,
                        tr(
                            "Reset body text and heading spacing",
                            "Nullstill bokstavavstand for brødtekst og overskrifter",
                        ),
                    )
                    .clicked()
                })
                .inner
            })
            .inner;
        if changed {
            layout.body_tracking = 0;
            layout.heading_tracking = 0;
        }
        for (label, field, draft, range, hint) in [
            (
                tr("Body text", "Brødtekst"),
                &mut layout.body_tracking,
                &mut self.body,
                PageLayout::BODY_TRACKING,
                tr(
                    "Reset body text letter spacing",
                    "Nullstill bokstavavstand for brødtekst",
                ),
            ),
            (
                tr("Headings", "Overskrifter"),
                &mut layout.heading_tracking,
                &mut self.headings,
                PageLayout::HEADING_TRACKING,
                tr(
                    "Reset heading letter spacing",
                    "Nullstill bokstavavstand for overskrifter",
                ),
            ),
        ] {
            if let Some(SpacingEdit::Override(value)) = percent_field(
                ui,
                label,
                Some(*field),
                draft,
                range,
                hint,
                (*field != 0).then_some(SpacingEdit::Override(0)),
            ) {
                *field = value;
                changed = true;
            }
        }
        help(
            ui,
            tr(
                "Drag a value or click to type. Double-click to reset. Negative values bring letters closer together.",
                "Dra i tallet eller klikk for å skrive. Dobbeltklikk for å nullstille. Negative verdier gir tettere bokstaver.",
            ),
        );
        changed
    }

    pub(super) fn local(
        &mut self,
        ui: &mut egui::Ui,
        local: Option<LocalSpacing>,
    ) -> Option<SpacingEdit> {
        ui.separator();
        let Some(local) = local else {
            self.local.0 = None;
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
        ui.label(RichText::new(title).font(setting_heading_font(ui)));
        let range = if local.headings == count {
            PageLayout::HEADING_TRACKING
        } else {
            PageLayout::BODY_TRACKING
        };
        let mut enabled = local.overrides > 0;
        let mixed = local.value.is_none() || enabled && local.overrides < count;
        let partial = enabled && local.overrides < count;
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
            if enabled {
                edit = percent_field(
                    ui,
                    tr("Spacing", "Avstand"),
                    local.value,
                    &mut self.local,
                    range,
                    tr(
                        "Use document letter spacing",
                        "Bruk dokumentets bokstavavstand",
                    ),
                    Some(SpacingEdit::Inherit),
                )
                .or(edit);
            } else {
                self.local.0 = None;
            }
            if mixed {
                help(
                    ui,
                    tr(
                        "Mixed values. A new value applies to the whole selection.",
                        "Ulike verdier. En ny verdi gjelder hele utvalget.",
                    ),
                );
            } else if !enabled {
                help(
                    ui,
                    tr(
                        "Follows the document settings.",
                        "Følger dokumentinnstillingene.",
                    ),
                );
            }
        });
        edit
    }
}

fn percent_field(
    ui: &mut egui::Ui,
    label: &str,
    value: Option<i16>,
    draft: &mut Adjustment,
    range: std::ops::RangeInclusive<i16>,
    hint: &str,
    reset: Option<SpacingEdit>,
) -> Option<SpacingEdit> {
    let mut edit = None;
    setting_row(ui, label, |ui| {
        let button = field_reset(ui, reset.is_some(), hint);
        let mixed = value.is_none();
        let mut field = value.unwrap_or_default();
        let percent = |v: i16| f64::from(v) / 10.;
        let mut shown = percent(draft.0.unwrap_or(field).clamp(*range.start(), *range.end()));
        let typed_zero = std::cell::Cell::new(false);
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
                typed_zero.set(parsed == Some(0.));
                parsed
            });
        if mixed && draft.0.is_none() {
            input = input.custom_formatter(|_, _| "—".into());
        } else {
            input = input.suffix(" %");
        }
        let response = ui.add(input);
        if button.clicked() || response.double_clicked() {
            response.surrender_focus();
            draft.0 = None;
            edit = reset;
        } else if draft.commit(&response, (shown * 10.).round() as i16, &mut field)
            || mixed && typed_zero.get()
        {
            edit = Some(SpacingEdit::Override(field));
        }
        (response, edit.is_some())
    });
    edit
}
