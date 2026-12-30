use crate::locale::{pick as tr, tr_format};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, StrokeKind, vec2};

pub const BUTTON_HEIGHT: f32 = 27.;

/// Fit remembers the last displayed scale so +/- starts at the visible page size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    Fit(f32),
    Fixed(f32),
}

impl Default for Zoom {
    fn default() -> Self {
        Self::Fit(1.)
    }
}

impl Zoom {
    pub fn scale(self) -> f32 {
        match self {
            Self::Fit(scale) | Self::Fixed(scale) => scale,
        }
    }

    pub fn update_fit(&mut self, fit: f32) {
        if let Self::Fit(scale) = self {
            *scale = fit;
        }
    }

    pub fn step(&mut self, step: i32) {
        if step == 0 {
            *self = Self::Fit(self.scale());
        } else {
            let next = self.scale() * crate::ZOOM_STEP.powi(step);
            self.set_manual(next);
        }
    }

    pub fn wheel(&mut self, ui: &egui::Ui) -> bool {
        let next = ui.input(|i| crate::wheel_zoom(&i.events, self.scale()));
        if next == self.scale() {
            return false;
        }
        self.set_manual(next);
        ui.ctx().request_repaint();
        true
    }

    fn set_manual(&mut self, next: f32) {
        *self = Self::Fixed(next.clamp(crate::MIN_ZOOM, crate::MAX_ZOOM));
    }

    fn label(self) -> String {
        match self {
            Self::Fit(_) => tr("Fit", "Tilpass").into(),
            Self::Fixed(scale) => format!("{:.0}%", scale * 100.),
        }
    }
}

/// Fill the gap between panel buttons and actions, centered on the window when possible.
pub fn views(ui: &mut egui::Ui, preview: &mut bool, pdf_only: &mut bool) {
    let names = [tr("Source", "Kilde"), tr("Split", "Delt"), "PDF"];
    let space = ui.available_rect_before_wrap();
    let compact = space.width() < 256.;
    let width = if compact { 36. } else { 80. };
    let size = vec2(3. * width, BUTTON_HEIGHT);
    let gap = space.right() - ui.ctx().content_rect().center().x - size.x / 2.;
    ui.add_space(gap.clamp(0., (space.width() - size.x - 4.).max(0.)));
    let (_, track) = ui.allocate_space(size);
    let id = ui.scope_id().with("view-mode");
    let segment =
        |i: f32| Rect::from_min_size(track.min + vec2(i * width, 0.), vec2(width, track.height()));
    let mut current = if *pdf_only { 2 } else { usize::from(*preview) };
    let mut drag = None;
    let mut choose = None;
    let responses = [0usize, 1, 2].map(|i| {
        let r = ui.interact(segment(i as f32), id.with(i), egui::Sense::click_and_drag());
        if r.clicked() {
            choose = Some(i);
        }
        if (r.dragged() || r.drag_stopped())
            && let Some(pos) = r.interact_pointer_pos()
            && track.expand(8.).contains(pos)
        {
            let index = ((pos.x - track.left()) / width - 0.5).clamp(0., 2.);
            if r.drag_stopped() {
                choose = Some(index.round() as usize);
            } else {
                drag = Some(index);
            }
        }
        if r.has_focus() && ui.is_enabled() {
            for (key, next) in [
                (egui::Key::ArrowLeft, i.saturating_sub(1)),
                (egui::Key::ArrowRight, (i + 1).min(2)),
            ] {
                if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key)) {
                    choose = Some(next);
                    ui.memory_mut(|m| {
                        // The segmented control already moved focus. Cancel egui's
                        // second directional move to the next toolbar action.
                        m.move_focus(egui::FocusDirection::None);
                        m.request_focus(id.with(next));
                    });
                }
            }
        }
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(names[i])
    });
    if let Some(index) = choose {
        current = index;
        *preview = index != 0;
        *pdf_only = index == 2;
        if *pdf_only && !responses[index].has_focus() {
            ui.memory_mut(|m| m.stop_text_input());
        }
        ui.ctx().request_repaint();
    }
    let painter = ui.painter();
    let visuals = ui.visuals();
    let base = &visuals.widgets.inactive;
    painter.rect(
        track,
        6,
        base.weak_bg_fill,
        base.bg_stroke,
        StrokeKind::Inside,
    );
    let position = ui.ctx().animate_value_with_time(
        id,
        drag.unwrap_or(current as f32),
        if drag.is_some() {
            0.
        } else {
            ui.style().animation_time.min(0.14)
        },
    );
    let thumb = segment(position).shrink(2.);
    for i in [1., 2.] {
        let x = segment(i).left();
        if (x - thumb.center().x).abs() > width * 0.55 {
            painter.vline(x, track.top() + 6. ..=track.bottom() - 6., base.bg_stroke);
        }
    }
    for (i, r) in responses.iter().enumerate() {
        if r.hovered() && i != current && drag.is_none() {
            painter.rect_filled(r.rect.shrink(2.), 4, visuals.widgets.hovered.weak_bg_fill);
        }
    }
    painter.rect(
        thumb,
        4,
        visuals.selection.bg_fill,
        Stroke::new(1., visuals.hyperlink_color.gamma_multiply(0.55)),
        StrokeKind::Inside,
    );
    for (i, response) in responses.iter().enumerate() {
        let selected = i == current;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), selected, names[i])
        });
        if response.has_focus() {
            painter.rect_stroke(
                response.rect.shrink(1.),
                5,
                visuals.selection.stroke,
                StrokeKind::Inside,
            );
        }
        let color = if selected {
            visuals.selection.stroke.color
        } else {
            base.text_color()
        };
        let center = response.rect.center();
        let icon = if compact {
            center
        } else {
            let text = painter.layout_no_wrap(
                names[i].into(),
                egui::TextStyle::Button.resolve(ui.style()),
                color,
            );
            let anchor = center - vec2((text.size().x + 20.) / 2., 0.);
            painter.galley(anchor + vec2(20., -text.size().y / 2.), text, color);
            anchor + vec2(7., 0.)
        };
        view_icon(painter, icon, i, color);
    }
}

// A sheet with a folded corner, shared by the view switch and recent documents.
pub(crate) fn sheet_icon(painter: &egui::Painter, c: Pos2, pen: Stroke, scale: f32) {
    let at = |x, y| c + vec2(x, y) * scale;
    painter.add(egui::Shape::closed_line(
        vec![
            at(-5., -6.),
            at(1., -6.),
            at(5., -2.),
            at(5., 6.),
            at(-5., 6.),
        ],
        pen,
    ));
    painter.add(egui::Shape::line(
        vec![at(1., -6.), at(1., -2.), at(5., -2.)],
        pen,
    ));
}

fn view_icon(painter: &egui::Painter, c: Pos2, index: usize, color: Color32) {
    let pen = Stroke::new(1., color);
    if index == 2 {
        sheet_icon(painter, c, pen, 1.);
    } else {
        painter.rect_stroke(
            Rect::from_center_size(c, vec2(15., 12.)),
            2,
            pen,
            StrokeKind::Inside,
        );
        if index == 1 {
            painter.vline(c.x, c.y - 5. ..=c.y + 5., pen);
        }
        for y in [-2.5, 0., 2.5] {
            let end = if index == 1 {
                -1.5
            } else if y > 0. {
                1.
            } else {
                5.
            };
            painter.hline(c.x - 5. ..=c.x + end, c.y + y, pen);
        }
    }
}

pub fn zoom_controls(ui: &mut egui::Ui, zoom: &mut Zoom, preview_open: bool) {
    zoom_row(ui, zoom, preview_open, false, zoom.label());
}

/// Show the actual percentage beside the width toggle. An explicit zoom
/// choice exits automatic width even if the current scale is already 100%.
pub fn page_zoom_controls(ui: &mut egui::Ui, zoom: &mut Zoom, fit_width: bool) -> bool {
    let label = format!("{:.0}%", zoom.scale() * 100.);
    zoom_row(ui, zoom, true, fit_width, label)
}

fn zoom_row(
    ui: &mut egui::Ui,
    zoom: &mut Zoom,
    preview_open: bool,
    fit_width: bool,
    label: String,
) -> bool {
    let mut chosen = false;
    // The status bar lays out controls from right to left.
    ui.spacing_mut().item_spacing.x = 4.0;
    for (label, step, enabled) in [
        (
            tr("Zoom to Fit", "Tilpass til vinduet"),
            0,
            fit_width || matches!(zoom, Zoom::Fixed(_)),
        ),
        (tr("Zoom In", "Zoom inn"), 1, zoom.scale() < crate::MAX_ZOOM),
        (
            tr("Zoom Out", "Zoom ut"),
            -1,
            zoom.scale() > crate::MIN_ZOOM,
        ),
    ] {
        let enabled = preview_open && enabled;
        let button = egui::Button::new("")
            .frame(false)
            .min_size(vec2(24.0, 22.0));
        let response = ui.add_enabled(enabled, button).on_hover_text(label);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let center = response.rect.center();
        let ink = ui.style().interact(&response);
        if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
            ui.painter().rect_filled(response.rect, 4, ink.weak_bg_fill);
        }
        let stroke = Stroke::new(
            1.3_f32,
            if enabled {
                ink.text_color()
            } else {
                ui.visuals().weak_text_color()
            },
        );
        if step == 0 {
            for x in [-1.0, 1.0] {
                for y in [-1.0, 1.0] {
                    let corner = center + vec2(x * 6.0, y * 6.0);
                    ui.painter()
                        .line_segment([corner, corner - vec2(4.0 * x, 0.0)], stroke);
                    ui.painter()
                        .line_segment([corner, corner - vec2(0.0, 4.0 * y)], stroke);
                }
            }
        } else {
            ui.painter()
                .hline(center.x - 5.0..=center.x + 5.0, center.y, stroke);
            if step > 0 {
                ui.painter()
                    .vline(center.x, center.y - 5.0..=center.y + 5.0, stroke);
            }
        }
        if response.clicked() {
            chosen = true;
            zoom.step(step);
            ui.ctx().request_repaint();
        }
    }
    if preview_open {
        let hint = match zoom {
            Zoom::Fit(_) => tr(
                "The page resizes with the panel. Click for a fixed 100% zoom.",
                "Siden følger panelbredden. Klikk for å låse zoom til 100 %.",
            ),
            Zoom::Fixed(_) => tr(
                "Zoom stays fixed when you resize panels. Click here for 100% or use the four-corner button to fit the page.",
                "Zoom er låst når du endrer panelbredden. Klikk her for 100 % eller på knappen med fire hjørner for å tilpasse siden.",
            ),
        };
        let response = status_action(ui, &label, hint);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
        if response.clicked() {
            chosen = true;
            *zoom = Zoom::Fixed(1.);
            ui.ctx().request_repaint();
        }
    }
    chosen
}

pub enum Button {
    CopyResult,
    Find(bool),
    Spelling(bool),
    Tools(bool),
    Outline(bool),
    Values(bool),
    Layout(bool),
}

impl Button {
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let (label, shortcut, selected) = match self {
            Self::CopyResult => (
                tr("Copy Result", "Kopier resultat"),
                Some(crate::platform::shortcut("Shift–⌘C", "Ctrl+Shift+C").into()),
                None,
            ),
            Self::Find(active) => (
                tr("Find", "Finn"),
                Some(crate::platform::shortcut("⌘F", "Ctrl+F").into()),
                Some(active),
            ),
            Self::Spelling(active) => (
                tr("Spelling", "Stavekontroll"),
                Some(ui.ctx().format_shortcut(&crate::shortcuts::TOGGLE)),
                Some(active),
            ),
            Self::Tools(active) => (tr("Tools", "Verktøy"), None, Some(active)),
            Self::Values(active) => (tr("Values", "Verdier"), None, Some(active)),
            Self::Outline(active) => (tr("Outline", "Disposisjon"), None, Some(active)),
            Self::Layout(open) => (
                crate::page_layout::title(),
                Some(crate::platform::shortcut("Shift–⌘,", "Ctrl+Shift+,").into()),
                Some(open),
            ),
        };
        self.show_caption(ui, label, shortcut, selected)
    }

    /// Use the editor's own panel control for a differently named side panel.
    pub fn side_panel(ui: &mut egui::Ui, label: &str, right: bool, open: bool) -> egui::Response {
        let icon = if right {
            Self::Layout(open)
        } else {
            Self::Outline(open)
        };
        icon.show_caption(ui, label, None, Some(open))
    }

    /// Render an editor-specific label and the current native menu shortcut.
    pub fn show_caption(
        self,
        ui: &mut egui::Ui,
        label: &str,
        shortcut: Option<String>,
        selected: Option<bool>,
    ) -> egui::Response {
        let mut caption = egui::text::LayoutJob::default();
        caption.append(
            label,
            18.0,
            egui::TextFormat::simple(
                egui::TextStyle::Button.resolve(ui.style()),
                Color32::PLACEHOLDER,
            ),
        );
        let active = selected.unwrap_or(false);
        let response = ui.add(
            egui::Button::new(caption)
                .min_size(vec2(0.0, BUTTON_HEIGHT))
                .corner_radius(4)
                .selected(active),
        );
        if let Some(selected) = selected {
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
            });
        }
        let color = ui
            .style()
            .interact_selectable(&response, active)
            .text_color();
        let hint = match self {
            Self::CopyResult => {
                tr("Copy the current result", "Kopier gjeldende resultat").to_owned()
            }
            Self::Find(true) => tr("Close search", "Lukk søk").into(),
            Self::Find(false) => tr("Find text", "Finn tekst").into(),
            Self::Spelling(true) => tr("Close spelling review", "Lukk stavekontrollen").into(),
            Self::Spelling(false) => tr("Check spelling", "Kontroller stavemåten").into(),
            Self::Tools(true) => tr("Hide the tools panel", "Skjul verktøypanelet").into(),
            Self::Tools(false) => tr("Show the tools panel", "Vis verktøypanelet").into(),
            _ if active => tr_format!("Hide {label}", "Skjul {label}"),
            _ => tr_format!("Show {label}", "Vis {label}"),
        };
        self.paint(
            ui.painter(),
            response.rect.left_center() + vec2(ui.spacing().button_padding.x + 6.0, 0.0),
            color,
        );
        response.on_hover_text(if let Some(key) = shortcut {
            format!("{hint} ({key})")
        } else {
            hint
        })
    }

    fn paint(self, painter: &egui::Painter, center: Pos2, color: Color32) {
        let stroke = Stroke::new(1.0_f32, color);
        let icon = Rect::from_center_size(center, vec2(14.0, 11.0));
        match self {
            Self::CopyResult => {
                let page = Rect::from_min_size(center + vec2(-3., -3.), vec2(9., 10.));
                painter.rect_stroke(page, 1., stroke, StrokeKind::Inside);
                painter.add(egui::Shape::line(
                    vec![
                        center + vec2(-4., 3.),
                        center + vec2(-6., 3.),
                        center + vec2(-6., -6.),
                        center + vec2(2., -6.),
                        center + vec2(2., -4.),
                    ],
                    stroke,
                ));
            }
            Self::Find(_) => {
                painter.circle_stroke(center + vec2(-1.5, -1.5), 4.25, stroke);
                painter.line_segment([center + vec2(1.5, 1.5), center + vec2(5.5, 5.5)], stroke);
            }
            Self::Spelling(_) => {
                painter.add(egui::Shape::line(
                    vec![
                        center + vec2(-7.0, 3.5),
                        center + vec2(-4.0, -4.5),
                        center + vec2(-1.0, 3.5),
                    ],
                    stroke,
                ));
                painter.line_segment([center + vec2(-6.0, 1.0), center + vec2(-2.0, 1.0)], stroke);
                painter.add(egui::Shape::line(
                    vec![
                        center + vec2(0.0, 0.5),
                        center + vec2(2.5, 3.0),
                        center + vec2(7.0, -2.0),
                    ],
                    stroke,
                ));
            }
            Self::Values(_) => {
                for (y, x) in [(-4., -2.), (0., 3.), (4., 0.)] {
                    painter.line_segment([center + vec2(-6., y), center + vec2(6., y)], stroke);
                    painter.circle_filled(center + vec2(x, y), 1.8, stroke.color);
                }
            }
            Self::Layout(active) | Self::Outline(active) | Self::Tools(active) => {
                let (divider, from, to) = match self {
                    Self::Layout(_) => (icon.right() - 5.0, icon.right() - 5.0, icon.right() - 1.0),
                    _ => (icon.left() + 5.0, icon.left() + 1.0, icon.left() + 5.0),
                };
                painter.rect_stroke(icon, 2.0, stroke, StrokeKind::Inside);
                painter.line_segment(
                    [
                        egui::pos2(divider, icon.top()),
                        egui::pos2(divider, icon.bottom()),
                    ],
                    stroke,
                );
                if matches!(self, Self::Tools(_)) {
                    for dy in [-2.7, 0., 2.7] {
                        painter.circle_filled(
                            egui::pos2((from + to) * 0.5, center.y + dy),
                            0.8,
                            color,
                        );
                    }
                } else if active {
                    painter.rect_filled(
                        Rect::from_min_max(
                            egui::pos2(from, icon.top() + 1.0),
                            egui::pos2(to, icon.bottom() - 1.0),
                        ),
                        0.0,
                        color,
                    );
                }
            }
        }
    }
}

pub fn editor_tool_bar<R>(ui: &mut egui::Ui, controls: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let bar = egui::Frame::new()
        .fill(ui.visuals().panel_fill)
        .inner_margin(egui::Margin::symmetric(18, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().interact_size.y = 24.0;
            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
            ui.spacing_mut().button_padding = vec2(7.0, 3.0);
            controls(ui)
        });
    let rect = bar.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        ui.visuals().window_stroke,
    );
    bar.inner
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Navigation {
    Previous,
    Next,
    Done,
}

pub fn find_bar(
    ui: &mut egui::Ui,
    find: &mut crate::writing::Find,
    editor: egui::Id,
    text: &str,
    revision: u64,
    escape_active: bool,
) -> (Option<Navigation>, Option<bool>) {
    editor_tool_bar(ui, |ui| {
        let nav = find_controls(ui, find, editor, text, revision, escape_active);
        let replace = if find.replace && nav != Some(Navigation::Done) {
            replace_controls(ui, find)
        } else {
            None
        };
        (nav, replace)
    })
}

/// Returns whether to replace just the selected match or all matches.
fn replace_controls(ui: &mut egui::Ui, find: &mut crate::writing::Find) -> Option<bool> {
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut find.replacement)
                .hint_text(tr("Replace with", "Erstatt med"))
                .min_size(vec2(0.0, 24.0))
                .margin(egui::Margin::symmetric(6, 3))
                .desired_width((ui.available_width() - 12.0).clamp(32.0, 160.0)),
        );
        let enabled = !find.matches.is_empty();
        let replace = ui
            .add_enabled(enabled, egui::Button::new(tr("Replace", "Erstatt")))
            .clicked();
        let replace_all = ui
            .add_enabled(
                enabled,
                egui::Button::new(tr("Replace All", "Erstatt alle")),
            )
            .clicked();
        (replace || replace_all).then_some(replace_all)
    })
    .inner
}

pub fn find_controls(
    ui: &mut egui::Ui,
    find: &mut crate::writing::Find,
    editor: egui::Id,
    text: &str,
    revision: u64,
    escape_active: bool,
) -> Option<Navigation> {
    use crate::platform;
    use egui::{Key, Modifiers, Vec2};
    find.ensure_current(text, revision);
    ui.horizontal_wrapped(|ui| {
        let search_id = editor.with("find-query");
        let (return_previous, return_next) = if ui.memory(|memory| memory.has_focus(search_id)) {
            ui.input_mut(|input| {
                (
                    input.consume_key(Modifiers::SHIFT, Key::Enter),
                    input.consume_key(Modifiers::NONE, Key::Enter),
                )
            })
        } else {
            (false, false)
        };
        let search = ui.add(
            egui::TextEdit::singleline(&mut find.query)
                .id(search_id)
                .return_key(None)
                .hint_text(tr("Find in document", "Finn i dokumentet"))
                .min_size(Vec2::new(0.0, 24.0))
                .margin(egui::Margin::symmetric(6, 3))
                .desired_width((ui.available_width() - 12.0).clamp(32.0, 160.0)),
        );
        if std::mem::take(&mut find.focus) {
            search.request_focus();
        }
        if search.changed() {
            find.refresh(text, revision);
        }
        let total = find.matches.len();
        ui.add(egui::Label::new(egui::RichText::new(find.status()).weak()).extend());
        let navigation = editor_navigation(
            ui,
            [total > 0; 2],
            [
                platform::shortcut("⇧⌘G", "Ctrl+Shift+G").into(),
                platform::shortcut("⌘G", "Ctrl+G").into(),
            ],
        );
        let previous = navigation == Some(Navigation::Previous) || return_previous;
        let next = navigation == Some(Navigation::Next) || return_next || search.changed();
        if previous || next {
            search.request_focus();
        }
        let done = navigation == Some(Navigation::Done)
            || escape_active
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if done {
            Some(Navigation::Done)
        } else if previous {
            Some(Navigation::Previous)
        } else if next {
            Some(Navigation::Next)
        } else {
            None
        }
    })
    .inner
}
pub fn editor_navigation(
    ui: &mut egui::Ui,
    enabled: [bool; 2],
    shortcuts: [String; 2],
) -> Option<Navigation> {
    let width = 2.0 * 24.0 + 44.0 + 2.0 * ui.spacing().item_spacing.x;
    if ui.available_size_before_wrap().x < width {
        ui.end_row();
    }
    let mut action = None;
    for (icon, name, direction, enabled, shortcut) in [
        (
            "↑",
            tr("Previous match", "Forrige treff"),
            Navigation::Previous,
            enabled[0],
            &shortcuts[0],
        ),
        (
            "↓",
            tr("Next match", "Neste treff"),
            Navigation::Next,
            enabled[1],
            &shortcuts[1],
        ),
    ] {
        let response = ui.add_enabled(enabled, egui::Button::new(icon).min_size(vec2(24.0, 24.0)));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
        if response
            .on_hover_text(format!("{name} ({shortcut})"))
            .clicked()
        {
            action = Some(direction);
        }
    }
    if ui
        .add(egui::Button::new(tr("Done", "Ferdig")).min_size(vec2(44.0, 24.0)))
        .on_hover_text(tr(
            "Return to the editor (Esc)",
            "Tilbake til redigering (Esc)",
        ))
        .clicked()
    {
        action = Some(Navigation::Done);
    }
    action
}

pub fn bar_frame(ctx: &egui::Context, vertical: i8) -> egui::Frame {
    egui::Frame::side_top_panel(&ctx.global_style())
        .inner_margin(egui::Margin::symmetric(12, vertical))
}

// All four apps reserve the full window width before opening side panels.
pub fn top_panel(ctx: &egui::Context, id: &'static str) -> egui::Panel {
    egui::Panel::top(id).frame(bar_frame(ctx, 7))
}

pub fn status_panel(ctx: &egui::Context, id: &'static str) -> egui::Panel {
    egui::Panel::bottom(id).frame(bar_frame(ctx, 4))
}

/// The tools belong to the source editor. Opening them in PDF mode
/// restores Split without changing the other panel preferences.
pub fn tools_button(ui: &mut egui::Ui, open: &mut bool, pdf_only: &mut bool) {
    if ui.ctx().content_rect().width() < 900. {
        ui.spacing_mut().button_padding.x = 5.;
        ui.spacing_mut().item_spacing.x = 4.;
    }
    if Button::Tools(*open && !*pdf_only).show(ui).clicked() {
        *open = *pdf_only || !*open;
        *pdf_only = false;
    }
}

pub fn status_text(ui: &egui::Ui, value: impl Into<String>) -> egui::RichText {
    egui::RichText::new(value)
        .size(11.5)
        .color(crate::secondary_ink(ui))
}

fn status_action(ui: &mut egui::Ui, label: &str, hint: &str) -> egui::Response {
    let text = status_text(ui, label);
    ui.add(
        egui::Label::new(text)
            .selectable(false)
            .extend()
            .sense(egui::Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .on_hover_text(hint)
}

fn status_toggle(ui: &mut egui::Ui, label: &str, on: bool, hint: &str) -> bool {
    let response = status_action(ui, label, hint);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), on, label)
    });
    response.clicked()
}

/// Draw right to left after the zoom controls. Each editor handles its own
/// navigation when the user toggles synchronization.
pub fn save_and_sync(
    ui: &mut egui::Ui,
    auto_save: &mut bool,
    saves: &crate::autosave::Autosave<impl crate::autosave::DraftStore>,
    document: &impl crate::autosave::Source,
    watch: &crate::desktop::FileWatch,
    paused: bool,
) -> bool {
    let label = status_text(
        ui,
        if saves.failure().is_some() {
            saves.label(*auto_save, document)
        } else if watch.unavailable {
            tr("File unavailable", "Fil utilgjengelig")
        } else if watch.changed {
            tr("Check file", "Sjekk filen")
        } else if watch.read_only {
            tr("Read-only", "Skrivebeskyttet")
        } else {
            saves.label(*auto_save, document)
        },
    );
    if let Some(message) = saves.failure() {
        ui.label(label.color(ui.visuals().error_fg_color))
            .on_hover_text(message);
    } else {
        ui.label(label);
    }
    ui.separator();
    if status_toggle(
        ui,
        if !*auto_save {
            tr("Auto Save off", "Autolagring av")
        } else if saves.eligible(document) {
            tr("Auto Save on", "Autolagring på")
        } else {
            tr("Auto Save paused", "Autolagring satt på pause")
        },
        *auto_save,
        crate::preferences::auto_save_hint(),
    ) {
        *auto_save = !*auto_save;
        ui.ctx().request_repaint();
    }
    ui.separator();
    status_toggle(
        ui,
        if paused {
            tr("Preview sync off", "Synkronisering av")
        } else {
            tr("Preview sync on", "Synkronisering på")
        },
        !paused,
        tr(
            "Toggle synchronized scrolling between the editor and preview.",
            "Slå synkronisert rulling mellom redigering og forhåndsvisning av eller på.",
        ),
    )
}

pub fn status(
    ui: &mut egui::Ui,
    zoom: &mut Zoom,
    preview_open: bool,
    sync: &mut crate::preview::ScrollSync,
    (auto_save, saves, document, watch): (
        &mut bool,
        &crate::autosave::Autosave,
        &impl crate::autosave::Source,
        &crate::desktop::FileWatch,
    ),
    has_diagnostics: bool,
    counts: impl FnOnce(&mut egui::Ui),
) {
    // Reserve a separate row for diagnostics and counts when the controls
    // would otherwise push the first message outside the window.
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    if ui.available_width() < 800. {
        ui.spacing_mut().item_spacing.x = 3.;
    }
    let counts = if has_diagnostics && ui.available_width() < 980. {
        ui.horizontal(|ui| ui.with_layout(rtl, counts));
        None
    } else {
        Some(counts)
    };
    ui.horizontal(|ui| {
        ui.with_layout(rtl, |ui| {
            ui.scope(|ui| zoom_controls(ui, zoom, preview_open));
            ui.separator();
            if save_and_sync(ui, auto_save, saves, document, watch, sync.paused) {
                sync.toggle();
                ui.ctx().request_repaint();
            }
            if let Some(counts) = counts {
                ui.separator();
                counts(ui);
            }
        })
    });
}

pub fn counts(ui: &mut egui::Ui, count: Option<String>, (line, column): (usize, usize)) {
    if let Some(count) = count {
        ui.label(status_text(ui, count));
        ui.separator();
    }
    ui.label(status_text(
        ui,
        tr_format!(
            "Line {line}, Column {column}",
            "Linje {line}, kolonne {column}"
        ),
    ));
}

pub fn menu_button<R>(
    ui: &mut egui::Ui,
    button: egui::Button<'_>,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let (response, popup) = egui::containers::menu::MenuButton::from_button(button).ui(ui, content);
    egui::InnerResponse {
        response,
        inner: popup.map(|p| p.inner),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_switch_centers_when_possible_and_accepts_drag_and_keyboard() {
        use egui::{Event, Key, Modifiers, PointerButton};
        for (width, dark) in [(690., true), (1700., false)] {
            let ctx = egui::Context::default();
            crate::fonts::install_fonts(&ctx);
            crate::chrome::install(&ctx, dark);
            let mut mode = (true, false);
            let mut frame = |events| {
                let mut group = egui::Id::NULL;
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, 460.));
                crate::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |root| {
                        top_panel(&ctx, "view-test").show(root, |ui| {
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    tools_button(ui, &mut true, &mut false);
                                    let outline = Button::Outline(false).show(ui);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            Button::Layout(true).show(ui);
                                            Button::Spelling(false).show(ui);
                                            let find = Button::Find(false).show(ui);
                                            group = ui.scope_id().with("view-mode");
                                            views(ui, &mut mode.0, &mut mode.1);
                                            let first =
                                                ctx.read_response(group.with(0usize)).unwrap();
                                            let last =
                                                ctx.read_response(group.with(2usize)).unwrap();
                                            assert!(first.rect.left() > outline.rect.right());
                                            assert!(last.rect.right() < find.rect.left());
                                        },
                                    );
                                },
                            );
                        });
                    },
                );
                let buttons = [0usize, 1, 2].map(|i| ctx.read_response(group.with(i)).unwrap());
                assert!(buttons.iter().all(|b| screen.contains_rect(b.rect)));
                (mode, buttons)
            };
            let (_, buttons) = frame(vec![]);
            if width > 1000. {
                assert!((buttons[1].rect.center().x - width / 2.).abs() < 1.);
            }
            let [source, split, pdf] = buttons.map(|b| b.rect.center());
            let pointer = |pos, pressed| {
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]
            };
            frame(pointer(split, true));
            assert_eq!(frame(vec![Event::PointerMoved(pdf)]).0, (true, false));
            assert_eq!(frame(pointer(pdf, false)).0, (true, true));
            frame(pointer(source, true));
            let (mode, buttons) = frame(pointer(source, false));
            assert_eq!(mode, (false, false));
            buttons[0].request_focus();
            let key = |key| {
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]
            };
            assert_eq!(frame(key(Key::ArrowRight)).0, (true, false));
            assert_eq!(frame(key(Key::ArrowRight)).0, (true, true));
            assert_eq!(frame(key(Key::ArrowLeft)).0, (true, false));
        }
    }

    #[test]
    fn counts_preview_sync_and_save_status_share_one_row() {
        let ctx = egui::Context::default();
        crate::fonts::install_fonts(&ctx);
        let saves = crate::autosave::Autosave::default();
        let doc = crate::document::Document::default();
        for (dark, count) in [(false, "0 words"), (true, "100 calculations")] {
            crate::chrome::install(&ctx, dark);
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(690., 460.));
            let output = crate::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |root| {
                    let ctx = &root.ctx().clone();
                    egui::Panel::bottom("status")
                        .frame(bar_frame(ctx, 4))
                        .show(root, |ui| {
                            let mut preferred = true;
                            let mut zoom = Zoom::Fixed(0.58);
                            status(
                                ui,
                                &mut zoom,
                                true,
                                &mut Default::default(),
                                (&mut preferred, &saves, &doc, &Default::default()),
                                false,
                                |ui| counts(ui, Some(count.into()), (123, 45)),
                            );
                        });
                },
            );
            let labels = [
                "Line 123, Column 45",
                count,
                "Preview sync on",
                "Auto Save paused",
                "Not saved yet",
                "58%",
            ];
            let rects = labels.map(|label| {
                output
                    .shapes
                    .iter()
                    .find_map(|item| {
                        let egui::Shape::Text(text) = &item.shape else {
                            return None;
                        };
                        if text.galley.text() != label {
                            return None;
                        }
                        assert_eq!(text.galley.job.sections[0].format.font_id.size, 11.5);
                        let rect = text.visual_bounding_rect();
                        assert!(
                            screen.contains_rect(rect) && item.clip_rect.contains_rect(rect),
                            "{label} {rect:?}"
                        );
                        Some(rect)
                    })
                    .expect(label)
            });
            for pair in rects.windows(2) {
                assert!(pair[0].right() < pair[1].left());
                assert!((pair[0].center().y - pair[1].center().y).abs() < 2.);
            }
        }
    }

    #[test]
    fn manual_zoom_starts_at_fit_and_stays_fixed_across_resizes() {
        let mut zoom = Zoom::default();
        zoom.update_fit(0.3);
        zoom.step(-1);
        assert_eq!(zoom.label(), "25%");
        zoom.update_fit(0.85);
        assert_eq!(zoom.scale(), 0.25);
        zoom.step(0);
        zoom.update_fit(0.85);
        assert_eq!(zoom.label(), tr("Fit", "Tilpass"));
        zoom.step(1);
        assert_eq!(zoom.label(), "102%");
        zoom.update_fit(0.4);
        assert_eq!(zoom.label(), "102%");
        zoom.step(100);
        assert_eq!(zoom.scale(), crate::MAX_ZOOM);
        zoom.step(-200);
        assert_eq!(zoom.scale(), crate::MIN_ZOOM);
    }
}
