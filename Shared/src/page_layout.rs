mod flow;
pub use flow::{LocalSpacing, SpacingEdit};

use crate::locale::{pick as tr, tr_format};
use eframe::egui::{
    self, RichText, TextBuffer,
    text::{CCursor, CCursorRange, LayoutJob},
};

use crate::{
    Action, chrome,
    document::{
        AutomaticValue, ContentsDepth, DocumentStyle, FieldPosition, Heading1Break, LayoutMeasure,
        MarginFields, PaperSize, Settings,
    },
    paper::{MarginIssue, MarginWarning, MarginWarnings},
};

pub fn title() -> &'static str {
    tr("Layout & Export", "Oppsett og eksport")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Layout,
    TitlePage,
    ContentsTitle,
}

use crate::preferences::{ProofingLanguage, language_picker};
use chrome::{CONTROL_HEIGHT, setting_row};
const SELECT_WIDTH: f32 = 120.0;
const MEASURE_WIDTH: f32 = 72.0;
const SCROLL_GUTTER: i8 = 9;
const SECTION_INSET: i8 = 12;
const SUBSECTION_PADDING: i8 = 4;

/// Match the text and focus treatment of a regular button, even when the
/// symbol font varies between platforms.
#[derive(Clone, Copy)]
pub(crate) enum ActionIcon {
    #[cfg(feature = "pdf-covers")]
    Folder,
    #[cfg(feature = "pdf-covers")]
    External,
    Navigate,
    Reset,
    Formats,
    Export,
}

impl ActionIcon {
    const SIZE: f32 = 16.;

    fn atom(self) -> egui::Atom<'static> {
        egui::Atom::paint(egui::Vec2::splat(Self::SIZE), move |ui, args| {
            let center = args.rect.center();
            let stroke = egui::Stroke::new(1.35, args.fallback_text_color);
            let line = |points: &[(f32, f32)]| {
                ui.painter().add(egui::Shape::line(
                    points
                        .iter()
                        .map(|&(x, y)| center + egui::vec2(x, y))
                        .collect(),
                    stroke,
                ));
            };
            match self {
                #[cfg(feature = "pdf-covers")]
                Self::Folder => {
                    line(&[
                        (-6., 5.),
                        (-6., -5.),
                        (-1.5, -5.),
                        (0.5, -3.),
                        (5., -3.),
                        (5., -1.),
                    ]);
                    line(&[(-6., 5.), (-4., -1.), (7., -1.), (5., 5.), (-6., 5.)]);
                }
                #[cfg(feature = "pdf-covers")]
                Self::External => {
                    line(&[(-4.5, 4.5), (5., -5.)]);
                    line(&[(-2., -5.), (5., -5.), (5., 2.)]);
                }
                Self::Reset => {
                    let arc = (0..=24).map(|i| {
                        let angle = 2.4 - i as f32 * 5.4 / 24.;
                        center + egui::Vec2::angled(angle) * 5.5
                    });
                    ui.painter().add(egui::Shape::line(arc.collect(), stroke));
                    line(&[(-6.6, -4.6), (-5.5, -0.6), (-1.7, -2.2)]);
                }
                Self::Navigate => {
                    line(&[(-6., 0.), (5., 0.)]);
                    line(&[(0., -5.), (5., 0.), (0., 5.)]);
                }
                Self::Formats => line(&[(-4., -2.), (0., 2.), (4., -2.)]),
                Self::Export => {
                    line(&[(-6., 1.), (-6., 6.), (6., 6.), (6., 1.)]);
                    line(&[(0., 2.), (0., -6.)]);
                    line(&[(-4., -2.), (0., -6.), (4., -2.)]);
                }
            }
        })
    }

    pub(crate) fn button(self, ui: &mut egui::Ui, label: &str, hint: &str) -> egui::Response {
        ui.add(
            egui::Button::new((label, egui::Atom::grow(), self.atom()))
                .min_size(egui::vec2(ui.available_width(), 30.))
                .wrap(),
        )
        .on_hover_text(hint)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum PageFillFeedback {
    #[default]
    Idle,
    Pending,
    ColumnChanged(usize),
    Rewrapped(usize),
    Changed(usize),
}

#[derive(Default)]
pub struct PanelState {
    pub page_fill: PageFillFeedback,
    pub adjusted_paragraphs: Option<usize>,
    pub empty_source: bool,
    marker_revision: Option<u64>,
    titles: Vec<u32>,
    placed_contents: bool,
    style_open: bool,
    header_footer_open: bool,
    reveal_header_footer: bool,
    pub saved_control: crate::pdf::Metadata,
    flow: flow::Controls,
    pub local_spacing: Option<LocalSpacing>,
    pub spacing_edit: Option<SpacingEdit>,
    pub local_adjustments: usize,
    pub show_adjustments: bool,
    pub show_note_settings: bool,
    advanced_open: bool,
    advanced: DisclosureGroup<AdvancedSection>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum AdvancedSection {
    Typography,
    LetterSpacing,
    Pagination,
    LocalAdjustment,
    Margins,
    Notes,
    PdfMetadata,
}

impl PanelState {
    /// Keep open sections when reopening the panel, but discard unfinished drags.
    pub fn cancel_slider_drafts(&mut self) {
        self.flow = Default::default();
    }

    /// Only compare consecutive slider settings on the same content.
    pub fn clear_pagination_feedback(&mut self) {
        self.page_fill = PageFillFeedback::Idle;
        self.adjusted_paragraphs = None;
    }

    pub fn local_adjustment_visible(&self) -> bool {
        self.advanced_open
            && self
                .advanced
                .open
                .contains(&AdvancedSection::LocalAdjustment)
    }

    pub fn pagination_visible(&self) -> bool {
        self.advanced_open && self.advanced.open.contains(&AdvancedSection::Pagination)
    }

    pub fn sync_markers(&mut self, revision: u64, blocks: &[crate::markdown::Block]) {
        use crate::markdown::BlockKind;
        if self.marker_revision == Some(revision) {
            return;
        }
        self.marker_revision = Some(revision);
        self.titles = blocks
            .iter()
            .filter_map(crate::markdown::Block::title_number)
            .collect();
        self.placed_contents = blocks
            .iter()
            .any(|b| matches!(b.kind, BlockKind::Contents { .. }));
    }

    pub fn open_local_adjustment(&mut self) {
        self.advanced_open = true;
        self.advanced.reveal(AdvancedSection::LocalAdjustment);
    }

    pub fn open_header_footer(&mut self) {
        self.header_footer_open = true;
        self.reveal_header_footer = true;
    }
}

#[derive(Clone)]
pub struct DisclosureGroup<T> {
    open: std::collections::BTreeSet<T>,
    reveal: Option<T>,
    multiple: bool,
}

impl<T> Default for DisclosureGroup<T> {
    fn default() -> Self {
        Self {
            open: Default::default(),
            reveal: None,
            multiple: false,
        }
    }
}

impl<T: Copy + Ord + std::hash::Hash + std::fmt::Debug> DisclosureGroup<T> {
    pub fn allow_multiple(&mut self) {
        self.multiple = true;
    }
    pub fn with_open(section: T) -> Self {
        Self {
            open: [section].into(),
            ..Self::default()
        }
    }
    fn reveal(&mut self, section: T) {
        self.open.insert(section);
        self.reveal = Some(section);
    }

    pub fn section<R>(
        &mut self,
        ui: &mut egui::Ui,
        section: T,
        title: &str,
        main: bool,
        body: impl FnOnce(&mut egui::Ui) -> R,
    ) -> Option<R> {
        ui.push_id(section, |ui| {
            let open = self.open.contains(&section);
            let row = disclosure_row(ui, title, main, open);
            if row.clicked() {
                if open {
                    self.open.remove(&section);
                } else if self.multiple {
                    self.reveal(section);
                } else {
                    // An accordion can move the new row above the viewport.
                    self.reveal = self
                        .open
                        .first()
                        .is_some_and(|&prev| prev < section)
                        .then_some(section);
                    self.open.clear();
                    self.open.insert(section);
                }
                ui.ctx().request_repaint();
            }
            open.then(|| {
                let reveal = self.reveal == Some(section);
                if reveal {
                    self.reveal = None;
                }
                ui.add_space(2.0);
                let result = ui.indent("body", body).inner;
                if reveal {
                    let rect = row.rect.union(ui.min_rect());
                    if self.multiple
                        && (row.rect.top() < ui.clip_rect().top()
                            || rect.bottom() > ui.clip_rect().bottom())
                    {
                        row.scroll_to_me(Some(egui::Align::Min));
                    } else if !self.multiple && row.rect.top() < ui.clip_rect().top() {
                        row.scroll_to_me(None);
                    }
                }
                ui.add_space(4.0);
                result
            })
        })
        .inner
    }
}

pub fn disclosure_row(ui: &mut egui::Ui, title: &str, main: bool, open: bool) -> egui::Response {
    let height = if main { 30.0 } else { CONTROL_HEIGHT };
    let (rect, row) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    row.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, ui.is_enabled(), open, title)
    });

    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let widgets = &visuals.widgets;
        let border = if row.has_focus() {
            widgets.active.bg_stroke
        } else if main || row.hovered() {
            widgets.noninteractive.bg_stroke
        } else {
            egui::Stroke::NONE
        };
        let fill = if row.is_pointer_button_down_on() {
            widgets.active.weak_bg_fill
        } else if row.hovered() {
            widgets.inactive.weak_bg_fill
        } else if main {
            visuals.panel_fill
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect(
            rect,
            widgets.inactive.corner_radius,
            fill,
            border,
            egui::StrokeKind::Inside,
        );

        let font = if main {
            setting_heading_font(ui)
        } else {
            egui::TextStyle::Body.resolve(ui.style())
        };
        let left = rect.left_center()
            + egui::vec2(
                if main {
                    10.0
                } else {
                    SUBSECTION_PADDING.into()
                },
                0.0,
            );
        ui.painter().text(
            left,
            egui::Align2::LEFT_CENTER,
            title,
            font,
            visuals.text_color(),
        );

        let center = rect.right_center() - egui::vec2(13.0, 0.0);
        disclosure_arrow(ui.painter(), center, open, chrome::ink(ui, "muted"));
    }
    row
}

pub fn disclosure_arrow(
    painter: &egui::Painter,
    center: egui::Pos2,
    open: bool,
    ink: egui::Color32,
) {
    let points = if open {
        [(-3.0, -1.5), (0.0, 1.5), (3.0, -1.5)]
    } else {
        [(-1.5, -3.0), (1.5, 0.0), (-1.5, 3.0)]
    };
    painter.add(egui::Shape::line(
        points
            .into_iter()
            .map(|(x, y)| center + egui::vec2(x, y))
            .collect(),
        egui::Stroke::new(1.2_f32, ink),
    ));
}

fn setting_heading_font(ui: &egui::Ui) -> egui::FontId {
    let mut font = egui::TextStyle::Heading.resolve(ui.style());
    font.size = egui::TextStyle::Body.resolve(ui.style()).size;
    font
}

pub fn help(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(12.)
            .color(chrome::ink(ui, "muted")),
    );
}

pub fn show(
    root: &mut egui::Ui,
    options: &mut Settings,
    warnings: &MarginWarnings,
    panel: &mut PanelState,
    language: &mut Option<ProofingLanguage>,
    default_language: ProofingLanguage,
) -> (Option<Change>, Option<Action>) {
    let previous = *language;
    let (change, action) = show_panel(root, options, warnings, panel, false, |ui| {
        adaptive_row(ui, tr("Document language", "Dokumentspråk"), |ui| {
            let response = language_picker(ui, language, Some(default_language)).on_hover_text(tr(
                "Sets the spelling language and callout titles in preview and PDF. The Markdown tags stay in English.",
                "Velger språk for stavekontroll og merknadstitler i forhåndsvisning og PDF. Kodene i Markdown forblir på engelsk.",
            ));
            (response, *language != previous)
        });
    });
    (
        change.or((*language != previous).then_some(Change::Layout)),
        action,
    )
}

pub fn show_panel(
    root: &mut egui::Ui,
    options: &mut Settings,
    warnings: &MarginWarnings,
    panel: &mut PanelState,
    notebook: bool,
    product_settings: impl FnMut(&mut egui::Ui),
) -> (Option<Change>, Option<Action>) {
    let ctx = &root.ctx().clone();
    let width = (root.available_rect_before_wrap().width() * 0.38).clamp(245.0, 320.0);
    let max_width = (root.available_rect_before_wrap().width() * 0.43).clamp(245.0, 425.0);
    let frame = egui::Frame::side_top_panel(&ctx.global_style()).inner_margin(12);
    let draw = |ui: &mut egui::Ui| {
        chrome::section(ui, title());
        ui.separator();
        ui.add_space(4.0);

        let bounds = ui.available_rect_before_wrap();
        let footer = egui::Rect::from_min_max(
            egui::pos2(bounds.left(), bounds.bottom() - 42.0),
            bounds.right_bottom(),
        );
        let controls = egui::Rect::from_min_max(
            bounds.min,
            egui::pos2(
                bounds.right() + f32::from(SCROLL_GUTTER),
                footer.top() - 4.0,
            ),
        );
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("layout-controls")
                .max_rect(controls),
        );
        content.set_clip_rect(ui.clip_rect().intersect(controls));
        panel_style(&mut content);
        let changed = egui::ScrollArea::vertical()
            .id_salt("settings-scroll")
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            })
            .min_scrolled_height(0.0)
            .max_height(controls.height())
            .auto_shrink([false, false])
            .show(&mut content, |ui| {
                // The overlay scrollbar stays in the panel margin at every visibility state.
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        right: SCROLL_GUTTER,
                        ..egui::Margin::ZERO
                    })
                    .show(ui, |ui| {
                        settings(ui, options, warnings, panel, notebook, product_settings)
                    })
                    .inner
            })
            .inner;
        let mut actions = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("pdf-export")
                .max_rect(footer),
        );
        actions.set_clip_rect(ui.clip_rect().intersect(footer));
        actions.painter().hline(
            footer.x_range(),
            footer.top() + 0.5,
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        let top = footer.top() + 10.;
        let button = egui::Rect::from_min_max(egui::pos2(footer.left(), top), footer.max);
        if panel.empty_source && !options.title_page.enabled {
            actions.disable();
        }
        let export = export_button(&mut actions, button);
        ui.advance_cursor_after_rect(bounds);
        (changed, export)
    };
    chrome::Divider::Right.show(root, "page-layout", frame, width, 245.0..=max_width, draw)
}

fn export_button(ui: &mut egui::Ui, rect: egui::Rect) -> Option<Action> {
    split_export(
        ui,
        rect,
        tr("Export PDF", "Eksporter PDF"),
        egui::RectAlign::TOP_END,
        &[
            (None, "PDF", "", Action::Export),
            (
                Some(tr("Specialized PDF formats", "Spesialformater for PDF")),
                "PDF/A-2b",
                tr("Long-term archiving", "Langtidsarkivering"),
                Action::ExportArchive,
            ),
            (
                None,
                "PDF/X-4",
                tr("Professional printing", "Profesjonelt trykk"),
                Action::ExportPress,
            ),
            (
                Some(tr("Other formats", "Andre formater")),
                tr("Word Document", "Word-dokument"),
                tr("Editable DOCX file", "Redigerbar DOCX-fil"),
                Action::ExportDocx,
            ),
            (
                None,
                "Markdown",
                tr("MD file with fixed values", "MD-fil med faste verdier"),
                Action::ExportMarkdown,
            ),
        ],
    )
}

/// A main PDF action and a separate format menu. Each product owns its actions.
pub fn split_export<T: Copy>(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    label: &str,
    alignment: egui::RectAlign,
    choices: &[(Option<&str>, &str, &str, T)],
) -> Option<T> {
    let primary = choices.first()?.3;
    let width = rect.width().max(218.);
    let (main, arrow) = rect.split_left_right_at_x(rect.right() - rect.height().clamp(28., 36.));
    let pdf = ui.put(
        main,
        egui::Button::new((ActionIcon::Export.atom(), label))
            .selected(true)
            .corner_radius(egui::CornerRadius {
                nw: 4,
                sw: 4,
                ne: 0,
                se: 0,
            }),
    );
    let hint = tr("Choose export format", "Velg eksportformat");
    let toggle = ui
        .put(arrow, |ui: &mut egui::Ui| {
            // Fit the icon inside its half of the split button without taking
            // space from the label in compact toolbars.
            ui.spacing_mut().button_padding.x = (arrow.width() - ActionIcon::SIZE) / 2.;
            ui.add(
                egui::Button::new(ActionIcon::Formats.atom())
                    .selected(true)
                    .corner_radius(egui::CornerRadius {
                        nw: 0,
                        sw: 0,
                        ne: 4,
                        se: 4,
                    }),
            )
        })
        .accessible_name(hint)
        .on_hover_text(hint);
    if pdf.clicked() {
        return Some(primary);
    }
    if !ui.is_enabled() {
        return None;
    }
    let mut frame = egui::Frame::popup(ui.style())
        .inner_margin(6)
        .corner_radius(7);
    frame.shadow.offset = [0, 1];
    frame.shadow.blur = 6;
    egui::Popup::menu(&toggle)
        .accessible_name(hint)
        .align(alignment)
        .gap(5.)
        .frame(frame)
        .width(width)
        .show(|ui| {
            ui.set_width(width - frame.total_margin().sum().x);
            ui.spacing_mut().button_padding = egui::vec2(7., 6.);
            ui.spacing_mut().item_spacing.y = 3.;
            let muted = chrome::ink(ui, "muted");
            let mut choice = None;
            for &(group, title, detail, action) in choices {
                if let Some(group) = group {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.add_space(7.);
                        ui.label(RichText::new(group).size(12.).color(muted).strong());
                    });
                }
                let mut job = LayoutJob::default();
                job.append(
                    title,
                    0.,
                    egui::TextFormat::simple(
                        egui::FontId::proportional(14.),
                        ui.visuals().text_color(),
                    ),
                );
                if !detail.is_empty() {
                    job.append(
                        &format!("\n{detail}"),
                        0.,
                        egui::TextFormat::simple(egui::FontId::proportional(12.), muted),
                    );
                }
                if ui
                    .add(egui::Button::new((job, egui::Atom::grow())))
                    .clicked()
                {
                    choice = Some(action);
                    ui.close();
                }
            }
            choice
        })
        .and_then(|popup| popup.inner)
}

fn settings(
    ui: &mut egui::Ui,
    options: &mut Settings,
    warnings: &MarginWarnings,
    panel: &mut PanelState,
    notebook: bool,
    mut product_settings: impl FnMut(&mut egui::Ui),
) -> Option<Change> {
    let mut changed = false;
    let mut structure = None;
    if section_open(
        ui,
        tr("Document Style", "Dokumentstil"),
        &mut panel.style_open,
        false,
    ) {
        section_body(ui, |ui| {
            changed |= style_settings(ui, options, notebook);
            if notebook {
                ui.separator();
                product_settings(ui);
                group_heading(ui, tr("Document Structure", "Dokumentstruktur"));
                structure = notebook_structure(ui, options);
            }
        });
    }
    if section_open(
        ui,
        tr("Header & Footer", "Topptekst og bunntekst"),
        &mut panel.header_footer_open,
        std::mem::take(&mut panel.reveal_header_footer),
    ) {
        section_body(ui, |ui| {
            help(
                ui,
                tr(
                    "Type text or use + to insert page fields and PDF metadata.",
                    "Skriv tekst eller bruk + for å sette inn sidefelt og PDF-metadata.",
                ),
            );
            changed |= header_footer(ui, options, warnings, panel);
            ui.add_space(3.);
            if ActionIcon::Navigate
                .button(
                    ui,
                    tr("Edit PDF metadata", "Rediger PDF-metadata"),
                    tr(
                        "Open PDF metadata in Advanced Settings",
                        "Åpne PDF-metadata i Avanserte innstillinger",
                    ),
                )
                .clicked()
            {
                panel.advanced_open = true;
                panel.advanced.reveal(AdvancedSection::PdfMetadata);
            }
        });
    }

    ui.add_space(7.);
    let advanced = disclosure_row(
        ui,
        tr("Advanced Settings", "Avanserte innstillinger"),
        true,
        panel.advanced_open,
    );
    if advanced.clicked() {
        panel.advanced_open = !panel.advanced_open;
    }
    if panel.advanced_open {
        panel.advanced.multiple = true;
        let body = |ui: &mut egui::Ui| {
            // Align the picker label with the subsection captions, leaving
            // the hover padding outside the text column.
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: SUBSECTION_PADDING,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    if notebook {
                        changed |= notebook_language(ui, &mut options.pdf_metadata.language);
                    } else {
                        product_settings(ui);
                    }
                });
            ui.separator();
            let sections = &mut panel.advanced;
            sections.section(
                ui,
                AdvancedSection::Typography,
                tr("Typography", "Typografi"),
                false,
                |ui| changed |= typography_settings(ui, options),
            );
            sections.section(
                ui,
                AdvancedSection::LetterSpacing,
                tr("Letter spacing", "Bokstavavstand"),
                false,
                |ui| changed |= panel.flow.tracking(ui, &mut options.layout),
            );
            if !notebook {
                sections.section(
                    ui,
                    AdvancedSection::Pagination,
                    tr("Pagination", "Paginering"),
                    false,
                    |ui| {
                        if ui.clip_rect().height() < 450. {
                            ui.spacing_mut().item_spacing.y = 2.;
                        }
                        changed |= heading_break(ui, &mut options.layout.heading1_break);
                        ui.separator();
                        changed |= panel.flow.pagination(
                            ui,
                            &mut options.layout,
                            panel.page_fill,
                            panel.adjusted_paragraphs,
                        );
                    },
                );
                sections.section(
                    ui,
                    AdvancedSection::LocalAdjustment,
                    tr("Local adjustment", "Lokal justering"),
                    false,
                    |ui| {
                        panel.spacing_edit = panel.flow.local(ui, panel.local_spacing);
                        let count = panel.local_adjustments;
                        if count > 0 {
                            let label = tr_format!(
                                "Show local adjustments ({count})",
                                "Vis lokale justeringer ({count})"
                            );
                            if ActionIcon::Navigate
                                .button(
                                    ui,
                                    &label,
                                    tr(
                                        "Show paragraphs and headings in Navigator",
                                        "Vis avsnitt og overskrifter i Oversikt",
                                    ),
                                )
                                .clicked()
                            {
                                panel.show_adjustments = true;
                            }
                        }
                    },
                );
            }
            sections.section(
                ui,
                AdvancedSection::Margins,
                tr("Margins", "Marger"),
                false,
                |ui| {
                    changed |= page_margins(ui, options);
                },
            );
            if !notebook {
                sections.section(
                    ui,
                    AdvancedSection::Notes,
                    tr("Notes", "Noter"),
                    false,
                    |ui| {
                        let position = options.notes.placement.label();
                        let numbering = options.notes.numbering.label();
                        help(ui, &format!("{position} · {numbering}"));
                        if ActionIcon::Navigate
                            .button(
                                ui,
                                tr("Note Settings…", "Noteinnstillinger…"),
                                tr(
                                    "Edit placement and numbering for this document",
                                    "Endre plassering og nummerering for dokumentet",
                                ),
                            )
                            .clicked()
                        {
                            panel.show_note_settings = true;
                        }
                    },
                );
            }
            sections.section(
                ui,
                AdvancedSection::PdfMetadata,
                tr("PDF metadata", "PDF-metadata"),
                false,
                |ui| {
                    changed |= metadata_inputs(ui, &mut options.pdf_metadata, &panel.saved_control);
                },
            );
        };
        section_body(ui, body);
        if advanced.clicked() {
            advanced.scroll_to_me(Some(egui::Align::Min));
        }
    }
    structure.or(changed.then_some(Change::Layout))
}

/// Shared metrics for the layout and read-only document panels.
pub fn panel_style(ui: &mut egui::Ui) {
    let style = ui.style_mut();
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    style.spacing.interact_size.y = CONTROL_HEIGHT;
    style.spacing.item_spacing.y = 7.0;
    style.spacing.indent = SECTION_INSET.into();
    style.spacing.indent_ends_with_horizontal_line = false;
    style.visuals.indent_has_left_vline = false;
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 6.0,
        floating_width: 3.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        active_handle_opacity: 0.42,
        interact_handle_opacity: 0.65,
        ..egui::style::ScrollStyle::floating()
    };
}

pub fn panel_section(
    ui: &mut egui::Ui,
    title: &str,
    mut open: bool,
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    if section_open(ui, title, &mut open, false) {
        section_body(ui, body);
    }
    open
}

fn section_body(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(SECTION_INSET, 3))
        .show(ui, body);
}

fn section_open(ui: &mut egui::Ui, title: &str, open: &mut bool, reveal: bool) -> bool {
    ui.add_space(7.);
    let row = disclosure_row(ui, title, true, *open);
    if row.clicked() {
        *open = !*open;
    }
    if reveal || (row.clicked() && *open && row.rect.bottom() + 110. > ui.clip_rect().bottom()) {
        row.scroll_to_me(Some(egui::Align::Min));
    }
    *open
}

pub fn style_settings(ui: &mut egui::Ui, options: &mut Settings, notebook: bool) -> bool {
    let mut changed = false;
    let current = options.style_id();
    let style_label = RichText::new(tr("Style", "Stil"));
    changed |= setting_row(ui, style_label, |ui| {
        let mut changed = false;
        let combo = egui::ComboBox::from_id_salt("document-style")
            .selected_text(current.label())
            .width(SELECT_WIDTH)
            .show_ui(ui, |ui| {
                for style in DocumentStyle::ALL {
                    if ui
                        .selectable_label(style == current, style.label())
                        .clicked()
                    {
                        changed |= options.document_style != Some(style);
                        options.document_style = Some(style);
                    }
                }
            });
        (combo.response, changed)
    });
    let description = match (notebook, options.style_id()) {
        (true, DocumentStyle::Technical) => tr(
            "Compact tables for detailed calculations and measurements.",
            "Kompakte tabeller for detaljerte beregninger og målinger.",
        ),
        (true, DocumentStyle::Signature) => tr(
            "Serif headings and light rules for estimates with notes.",
            "Seriffoverskrifter og tynne streker for overslag med notater.",
        ),
        (true, DocumentStyle::Corporate) => tr(
            "Clear sans-serif headings for budgets and cost summaries.",
            "Tydelige overskrifter uten seriffer for budsjetter og kostnadsoversikter.",
        ),
        (_, style) => style.description(),
    };
    help(ui, description);

    changed |= setting_row(ui, tr("Paper size", "Papirstørrelse"), |ui| {
        let mut changed = false;
        let combo = egui::ComboBox::from_id_salt("paper-size")
            .selected_text(options.layout.paper.label())
            .width(SELECT_WIDTH)
            .show_ui(ui, |ui| {
                for paper in PaperSize::ALL {
                    changed |= ui
                        .selectable_value(&mut options.layout.paper, paper, paper.label())
                        .changed();
                }
            });
        (combo.response, changed)
    });
    changed |= ui
        .checkbox(&mut options.layout.landscape, tr("Landscape", "Liggende"))
        .changed();
    if !notebook {
        ui.separator();
        changed |= ui
            .checkbox(
                &mut options.numbered_headings,
                tr("Number headings", "Nummerer overskrifter"),
            )
            .changed();
        help(
            ui,
            tr(
                "End a heading with {-} to skip its number only.",
                "Bruk {-} til slutt for å hoppe over bare denne overskriften i nummereringen.",
            ),
        );
    }

    changed
}

fn heading_break(ui: &mut egui::Ui, mode: &mut Heading1Break) -> bool {
    let mut changed = false;
    let label = ui.label(tr(
        "Page break before Heading 1",
        "Sideskift før overskrift 1",
    ));
    let picker = egui::ComboBox::from_id_salt("heading1-break")
        .selected_text(mode.label())
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for value in [
                Heading1Break::Automatic,
                Heading1Break::Prefer,
                Heading1Break::Always,
            ] {
                changed |= ui.selectable_value(mode, value, value.label()).changed();
            }
        })
        .response
        .labelled_by(label.id);
    let hint = match mode {
        Heading1Break::Automatic => tr(
            "Writer chooses the page break.",
            "Writer velger sideskiftet.",
        ),
        Heading1Break::Prefer => tr(
            "Start a new page when the current page is at least three-quarters full.",
            "Start på ny side når minst tre firedeler av siden er fylt.",
        ),
        Heading1Break::Always => tr(
            "Start each level 1 heading on a new page.",
            "Start hver overskrift på nivå 1 på ny side.",
        ),
    };
    if ui.clip_rect().height() < 450. {
        picker.on_hover_text(hint);
    } else {
        help(ui, hint);
    }
    changed
}

fn header_footer(
    ui: &mut egui::Ui,
    options: &mut Settings,
    warnings: &MarginWarnings,
    panel: &PanelState,
) -> bool {
    let mut changed = false;
    let mut choices = automatic_fields().to_vec();
    let metadata = pdf_fields();
    choices.extend(
        metadata
            .each_ref()
            .map(|(label, token)| (*label, token.as_str())),
    );
    let title = panel
        .titles
        .iter()
        .any(|&n| options.title(n).imported().is_none())
        || (options.title_page.enabled && options.title_page.imported().is_none());
    for (name, fields, warnings) in [
        (
            tr("Header", "Topptekst"),
            &mut options.header,
            &warnings.header,
        ),
        (
            tr("Footer", "Bunntekst"),
            &mut options.footer,
            &warnings.footer,
        ),
    ] {
        ui.push_id(name, |ui| {
            group_heading(ui, name);
            ui.spacing_mut().item_spacing.y = 6.;
            for (position, value) in FieldPosition::ALL.into_iter().zip(fields.values_mut()) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.;
                    let label = ui
                        .allocate_ui_with_layout(
                            egui::vec2(54., CONTROL_HEIGHT),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(54.);
                                ui.label(position.label())
                            },
                        )
                        .inner;
                    changed |= field_input(ui, label, position.label(), value, &choices, true);
                });
            }
            changed |=
                margin_visibility(ui, fields, title, options.contents || panel.placed_contents);
            margin_warnings(ui, warnings);
        });
    }

    changed
}

pub fn pdf_metadata(ui: &mut egui::Ui, metadata: &mut crate::pdf::Metadata) -> bool {
    metadata_inputs(ui, metadata, &Default::default())
}

fn metadata_inputs(
    ui: &mut egui::Ui,
    metadata: &mut crate::pdf::Metadata,
    control: &crate::pdf::Metadata,
) -> bool {
    ui.weak(tr(
        "These fields are visible in the exported PDF.",
        "Disse feltene er synlige i eksportert PDF.",
    ));
    let mut changed = false;
    if !control.is_empty() {
        ui.weak(tr(
            "Change fields marked Binder in Linje Binder.",
            "Endre felt merket Binder i Linje Binder.",
        ));
    }
    for (key, label, value) in metadata.fields() {
        if let Some(active) = control.value(key).filter(|s| !s.is_empty()) {
            ui.label(format!("{label} · Binder"));
            ui.add(egui::Label::new(active).wrap().selectable(true));
            continue;
        }
        let label = ui.label(label);
        let hint = match key {
            "title" => tr("Automatic", "Automatisk"),
            "keywords" => tr("Separate with commas", "Skill med komma"),
            _ => "",
        };
        changed |= ui
            .add(
                egui::TextEdit::singleline(value)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY),
            )
            .labelled_by(label.id)
            .changed();
    }
    changed
}

fn notebook_language(ui: &mut egui::Ui, language: &mut String) -> bool {
    adaptive_row(ui, tr("Document language", "Dokumentspråk"), |ui| {
        let choices = [
            ("", tr("Display language", "Visningsspråk")),
            ("nb", "Norsk bokmål"),
            ("en", "English"),
        ];
        let mut changed = false;
        let combo = egui::ComboBox::from_id_salt("pdf-language")
            .selected_text(
                choices
                    .iter()
                    .find(|c| c.0 == language)
                    .map_or(language.as_str(), |c| c.1),
            )
            .width(110.)
            .show_ui(ui, |ui| {
                for (code, name) in choices {
                    changed |= ui.selectable_value(language, code.into(), name).changed();
                }
            });
        (
            combo.response.on_hover_text(tr(
                "Sets the language for PDF and Word exports.",
                "Velger språket for eksport til PDF og Word.",
            )),
            changed,
        )
    })
}

fn adaptive_row(
    ui: &mut egui::Ui,
    label: &str,
    field: impl FnOnce(&mut egui::Ui) -> (egui::Response, bool),
) -> bool {
    // Stack long labels over their control in a narrow panel.
    if ui.available_width() < 246. {
        let title = ui.label(label);
        let (response, changed) = field(ui);
        response.labelled_by(title.id);
        changed
    } else {
        setting_row(ui, label, field)
    }
}

pub fn contents_depth_picker(
    ui: &mut egui::Ui,
    depth: &mut ContentsDepth,
) -> (egui::Response, bool) {
    let before = *depth;
    let combo = egui::ComboBox::from_id_salt("contents-depth")
        .selected_text(depth.label())
        .width(SELECT_WIDTH)
        .show_ui(ui, |ui| {
            for level in ContentsDepth::ALL {
                ui.selectable_value(depth, level, level.label());
            }
        });
    (combo.response, before != *depth)
}

#[cfg(feature = "pdf-covers")]
pub fn choose_cover(
    owner: Option<&std::path::Path>,
    layout: &crate::document::PageLayout,
) -> Option<crate::document::PdfCover> {
    let path = crate::native::cover_panel()?;
    match crate::document::PdfCover::select(&path, owner, layout) {
        Ok(link) => Some(link),
        Err(error) => {
            crate::native::document_message(
                tr(
                    "Cannot use this PDF cover",
                    "Kan ikke bruke denne PDF-forsiden",
                ),
                &error.to_string(),
            );
            None
        }
    }
}

#[cfg(feature = "pdf-covers")]
pub fn cover_picker(
    target: crate::cover::folio::Target,
    ui: &mut egui::Ui,
    title: &mut crate::document::TitlePage,
    owner: Option<&std::path::Path>,
    layout: &crate::document::PageLayout,
    style: DocumentStyle,
) -> bool {
    let mut changed = false;
    if let Some(pdf) = &title.pdf {
        let name = std::path::Path::new(&pdf.path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        ui.add(egui::Label::new(format!("PDF · {name}")).truncate())
            .on_hover_text(&pdf.path);
    }
    let linje = matches!(target, crate::cover::folio::Target::Linje(_));
    let controls = |ui: &mut egui::Ui| {
        let select = if linje {
            let label = if title.pdf.is_some() {
                tr("Replace PDF", "Bytt PDF")
            } else {
                tr("Choose PDF", "Velg PDF")
            };
            ActionIcon::Folder.button(
                ui,
                label,
                tr("Choose a one-page PDF", "Velg en PDF med én side"),
            )
        } else if title.pdf.is_some() {
            ui.button(tr("Replace PDF…", "Bytt PDF…"))
        } else {
            ui.button(tr("Use PDF cover…", "Bruk PDF-forside…"))
        };
        if select.clicked()
            && let Some(link) = choose_cover(owner, layout)
        {
            title.pdf = Some(link);
            changed = true;
        }
        if let Some(link) =
            crate::cover::folio::design(ui, target, owner, layout, style, "title", &*title)
        {
            title.pdf = Some(link);
            changed = true;
        }
        if title.pdf.is_some() {
            let restore = egui::Button::new(if linje {
                tr("Use text", "Bruk tekst")
            } else {
                tr("Use generated title", "Bruk generert tittelside")
            });
            let restore = if linje {
                restore
                    .min_size(egui::vec2(ui.available_width(), 30.))
                    .wrap()
            } else {
                restore
            };
            if ui.add(restore).clicked() {
                title.pdf = None;
                changed = true;
            }
        }
    };
    if linje {
        ui.scope(controls);
    } else {
        ui.horizontal_wrapped(controls);
    }
    changed
}

fn notebook_structure(ui: &mut egui::Ui, options: &mut Settings) -> Option<Change> {
    let mut changed = ui
        .checkbox(
            &mut options.numbered_headings,
            tr("Number headings", "Nummerer overskrifter"),
        )
        .changed();
    ui.separator();
    let page = &mut options.title_page;
    changed |= ui
        .checkbox(&mut page.enabled, tr("Show title page", "Vis tittelside"))
        .changed();
    let mut title_changed = false;
    if page.enabled {
        ui.indent("title-fields", |ui| {
            title_changed |= title_field(ui, tr("Title", "Tittel"), &mut page.title, false, "");
            title_changed |= title_field(
                ui,
                tr("Subtitle", "Undertittel"),
                &mut page.subtitle,
                false,
                "",
            );
            title_changed |= title_field(
                ui,
                tr("Details", "Tilleggstekst"),
                &mut page.details,
                true,
                "",
            );
        });
    }
    ui.separator();
    changed |= ui
        .checkbox(
            &mut options.contents,
            tr("Show table of contents", "Vis innholdsfortegnelse"),
        )
        .changed();
    let mut contents_changed = false;
    if options.contents {
        ui.indent("contents-fields", |ui| {
            contents_changed = title_field(
                ui,
                tr("Contents title", "Tittel på innholdsfortegnelse"),
                &mut options.contents_title,
                false,
                crate::document::default_contents_title(),
            );
            changed |= ui
                .checkbox(
                    &mut options.contents_own_page,
                    tr(
                        "Table of contents on its own page",
                        "Innholdsfortegnelse på egen side",
                    ),
                )
                .changed();
        });
    }
    title_changed
        .then_some(Change::TitlePage)
        .or(contents_changed.then_some(Change::ContentsTitle))
        .or(changed.then_some(Change::Layout))
}

fn group_heading(ui: &mut egui::Ui, name: &str) {
    ui.add_space(6.);
    ui.label(RichText::new(name).font(setting_heading_font(ui)));
}

fn typography_settings(ui: &mut egui::Ui, options: &mut Settings) -> bool {
    let mut changed = false;
    let style = options.style();
    for (field, hint) in [
        (
            LayoutMeasure::BodySize,
            tr(
                "Reset body text size",
                "Nullstill skriftstørrelse for brødtekst",
            ),
        ),
        (
            LayoutMeasure::LineSpacing,
            tr("Reset line spacing", "Nullstill linjeavstand"),
        ),
        (
            LayoutMeasure::ParagraphGap,
            tr("Reset paragraph spacing", "Nullstill avsnittsavstand"),
        ),
    ] {
        let label = if field == LayoutMeasure::BodySize {
            tr("Body text size", "Skriftstørrelse")
        } else {
            field.label()
        };
        changed |= measure_row(
            ui,
            field,
            label,
            field.slot(&mut options.layout),
            field.style_value(style),
            Some(hint),
        );
    }
    changed
}

fn page_margins(ui: &mut egui::Ui, options: &mut Settings) -> bool {
    let mut changed = false;
    // Inherited margins adapt to the paper size and orientation.
    let page = crate::paper::Geometry::new(options);
    for (field, hint, default) in [
        (
            LayoutMeasure::Top,
            tr("Reset top margin", "Nullstill toppmarg"),
            page.top,
        ),
        (
            LayoutMeasure::Bottom,
            tr("Reset bottom margin", "Nullstill bunnmarg"),
            page.height - page.bottom,
        ),
        (
            LayoutMeasure::Left,
            tr("Reset left margin", "Nullstill venstre marg"),
            page.left,
        ),
        (
            LayoutMeasure::Right,
            tr("Reset right margin", "Nullstill høyre marg"),
            page.width - page.right,
        ),
    ] {
        changed |= measure_row(
            ui,
            field,
            field.label(),
            field.slot(&mut options.layout),
            default,
            Some(hint),
        );
    }
    changed
}

fn title_field(
    ui: &mut egui::Ui,
    title: &str,
    value: &mut String,
    multiline: bool,
    hint: &str,
) -> bool {
    let label = ui.label(title);
    let mut wrap = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let job = LayoutJob::simple(text.as_str().into(), font, ui.visuals().text_color(), width);
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    };
    let edit = if multiline {
        egui::TextEdit::multiline(value).desired_rows(3)
    } else {
        // Wrap long titles while keeping the existing single-line Enter and Tab behavior.
        egui::TextEdit::singleline(value)
            .clip_text(false)
            .layouter(&mut wrap)
    };
    ui.add(text_field(edit).hint_text(hint).id_salt(title))
        .labelled_by(label.id)
        .changed()
}

fn text_field(edit: egui::TextEdit<'_>) -> egui::TextEdit<'_> {
    edit.desired_width(f32::INFINITY)
        .min_size(egui::vec2(0.0, CONTROL_HEIGHT))
        .margin(egui::Margin::symmetric(6, 4))
}

pub fn layout_measure(
    ui: &mut egui::Ui,
    field: LayoutMeasure,
    label: &str,
    value: &mut Option<f64>,
    default: f64,
) -> bool {
    // Batch and project editors have their own explicit inheritance choices.
    measure_row(ui, field, label, value, default, None)
}

fn measure_row(
    ui: &mut egui::Ui,
    measure: LayoutMeasure,
    label: &str,
    value: &mut Option<f64>,
    default: f64,
    reset: Option<&str>,
) -> bool {
    let mut shown = value.unwrap_or(default);
    setting_row(ui, label, |ui| {
        let clicked = if let Some(hint) = reset {
            flow::field_reset(ui, value.is_some(), hint).clicked()
        } else {
            ui.spacing_mut().interact_size.x = MEASURE_WIDTH;
            false
        };
        let field = ui.add(
            egui::DragValue::new(&mut shown)
                .range(measure.range())
                .clamp_existing_to_range(false)
                .max_decimals(2)
                .suffix(measure.suffix()),
        );
        let changed = if clicked || (reset.is_some() && field.double_clicked()) {
            field.surrender_focus();
            // Inherit future style changes even if the explicit value was
            // numerically equal to the current default.
            value.take().is_some()
        } else if field.changed() {
            *value = Some(shown);
            true
        } else {
            false
        };
        (field, changed)
    })
}

pub fn margin_settings(
    ui: &mut egui::Ui,
    fields: &mut MarginFields,
    warnings: &[MarginWarning],
) -> bool {
    let metadata = pdf_fields();
    let choices = metadata
        .each_ref()
        .map(|(label, token)| (*label, token.as_str()));
    margin_settings_with_fields(ui, fields, warnings, &choices)
}

pub fn margin_settings_with_fields(
    ui: &mut egui::Ui,
    fields: &mut MarginFields,
    warnings: &[MarginWarning],
    extra: &[(&str, &str)],
) -> bool {
    let mut changed = margin_rows(ui, fields.values_mut(), extra);
    changed |= margin_visibility(ui, fields, true, true);
    margin_warnings(ui, warnings);
    changed
}

fn margin_visibility(
    ui: &mut egui::Ui,
    fields: &mut MarginFields,
    title: bool,
    contents: bool,
) -> bool {
    let mut changed = title
        && ui
            .checkbox(
                &mut fields.show_on_title_page,
                tr("Show on title page", "Vis på tittelsiden"),
            )
            .changed();
    changed |= contents
        && ui
            .checkbox(
                &mut fields.show_on_contents,
                tr("Show on table of contents", "Vis i innholdsfortegnelsen"),
            )
            .changed();
    changed
}

pub fn margin_inputs(ui: &mut egui::Ui, values: [&mut String; 3]) -> bool {
    margin_rows(ui, values, &[])
}

fn pdf_fields() -> [(&'static str, String); 8] {
    crate::pdf::Metadata::default()
        .fields()
        .map(|(key, label, _)| (label, format!("{{pdf.{key}}}")))
}

fn automatic_fields() -> [(&'static str, &'static str); 4] {
    AutomaticValue::ALL.map(|v| {
        (
            tr(
                v.label(),
                match v {
                    AutomaticValue::Date => "Dagens dato",
                    AutomaticValue::Page => "Sidetall",
                    AutomaticValue::Pages => "Totalt antall sider",
                    AutomaticValue::Filename => "Filnavn",
                },
            ),
            v.token(),
        )
    })
}

pub fn margin_rows(ui: &mut egui::Ui, values: [&mut String; 3], extra: &[(&str, &str)]) -> bool {
    let mut changed = false;
    help(
        ui,
        tr(
            "Enter text or use Insert Field for an automatic value.",
            "Skriv tekst eller velg Sett inn felt for en automatisk verdi.",
        ),
    );
    let choices: Vec<_> = automatic_fields()
        .into_iter()
        .chain(extra.iter().copied())
        .collect();
    for (position, field) in FieldPosition::ALL.into_iter().zip(values) {
        changed |= template_input(ui, position.label(), field, &choices);
    }
    changed
}

pub fn template_input(
    ui: &mut egui::Ui,
    name: &str,
    field: &mut String,
    choices: &[(&str, &str)],
) -> bool {
    let label = ui.label(name);
    field_input(ui, label, name, field, choices, false)
}

fn field_input(
    ui: &mut egui::Ui,
    label: egui::Response,
    name: &str,
    field: &mut String,
    choices: &[(&str, &str)],
    compact: bool,
) -> bool {
    let mut changed = false;
    let row_size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        row_size,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let mut insertion = None;
            let insert = tr("Insert Field", "Sett inn felt");
            let menu = ui.menu_button(if compact { "+" } else { insert }, |ui| {
                ui.set_width(if choices.len() > 4 { 150.0 } else { 132.0 });
                for &(label, token) in choices {
                    if token == "{pdf.title}" {
                        ui.separator();
                        ui.weak(tr("PDF metadata", "PDF-metadata"));
                    }
                    if chrome::menu_row(ui, label).clicked() {
                        insertion = Some(token);
                        ui.close();
                    }
                }
            });
            if compact {
                menu.response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), insert)
                });
                menu.response.on_hover_text(insert);
            }
            let mut output = text_field(egui::TextEdit::singleline(field))
                .id_salt(name)
                .show(ui);
            changed |= output
                .response
                .response
                .clone()
                .labelled_by(label.id)
                .changed();
            if let Some(token) = insertion {
                let end = field.chars().count();
                let range = output.state.cursor.char_range().map_or(end..end, |cursor| {
                    let [left, right] = cursor.sorted_cursors();
                    left.index.0.min(end)..right.index.0.min(end)
                });
                let start = range.start;
                field.delete_char_range(range.start.into()..range.end.into());
                let inserted = field.insert_text(token, start.into());
                let cursor = CCursor::new(start + inserted);
                output
                    .state
                    .cursor
                    .set_char_range(Some(CCursorRange::one(cursor)));
                output.state.store(ui.ctx(), output.response.id);
                output.response.request_focus();
                changed = true;
            }
        },
    );
    changed
}
fn margin_warnings(ui: &mut egui::Ui, warnings: &[MarginWarning]) {
    for warning in warnings {
        let issue = match warning.issue {
            MarginIssue::Overlap(a, b) => {
                tr_format!(
                    "{} and {} overlap",
                    "{} og {} overlapper",
                    a.label(),
                    b.label().to_lowercase()
                )
            }
            MarginIssue::OutsideMargins(field) => {
                tr_format!(
                    "{} extends beyond the margins",
                    "{} går utenfor margene",
                    field.label()
                )
            }
        };
        ui.label(
            RichText::new(format!("{issue} (page {}).", warning.page))
                .small()
                .color(ui.visuals().warn_fg_color),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(output: &egui::FullOutput, value: &str) -> Option<egui::Rect> {
        output.shapes.iter().rev().find_map(|item| {
            let egui::Shape::Text(text) = &item.shape else {
                return None;
            };
            let rect = text.galley.rect.translate(text.pos.to_vec2());
            (text.galley.text() == value && item.clip_rect.contains_rect(rect)).then_some(rect)
        })
    }

    #[test]
    fn translated_labels_leave_space_before_the_control() {
        for (dark, width) in [(false, 256.), (true, 220.)] {
            let ctx = egui::Context::default();
            chrome::install(&ctx, dark);
            crate::fonts::install_fonts(&ctx);
            let mut bounds = egui::Rect::NOTHING;
            let output = crate::desktop::test_frame(&ctx, egui::RawInput::default(), |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.x = 1.;
                    setting_row(ui, "Nummerer overskrifter", |ui| {
                        let response = egui::ComboBox::from_id_salt("numbered")
                            .width(119.)
                            .selected_text("Av")
                            .show_ui(ui, |_| {})
                            .response;
                        bounds = response.rect;
                        (response, false)
                    });
                });
            });
            let title = label(&output, "Nummerer overskrifter").unwrap();
            assert!(bounds.left() - title.right() >= 11., "{title:?} {bounds:?}");
        }
    }

    #[test]
    fn solve_matches_writer_with_sections_closed_and_header_footer_open() {
        for dark in [true, false] {
            for (width, height) in [(1180., 790.), (640., 420.)] {
                let mut writer = TestPanel::new(dark, width, height);
                let mut solve = TestPanel::new(dark, width, height);
                solve.notebook = true;
                let saved = solve.options.clone();
                for open in [false, true, false] {
                    writer.render(vec![]);
                    solve.render(vec![]);
                    let reference = writer.render(vec![]).0;
                    let panel = solve.render(vec![]).0;
                    for name in [
                        "Document Style",
                        "Header & Footer",
                        "Header",
                        "Footer",
                        "Edit PDF metadata",
                        "Advanced Settings",
                        "Export PDF",
                    ] {
                        assert_eq!(label(&panel, name), label(&reference, name), "{name}");
                    }
                    for name in [
                        "Decimals",
                        "Document Structure",
                        "Number headings",
                        "Copy as Markdown",
                        "Export Markdown…",
                    ] {
                        assert!(label(&panel, name).is_none(), "{name}");
                    }
                    assert_eq!(label(&panel, "Header").is_some(), open);
                    if height > 700. {
                        assert_eq!(label(&panel, "Footer").is_some(), open);
                    }
                    assert!(height - label(&panel, "Export PDF").unwrap().center().y < 87.);
                    assert_eq!(solve.options, saved);
                    let row = label(&panel, "Header & Footer").unwrap();
                    assert_eq!(writer.click(row.center()).1, None);
                    assert_eq!(solve.click(row.center()).1, None);
                }
            }
        }
    }

    #[test]
    fn solve_style_groups_calculations_and_structure_independently_of_header_and_metadata() {
        let mut test = TestPanel::new(false, 1100., 2100.);
        test.notebook = true;
        test.panel.open_header_footer();
        test.render(vec![]);
        let output = test.render(vec![]).0;
        test.click(label(&output, "Edit PDF metadata").unwrap().center());
        let output = test.render(vec![]).0;
        assert!(label(&output, "Author").is_some());
        assert!(label(&output, "Language").is_none());
        test.click(label(&output, "Document Style").unwrap().center());
        let output = test.render(vec![]).0;
        let mut y = 0.;
        for name in [
            "Paper size",
            "Decimals",
            "Document Structure",
            "Number headings",
            "Show title page",
            "Show table of contents",
            "Header & Footer",
            "Header",
            "Footer",
            "Advanced Settings",
            "Document language",
            "Typography",
            "Letter spacing",
            "Margins",
            "PDF metadata",
            "Author",
        ] {
            let rect = label(&output, name).unwrap_or_else(|| panic!("missing {name}"));
            assert!(rect.top() > y, "{name}");
            y = rect.bottom();
        }
        test.click(label(&output, "Number headings").unwrap().center());
        test.click(label(&output, "Header & Footer").unwrap().center());
        let output = test.render(vec![]).0;
        assert!(label(&output, "Header").is_none());
        assert!(label(&output, "Footer").is_none());
        assert!(label(&output, "Decimals").is_some());
        assert!(label(&output, "Author").is_some());
        assert!(test.options.numbered_headings);
    }

    #[test]
    fn solve_language_can_be_set_and_reset_in_a_narrow_panel() {
        let mut test = TestPanel::new(true, 640., 600.);
        test.notebook = true;
        test.panel.advanced_open = true;
        test.render(vec![]);
        for (from, to, expected) in [
            ("Display language", "Norsk bokmål", "nb"),
            ("Norsk bokmål", "English", "en"),
            ("English", "Display language", ""),
        ] {
            let output = test.render(vec![]).0;
            test.click(label(&output, from).unwrap().center());
            let choices = test.render(vec![]).0;
            assert_eq!(
                test.click(label(&choices, to).unwrap().center()).1,
                Some(Change::Layout)
            );
            assert_eq!(test.options.pdf_metadata.language, expected);
        }
    }

    struct TestPanel {
        notebook: bool,
        ctx: egui::Context,
        options: Settings,
        panel: PanelState,
        language: Option<ProofingLanguage>,
        screen: egui::Rect,
        time: f64,
    }

    impl TestPanel {
        fn new(dark: bool, width: f32, height: f32) -> Self {
            let ctx = egui::Context::default();
            chrome::install(&ctx, dark);
            crate::fonts::install_fonts(&ctx);
            ctx.global_style_mut(|style| style.animation_time = 0.0);
            Self {
                ctx,
                options: Settings::default(),
                notebook: false,
                panel: PanelState::default(),
                language: None,
                screen: egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height)),
                time: 0.0,
            }
        }

        fn render(
            &mut self,
            events: Vec<egui::Event>,
        ) -> (egui::FullOutput, Option<Change>, Option<Action>) {
            self.time += 1.0 / 60.0;
            let mut result = (None, None);
            let output = crate::desktop::test_frame(
                &self.ctx,
                egui::RawInput {
                    screen_rect: Some(self.screen),
                    time: Some(self.time),
                    events,
                    ..Default::default()
                },
                |root| {
                    egui::Panel::top("test-toolbar")
                        .exact_size(40.0)
                        .show(root, |_| {});
                    egui::Panel::bottom("test-status")
                        .exact_size(27.0)
                        .show(root, |_| {});
                    result = if self.notebook {
                        show_panel(
                            root,
                            &mut self.options,
                            &MarginWarnings::default(),
                            &mut self.panel,
                            true,
                            |ui| {
                                ui.label("Decimals");
                            },
                        )
                    } else {
                        show(
                            root,
                            &mut self.options,
                            &MarginWarnings::default(),
                            &mut self.panel,
                            &mut self.language,
                            ProofingLanguage::Automatic,
                        )
                    };
                },
            );
            (output, result.0, result.1)
        }

        fn click(&mut self, pos: egui::Pos2) -> (egui::FullOutput, Option<Change>, Option<Action>) {
            self.time += 0.7; // Each simulated click is a separate gesture.
            self.tap(pos)
        }

        fn tap(&mut self, pos: egui::Pos2) -> (egui::FullOutput, Option<Change>, Option<Action>) {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.render(vec![egui::Event::PointerMoved(pos), button(true)]);
            self.render(vec![button(false)])
        }
    }

    #[test]
    fn export_format_button_fits_the_panel_footer() {
        for notebook in [false, true] {
            for width in [690., 871., 1320.] {
                let mut test = TestPanel::new(false, width, 460.);
                test.notebook = notebook;
                test.render(vec![]);
                let output = test.render(vec![]).0;
                let main = label(&output, "Export PDF").unwrap();
                let arrow = egui::pos2(width - 28., main.center().y);
                let (button, clip) = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r) if r.rect.contains(arrow) && r.rect.width() < 50. => {
                            Some((r.rect, s.clip_rect))
                        }
                        _ => None,
                    })
                    .expect("format button");
                assert!(
                    clip.contains_rect(button),
                    "button {button:?}, clip {clip:?}"
                );
            }
        }
    }

    #[test]
    fn split_export_opens_above_the_button_and_dispatches_one_format() {
        for dark in [false, true] {
            for notebook in [false, true] {
                let mut test = TestPanel::new(dark, 690., 460.);
                test.notebook = notebook;
                test.render(vec![]);
                let output = test.render(vec![]).0;
                let main = label(&output, "Export PDF").unwrap();
                let arrow = egui::pos2(test.screen.right() - 30., main.center().y);
                assert_eq!(test.click(main.center()).2, Some(Action::Export));
                for (title, action) in [
                    ("PDF", Action::Export),
                    ("PDF/A-2b\nLong-term archiving", Action::ExportArchive),
                    ("PDF/X-4\nProfessional printing", Action::ExportPress),
                    ("Word Document\nEditable DOCX file", Action::ExportDocx),
                    (
                        "Markdown\nMD file with fixed values",
                        Action::ExportMarkdown,
                    ),
                ] {
                    assert_eq!(test.click(arrow).2, None);
                    let menu = test.render(vec![]).0;
                    assert!(label(&menu, "Copy as Markdown").is_none());
                    assert!(label(&menu, "Copy Document as Markdown").is_none());
                    let entry = label(&menu, title).unwrap_or_else(|| panic!("missing {title}"));
                    assert!(entry.top() > 0. && entry.bottom() < main.top());
                    assert_eq!(test.click(entry.center()).2, Some(action));
                    let closed = test.render(vec![]).0;
                    assert!(label(&closed, "Other formats").is_none());
                    assert_eq!(label(&closed, "Export PDF"), Some(main));
                }
                assert_eq!(test.click(arrow).2, None);
                test.render(vec![]);
                assert_eq!(
                    test.render(vec![egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }])
                    .2,
                    None
                );
                assert!(label(&test.render(vec![]).0, "Other formats").is_none());
                test.panel.empty_source = true;
                test.render(vec![]);
                assert_eq!(test.click(main.center()).2, None);
                assert_eq!(test.click(arrow).2, None);
                assert!(label(&test.render(vec![]).0, "Other formats").is_none());
            }
        }
    }

    #[test]
    fn document_language_can_be_set_and_reset_in_a_narrow_panel() {
        for dark in [false, true] {
            let mut test = TestPanel::new(dark, 640., 600.);
            test.render(vec![]);
            let output = test.render(vec![]).0;
            assert!(label(&output, "Document language").is_none());
            assert_eq!(
                test.click(label(&output, "Advanced Settings").unwrap().center())
                    .1,
                None
            );
            let output = test.render(vec![]).0;
            assert!(label(&output, "Document language").is_some());
            for (from, to, expected) in [
                (
                    "System Default",
                    "Norsk bokmål",
                    Some(ProofingLanguage::Norwegian),
                ),
                ("Norsk bokmål", "Use Default (System Default)", None),
            ] {
                let output = test.render(vec![]).0;
                test.click(label(&output, from).unwrap().center());
                let choices = test.render(vec![]).0;
                assert_eq!(
                    test.click(label(&choices, to).unwrap().center()).1,
                    Some(Change::Layout)
                );
                assert_eq!(test.language, expected);
            }
        }
    }

    #[test]
    fn linje_panel_uses_consistent_columns_for_each_level() {
        for (dark, width) in [(false, 1100.), (true, 690.)] {
            let mut test = TestPanel::new(dark, width, 2100.);
            test.panel.style_open = true;
            test.panel.header_footer_open = true;
            test.panel.advanced_open = true;
            test.panel.advanced = DisclosureGroup::with_open(AdvancedSection::PdfMetadata);
            test.options.title_page.enabled = true;
            test.options.contents = true;
            test.render(vec![]);
            let output = test.render(vec![]).0;
            let left = |name| {
                label(&output, name)
                    .unwrap_or_else(|| panic!("missing {name}"))
                    .left()
            };
            for group in [
                &["Document Style", "Header & Footer", "Advanced Settings"][..],
                &["Style", "Paper size", "Header", "Footer", "Left"],
                &["Title", "Author"],
                &[
                    "Document language",
                    "Typography",
                    "Letter spacing",
                    "Pagination",
                    "Local adjustment",
                    "Margins",
                    "Notes",
                    "PDF metadata",
                ],
            ] {
                for &item in group {
                    assert!((left(item) - left(group[0])).abs() < 1., "{item}");
                }
            }
            for name in [
                "Subtitle",
                "Choose PDF",
                "Design in Linje Layout",
                "Heading depth",
                "Contents title",
            ] {
                assert!(label(&output, name).is_none());
            }
        }
    }

    #[test]
    fn heading1_break_picker_works_in_compact_and_wide_panels() {
        for (dark, width) in [(true, 640.), (false, 1200.)] {
            let mut panel = TestPanel::new(dark, width, 640.);
            panel.panel.style_open = true;
            panel.render(vec![]);
            let output = panel.render(vec![]).0;
            assert!(label(&output, "Number headings").is_some());
            assert!(label(&output, "Page break before Heading 1").is_none());
            panel.panel.style_open = false;
            panel.panel.advanced_open = true;
            panel.panel.advanced = DisclosureGroup::with_open(AdvancedSection::Pagination);
            for mode in [
                Heading1Break::Prefer,
                Heading1Break::Always,
                Heading1Break::Automatic,
            ] {
                panel.render(vec![]);
                let out = panel.render(vec![]).0;
                let caption = label(&out, "Page break before Heading 1").unwrap();
                let field = label(&out, panel.options.layout.heading1_break.label()).unwrap();
                assert!(caption.top() > label(&out, "Pagination").unwrap().bottom());
                assert!(field.top() > caption.bottom());
                assert!(field.bottom() < label(&out, "Page fill").unwrap().top());
                panel.click(field.center());
                let popup = panel.render(vec![]).0;
                assert_eq!(
                    panel.click(label(&popup, mode.label()).unwrap().center()).1,
                    Some(Change::Layout)
                );
                assert_eq!(panel.options.layout.heading1_break, mode);
            }
        }
    }

    #[test]
    fn linje_style_groups_heading_numbers_and_hint_even_with_markers() {
        for dark in [true, false] {
            let mut test = TestPanel::new(dark, 640., 800.);
            test.panel.style_open = true;
            let blocks =
                crate::markdown::parse("<!-- linje:title 1 -->\n\n<!-- linje:contents -->", None);
            test.panel.sync_markers(1, &blocks);
            test.render(vec![]);
            let output = test.render(vec![]).0;
            let hint = label(&output, "End a heading with {-} to skip its number only.").unwrap();
            assert!(label(&output, "Number headings").unwrap().bottom() <= hint.top());
            assert!(hint.bottom() <= label(&output, "Header & Footer").unwrap().top());
            for name in [
                "Document Structure",
                "Title page at start",
                "Show table of contents",
                "Heading depth",
                "Subtitle",
                "Title",
                "Contents title",
            ] {
                assert!(label(&output, name).is_none());
            }
            assert_eq!(
                test.click(label(&output, "Number headings").unwrap().center())
                    .1,
                Some(Change::Layout)
            );
            assert!(test.options.numbered_headings);
            test.click(label(&output, "Document Style").unwrap().center());
            let closed = test.render(vec![]).0;
            assert!(label(&closed, "Number headings").is_none());
            assert!(label(&closed, "Document Structure").is_none());
            assert!(test.options.numbered_headings);
        }
    }

    #[test]
    fn scrollbar_keeps_the_same_content_width_and_export_stays_fixed() {
        let mut test = TestPanel::new(false, 690.0, 550.0);
        test.panel.style_open = true;
        test.panel.header_footer_open = true;
        test.options.title_page.details = "More text to give the title page context. ".repeat(24);
        let (basic, _, _) = test.render(vec![]);
        let heading = label(&basic, title()).unwrap();
        let style = label(&basic, "Document Style").unwrap();
        let description = label(&basic, DocumentStyle::Contemporary.description()).unwrap();
        assert!(description.top() > style.bottom());
        let paper = label(&basic, "Paper size").unwrap();
        let export = label(&basic, "Export PDF").unwrap();
        assert!(export.bottom() > test.screen.bottom() - 27.0 - 45.0);
        assert!(export.bottom() < test.screen.bottom() - 27.0);
        assert!(label(&basic, "Typography").is_none());
        let numbering = label(&basic, "Number headings").unwrap().center();
        assert_eq!(test.click(numbering).1, Some(Change::Layout));
        for _ in 0..3 {
            let (expanded, _, _) = test.render(vec![]);
            assert_eq!(label(&expanded, "Document Style"), Some(style));
            assert_eq!(
                label(&expanded, DocumentStyle::Contemporary.description()),
                Some(description)
            );
            assert_eq!(label(&expanded, "Paper size"), Some(paper));
            assert_eq!(label(&expanded, "Export PDF"), Some(export));
        }

        let mut scroll = vec![egui::Event::PointerMoved(numbering)];
        scroll.extend(std::iter::repeat_n(
            egui::Event::MouseWheel {
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -6.0),
                modifiers: egui::Modifiers::NONE,
            },
            200,
        ));
        test.render(scroll);
        let (scrolled, _, _) = test.render(vec![]);
        assert!(label(&scrolled, "Footer").is_some());
        assert!(label(&scrolled, "Document Style").is_none());
        assert_eq!(label(&scrolled, title()), Some(heading));
        assert_eq!(label(&scrolled, "Export PDF"), Some(export));

        let advanced = label(&scrolled, "Advanced Settings").unwrap().center();
        assert_eq!(test.click(advanced).1, None);
        // Allow the scroll to the newly opened settings to finish.
        for _ in 0..30 {
            test.render(vec![]);
        }
        let (switched, _, _) = test.render(vec![]);
        assert!(test.panel.advanced_open);
        assert!(label(&switched, "Advanced Settings").is_some());
        assert!(label(&switched, "Typography").is_some());
        assert_eq!(label(&switched, "Export PDF"), Some(export));
        assert_eq!(test.click(export.center()).2, Some(Action::Export));
    }

    #[test]
    fn advanced_disclosures_leave_style_editable() {
        for dark in [false, true] {
            // Leave room to compare every open section in a single frame.
            let mut test = TestPanel::new(dark, 690., 1240.);
            test.options.layout.top = Some(28.);
            test.options.title_page.title = "Saved title".into();
            test.options.header.show_on_contents = true;
            let saved = test.options.clone();
            test.render(vec![]);
            let output = test.render(vec![]).0;
            for name in [
                "Document language",
                "Paper size",
                "Title page at start",
                "Header",
                "Footer",
                "Typography",
            ] {
                assert!(label(&output, name).is_none(), "{name}");
            }
            for section in ["Document Style", "Header & Footer"] {
                let output = test.render(vec![]).0;
                assert_eq!(
                    test.click(label(&output, section).unwrap().center()).1,
                    None
                );
            }
            for open in [false, true, false] {
                let output = test.render(vec![]).0;
                let mut previous = 0.;
                for name in [
                    "Document Style",
                    "Paper size",
                    "Landscape",
                    "Number headings",
                    "Header & Footer",
                    "Header",
                    "Footer",
                    "Advanced Settings",
                ] {
                    let rect = label(&output, name).unwrap_or_else(|| panic!("missing {name}"));
                    assert!(rect.top() > previous, "{name}");
                    previous = rect.bottom();
                }
                for name in [
                    "Document language",
                    "Typography",
                    "Letter spacing",
                    "Pagination",
                    "Local adjustment",
                    "Margins",
                    "Notes",
                    "PDF metadata",
                ] {
                    assert_eq!(label(&output, name).is_some(), open, "{name}");
                }
                for name in [
                    "Line spacing",
                    "Top",
                    "Bottom",
                    "Note Settings…",
                    "Default position",
                ] {
                    assert!(label(&output, name).is_none(), "{name}");
                }
                assert!(label(&output, "Show on table of contents").is_none());
                assert_eq!(test.options, saved);
                let advanced = label(&output, "Advanced Settings").unwrap().center();
                assert_eq!(test.click(advanced).1, None);
            }
        }
    }

    fn arrow(output: &egui::FullOutput, name: &str) -> egui::Pos2 {
        let tree = output.platform_output.accesskit_update.as_ref().unwrap();
        let rect = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(name))
            .unwrap_or_else(|| panic!("Missing button {name}"))
            .1
            .bounds()
            .unwrap();
        egui::pos2(
            (rect.x0 + rect.x1) as f32 / 2.,
            (rect.y0 + rect.y1) as f32 / 2.,
        )
    }

    #[test]
    fn writer_pagination_explains_every_stop_and_shared_overrides() {
        let mut test = TestPanel::new(false, 680., 960.);
        test.panel.advanced_open = true;
        test.panel.advanced = DisclosureGroup::with_open(AdvancedSection::Pagination);
        test.render(vec![]);
        for (step, fill, fine) in [
            (-2, "Move whole paragraphs", "Keep your spacing"),
            (-1, "Keep short paragraphs", "Try tiny changes"),
            (0, "Balance page fill", "Compare breaks"),
            (1, "Split lists", "Stretch lines"),
            (2, "Allow splits", "Allow visible changes"),
        ] {
            test.options.layout.pagination_balance = step;
            test.options.layout.disable_fine_tuning = step == -2;
            test.options.layout.fine_tuning_strength = step;
            let output = test.render(vec![]).0;
            for prefix in [fill, fine, "Manual page breaks and"] {
                assert!(output.shapes.iter().any(|item| matches!(&item.shape, egui::Shape::Text(text)
                    if text.galley.text().starts_with(prefix)
                        && item.clip_rect.contains_rect(text.galley.rect.translate(text.pos.to_vec2())))), "{prefix}");
            }
        }
    }

    #[test]
    fn writer_slider_commits_one_adjustment_and_resets_only_the_active_group() {
        for dark in [false, true] {
            let mut test = TestPanel::new(dark, 690., 830.);
            test.ctx.enable_accesskit();
            test.panel.advanced_open = true;
            test.panel.advanced = DisclosureGroup::with_open(AdvancedSection::Pagination);
            test.options.layout.body_tracking = -5;
            test.options.layout.heading_tracking = 50;
            test.options.layout.top = Some(70.);
            test.render(vec![]);
            let output = test.render(vec![]).0;
            let title = label(&output, "Page fill").unwrap();
            assert!(label(&output, "Reset").is_none());
            assert!(label(&output, "Style default").is_none());
            assert!(label(&output, "Fill pages").is_some());
            let mut sliders = output
                .platform_output
                .accesskit_update
                .as_ref()
                .unwrap()
                .nodes
                .iter()
                .filter(|(_, node)| node.role() == egui::accesskit::Role::Slider)
                .map(|(_, node)| node.bounds().unwrap())
                .collect::<Vec<_>>();
            sliders.sort_by(|a, b| a.y0.total_cmp(&b.y0));
            assert_eq!(sliders.len(), 2);
            let rect = sliders[0];
            let y = (rect.y0 + rect.y1) as f32 * 0.5;
            assert!(title.bottom() < y);
            let start = egui::pos2(rect.x0 as f32 + 8., y);
            let end = egui::pos2(rect.x1 as f32 - 8., y);
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            assert_eq!(
                test.render(vec![egui::Event::PointerMoved(start), button(start, true)])
                    .1,
                None
            );
            assert_eq!(test.render(vec![egui::Event::PointerMoved(end)]).1, None);
            assert_eq!(test.options.layout.pagination_balance, 0);
            assert_eq!(
                test.render(vec![button(end, false)]).1,
                Some(Change::Layout)
            );
            assert_eq!(test.options.layout.pagination_balance, 2);
            test.render(vec![]);
            assert_eq!(test.click(end).1, None);
            assert_eq!(test.tap(end).1, Some(Change::Layout));
            assert_eq!(test.render(vec![]).1, None);
            assert_eq!(test.options.layout.pagination_balance, 0);
            assert_eq!(test.options.layout.body_tracking, -5);
            test.options.layout.pagination_balance = -1;
            let fine = sliders[1];
            let start = egui::pos2(fine.x0 as f32 + 8., (fine.y0 + fine.y1) as f32 * 0.5);
            let end = egui::pos2(fine.x1 as f32 - 8., start.y);
            test.render(vec![egui::Event::PointerMoved(start), button(start, true)]);
            test.render(vec![egui::Event::PointerMoved(end)]);
            assert_eq!(test.options.layout.fine_tuning_step(), 0);
            assert_eq!(
                test.render(vec![button(end, false)]).1,
                Some(Change::Layout)
            );
            assert_eq!(test.options.layout.fine_tuning_step(), 2);
            test.click(end);
            test.tap(end);
            assert_eq!(test.options.layout.fine_tuning_step(), 0);
            assert_eq!(test.options.layout.body_tracking, -5);
            assert_eq!(test.options.layout.heading_tracking, 50);
            assert_eq!(test.options.layout.top, Some(70.));
            assert_eq!(test.options.layout.pagination_balance, -1);
        }
    }

    #[test]
    fn writer_measurements_reset_to_inheritance_individually() {
        for double in [true, false] {
            let mut test = TestPanel::new(double, 690., 910.);
            test.ctx.enable_accesskit();
            test.panel.advanced_open = true;
            let l = &mut test.options.layout;
            l.body_size = Some(17.);
            l.leading_percent = Some(156.);
            l.paragraph_gap = Some(8.);
            l.top = Some(50.);
            l.bottom = Some(51.);
            l.left = Some(52.);
            l.right = Some(53.);
            l.heading_tracking = 8;
            for (i, (n, hint)) in [
                ("17", "Reset body text size"),
                ("156", "Reset line spacing"),
                ("8", "Reset paragraph spacing"),
                ("50", "Reset top margin"),
                ("51", "Reset bottom margin"),
                ("52", "Reset left margin"),
                ("53", "Reset right margin"),
            ]
            .into_iter()
            .enumerate()
            {
                test.panel.advanced = DisclosureGroup::with_open(if i < 3 {
                    AdvancedSection::Typography
                } else {
                    AdvancedSection::Margins
                });
                test.render(vec![]);
                let output = test.render(vec![]).0;
                let button = arrow(&output, hint);
                let field = label(&output, n).unwrap_or_else(|| panic!("missing {n}"));
                assert!(button.x > field.right() && field.y_range().contains(button.y));
                let mut expected = test.options.layout.clone();
                let target = [
                    &mut expected.body_size,
                    &mut expected.leading_percent,
                    &mut expected.paragraph_gap,
                    &mut expected.top,
                    &mut expected.bottom,
                    &mut expected.left,
                    &mut expected.right,
                ];
                *target[i] = None;
                let change = if double {
                    assert_eq!(test.click(field.center()).1, None);
                    test.tap(field.center()).1
                } else {
                    test.click(button).1
                };
                assert_eq!(change, Some(Change::Layout), "{hint}");
                assert_eq!(test.render(vec![]).1, None);
                assert_eq!(test.options.layout, expected);
            }
        }
    }

    fn tracking_rails(output: &egui::FullOutput) -> Vec<egui::Rect> {
        let mut rails = output
            .platform_output
            .accesskit_update
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == egui::accesskit::Role::Slider)
            .map(|(_, n)| {
                let r = n.bounds().unwrap();
                egui::Rect::from_min_max(
                    egui::pos2(r.x0 as f32, r.y0 as f32),
                    egui::pos2(r.x1 as f32, r.y1 as f32),
                )
            })
            .collect::<Vec<_>>();
        rails.sort_by(|a, b| a.top().total_cmp(&b.top()));
        rails
    }

    #[test]
    fn tracking_sliders_reset_only_the_target_and_keep_the_local_rail() {
        for dark in [true, false] {
            let mut test = TestPanel::new(dark, 690., 1100.);
            test.ctx.enable_accesskit();
            test.panel.advanced_open = true;
            test.panel.advanced = DisclosureGroup::with_open(AdvancedSection::LetterSpacing);
            test.panel
                .advanced
                .open
                .insert(AdvancedSection::LocalAdjustment);
            test.options.layout.body_tracking = 8;
            test.options.layout.heading_tracking = 35;
            test.panel.local_spacing = Some(LocalSpacing {
                first: 0,
                count: 1,
                headings: 0,
                overrides: 1,
                value: Some(0),
            });
            test.render(vec![]);
            for (index, body, heading, local) in
                [(2, 8, 35, true), (0, 0, 35, false), (1, 0, 0, false)]
            {
                let output = test.render(vec![]).0;
                let hint = "0% keeps normal letter spacing even when fine-tuning is on.";
                assert_eq!(label(&output, hint).is_some(), local);
                let rails = tracking_rails(&output);
                assert_eq!(rails.len(), 3);
                let rail = rails[index];
                let fraction = [28. / 50., 85. / 170., 20. / 50.][index];
                let x = egui::lerp(rail.x_range().shrink(rail.height() * 0.35), fraction);
                let knob = egui::pos2(x, rail.center().y);
                test.click(knob);
                let change = test.tap(knob).1;
                assert_eq!(change, (!local).then_some(Change::Layout));
                assert_eq!(
                    test.panel.spacing_edit,
                    local.then_some(SpacingEdit::Inherit)
                );
                assert_eq!(test.options.layout.body_tracking, body);
                assert_eq!(test.options.layout.heading_tracking, heading);
                if local {
                    let state = test.panel.local_spacing.as_mut().unwrap();
                    state.overrides = 0;
                    state.value = Some(8);
                    let output = test.render(vec![]).0;
                    let after = tracking_rails(&output);
                    assert_eq!(after[2], rail);
                    let point = egui::pos2(rail.left() + 1., rail.center().y);
                    test.click(point);
                    assert_eq!(test.panel.spacing_edit, Some(SpacingEdit::Override(-20)));
                }
            }
        }
    }

    #[test]
    fn writer_tracking_accepts_a_typed_decimal_comma_on_enter() {
        let mut test = TestPanel::new(false, 690., 930.);
        test.panel.advanced_open = true;
        test.panel.advanced = DisclosureGroup::with_open(AdvancedSection::LetterSpacing);
        test.render(vec![]);
        let output = test.render(vec![]).0;
        let row = label(&output, "Headings").unwrap();
        let column = label(&output, "0.0").unwrap();
        test.click(egui::pos2(column.center().x, row.center().y));
        assert_eq!(test.render(vec![egui::Event::Text("-0,5".into())]).1, None);
        assert_eq!(test.options.layout.heading_tracking, 0);
        let enter = egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(test.render(vec![enter]).1, Some(Change::Layout));
        assert_eq!(test.options.layout.heading_tracking, -5);
        assert_eq!(test.options.layout.body_tracking, 0);
    }

    #[test]
    fn local_tracking_is_reachable_in_compact_windows_and_accepts_mixed_edits() {
        for (input, value) in [("-0,5", -5), ("0", 0)] {
            let mut test = TestPanel::new(false, 690., 510.);
            test.panel.local_spacing = Some(LocalSpacing {
                first: 0,
                count: 2,
                headings: 1,
                overrides: 2,
                value: None,
            });
            test.render(vec![]);
            test.panel.advanced_open = true;
            test.panel.open_local_adjustment();
            for _ in 0..30 {
                test.render(vec![]);
                assert_eq!(test.panel.spacing_edit, None);
            }
            test.render(vec![
                egui::Event::PointerMoved(egui::pos2(510., 220.)),
                egui::Event::MouseWheel {
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., -180.),
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            for _ in 0..30 {
                test.render(vec![]);
            }
            let output = test.render(vec![]).0;
            let row = label(&output, "Spacing").unwrap();
            assert!(row.bottom() < label(&output, "Export PDF").unwrap().top());
            let column = label(&output, "—").unwrap();
            test.click(egui::pos2(column.center().x, row.center().y));
            test.render(vec![egui::Event::Text(input.into())]);
            assert_eq!(test.panel.spacing_edit, None);
            let enter = egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            test.render(vec![enter]);
            assert_eq!(test.panel.spacing_edit, Some(SpacingEdit::Override(value)));
            assert_eq!(test.options.layout.heading_tracking, 0);
            assert_eq!(test.options.layout.body_tracking, 0);
        }
    }

    #[test]
    fn local_spacing_distinguishes_typing_the_inherited_value_from_focusing_it() {
        for (body, overrides, input, key, expected) in [
            (0, 0, None, egui::Key::Enter, None),
            (0, 0, Some("0"), egui::Key::Escape, None),
            (0, 0, Some("0.0"), egui::Key::Enter, Some(0)),
            (0, 1, Some("0"), egui::Key::Enter, Some(0)),
            (-5, 0, Some("-0,5"), egui::Key::Enter, Some(-5)),
        ] {
            let mut test = TestPanel::new(false, 690., 1100.);
            test.ctx.enable_accesskit();
            test.options.layout.body_tracking = body;
            test.panel.open_local_adjustment();
            test.panel.local_spacing = Some(LocalSpacing {
                first: 0,
                count: 2,
                headings: 0,
                overrides,
                value: Some(body),
            });
            test.render(vec![]);
            let output = test.render(vec![]).0;
            let row = label(&output, "Spacing").unwrap();
            let rail = tracking_rails(&output)[0];
            test.click(egui::pos2(
                rail.right() - MEASURE_WIDTH / 2.,
                row.center().y,
            ));
            if let Some(input) = input {
                test.render(vec![egui::Event::Text(input.into())]);
            } else {
                test.render(vec![]);
            }
            assert_eq!(test.panel.spacing_edit, None);
            test.render(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            assert_eq!(
                test.panel.spacing_edit,
                expected.map(SpacingEdit::Override),
                "{input:?}"
            );
            test.render(vec![]);
            assert_eq!(test.panel.spacing_edit, None);
            assert_eq!(test.options.layout.body_tracking, body);
        }
    }

    #[test]
    fn compact_writer_reveals_the_selected_adjustments_above_export() {
        for (section, control) in [
            ("Typography", "Line spacing"),
            ("Letter spacing", "Headings"),
            ("Pagination", "Page fill"),
        ] {
            let mut test = TestPanel::new(false, 690., 510.);
            test.panel.page_fill = PageFillFeedback::Changed(4);
            test.panel.adjusted_paragraphs = Some(12);
            test.render(vec![]);
            let output = test.render(vec![]).0;
            test.click(label(&output, "Advanced Settings").unwrap().center());
            for _ in 0..30 {
                test.render(vec![]);
            }
            let output = test.render(vec![]).0;
            test.click(label(&output, section).unwrap().center());
            for _ in 0..30 {
                test.render(vec![]);
            }
            let output = test.render(vec![]).0;
            assert!(label(&output, section).is_some(), "{section}");
            assert!(label(&output, control).is_some(), "{control}");
            if section == "Pagination" {
                assert!(
                    label(
                        &output,
                        "Manual page breaks and custom spacing are always respected."
                    )
                    .is_some()
                );
                assert!(label(&output, "4 page breaks changed.").is_some());
                assert!(label(&output, "Automatic letter spacing in 12 paragraphs.").is_some());
                test.panel.page_fill = PageFillFeedback::ColumnChanged(3);
                let output = test.render(vec![]).0;
                assert!(label(&output, "Column break moved on page 3.").is_some());
                test.options.layout.disable_fine_tuning = true;
                let output = test.render(vec![]).0;
                assert!(label(&output, "Automatic letter spacing in 12 paragraphs.").is_none());
            }
            assert!(label(&output, "Export PDF").is_some());
        }
    }

    #[test]
    fn writer_sections_remain_open_across_parent_toggle_and_shortcuts() {
        for dark in [false, true] {
            let mut test = TestPanel::new(dark, 760., 2600.);
            let saved = test.options.clone();
            test.render(vec![]);
            let output = test.render(vec![]).0;
            let parent = label(&output, "Advanced Settings").unwrap();
            test.click(parent.center());
            let mut controls = Vec::new();
            for (section, control) in [
                ("Typography", "Line spacing"),
                ("Letter spacing", "Headings"),
                ("Pagination", "Page fill"),
                ("Margins", "Top"),
                ("Notes", "Note Settings…"),
                ("PDF metadata", "Author"),
            ] {
                let output = test.render(vec![]).0;
                let row = label(&output, section).unwrap();
                assert!(row.left() > parent.left() && row.top() > parent.bottom());
                assert_eq!(test.click(row.center()).1, None);
                controls.push(control);
                let output = test.render(vec![]).0;
                for &name in &controls {
                    assert!(label(&output, name).is_some(), "{section} {name}");
                }
            }
            test.click(parent.center());
            assert!(!test.panel.pagination_visible());
            test.panel.open_local_adjustment();
            let output = test.render(vec![]).0;
            assert!(test.panel.pagination_visible() && test.panel.local_adjustment_visible());
            for name in controls {
                assert!(label(&output, name).is_some(), "{name}");
            }
            test.click(label(&output, "Letter spacing").unwrap().center());
            let output = test.render(vec![]).0;
            assert!(label(&output, "Headings").is_none());
            assert!(label(&output, "Page fill").is_some());
            assert_eq!(test.options, saved);
        }
    }

    #[test]
    fn metadata_shortcut_and_studio_values_in_a_compact_panel() {
        for dark in [true, false] {
            let mut test = TestPanel::new(dark, 690., 460.);
            test.options.pdf_metadata.title = "Original".into();
            test.panel.saved_control.title = "Binder title".into();
            test.panel.open_header_footer();
            for _ in 0..35 {
                test.render(vec![]);
            }
            let output = test.render(vec![]).0;
            assert!(label(&output, "Header & Footer").is_some());
            assert!(label(&output, "Export PDF").is_some());
            test.click(label(&output, "+").unwrap().center());
            test.render(vec![]);
            let menu = test.render(vec![]).0;
            let revision = label(&menu, "Revision").unwrap();
            assert!(test.screen.contains_rect(revision));
            assert_eq!(test.click(revision.center()).1, Some(Change::Layout));
            // The shortcut must also work when it starts below the fold.
            test.render(vec![
                egui::Event::PointerMoved(egui::pos2(test.screen.right() - 60., 240.)),
                egui::Event::MouseWheel {
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., -650.),
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            for _ in 0..40 {
                test.render(vec![]);
            }
            let output = test.render(vec![]).0;
            let shortcut = label(&output, "Edit PDF metadata").unwrap();
            assert!(shortcut.bottom() < label(&output, "Export PDF").unwrap().top());
            assert_eq!(test.click(shortcut.center()).1, None);
            for _ in 0..35 {
                test.render(vec![]);
            }
            let output = test.render(vec![]).0;
            assert!(label(&output, "PDF metadata").is_some());
            assert!(label(&output, "Title · Binder").is_some());
            assert!(label(&output, "Binder title").is_some());
            assert!(label(&output, "Original").is_none());
            assert_eq!(test.options.pdf_metadata.title, "Original");
        }
    }

    #[test]
    fn visibility_follows_the_selected_pages_without_resetting_the_document() {
        let mut test = TestPanel::new(false, 1100., 1350.);
        test.panel.header_footer_open = true;
        test.options.title_page.enabled = true;
        test.options.contents = true;
        test.options.header.show_on_title_page = true;
        test.options.footer.show_on_contents = true;
        test.render(vec![]);
        let output = test.render(vec![]).0;
        assert!(label(&output, "Show on title page").is_some());
        assert!(label(&output, "Show on table of contents").is_some());
        test.options.title_page.enabled = false;
        let output = test.render(vec![]).0;
        assert!(label(&output, "Show on title page").is_none());
        assert!(label(&output, "Show on table of contents").is_some());
        assert!(test.options.header.show_on_title_page);
        assert!(test.options.footer.show_on_contents);
    }

    #[test]
    fn header_and_footer_edit_independently_and_insert_at_the_cursor() {
        let mut test = TestPanel::new(false, 690., 800.);
        test.panel.header_footer_open = true;
        test.render(vec![]);
        let output = test.render(vec![]).0;
        let mut left = Vec::new();
        let mut insert = Vec::new();
        for item in &output.shapes {
            if let egui::Shape::Text(text) = &item.shape {
                let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                match text.galley.text() {
                    "Left" => left.push(rect),
                    "+" => insert.push(rect),
                    _ => {}
                }
            }
        }
        assert_eq!(left.len(), 2);
        assert_eq!(insert.len(), 6);
        for (rect, text) in left.iter().zip(["Øvelse ", "Side "]) {
            test.click(rect.left_center() + egui::vec2(80., 0.));
            assert_eq!(
                test.render(vec![egui::Event::Text(text.into())]).1,
                Some(Change::Layout)
            );
        }
        test.click(insert[3].center());
        test.render(vec![]);
        let output = test.render(vec![]).0;
        let page = label(&output, "Page Number").unwrap();
        assert_eq!(test.click(page.center()).1, Some(Change::Layout));
        assert_eq!(test.options.header.left, "Øvelse ");
        assert_eq!(test.options.footer.left, "Side {page}");
        test.render(vec![]);
        test.click(insert[0].center());
        test.render(vec![]);
        let menu = test.render(vec![]).0;
        let author = label(&menu, "Author").unwrap();
        assert!(label(&menu, "Revision").is_some());
        assert_eq!(test.click(author.center()).1, Some(Change::Layout));
        assert_eq!(test.options.header.left, "Øvelse {pdf.author}");
        assert_eq!(test.options.footer.right, "{page}");
    }
}
