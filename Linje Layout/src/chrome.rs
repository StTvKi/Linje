pub use ark_desktop::{
    capture_window,
    chrome::{color, workspace_color},
    desktop::line_numbers as paint_line_numbers,
    preview::text_margin,
    secondary_ink,
    toolbar::{Zoom, bar_frame, status_text, zoom_controls},
};
use eframe::egui;

pub fn install(ctx: &egui::Context) {
    for dark in [false, true] {
        ark_desktop::chrome::install(ctx, dark);
    }
    ark_desktop::fonts::install_fonts(ctx);
}
const PANE_MARGIN: i8 = 18;

// Panel persists even a temporary clamp. Restore the user's preferred
// width (outline) or fraction (preview) before applying the current limits.
pub fn divider(root: &egui::Ui, id: egui::Id, default: f32) -> f32 {
    root.data_mut(|data| {
        data.remove::<egui::containers::panel::PanelState>(root.scope_id().with(id));
        data.get_temp::<f32>(id).unwrap_or(default)
    })
}

pub fn page_panel(root: &mut eframe::egui::Ui, outline: bool, show: impl FnOnce(&mut egui::Ui)) {
    let ctx = &root.ctx().clone();
    let width = root.available_rect_before_wrap().width();
    let id = egui::Id::unique(if outline { "page_with_outline" } else { "page" });
    let fraction = divider(root, id, 0.54);
    let editor_min = if outline { 275. } else { 320. };
    let max = (width - editor_min).max(180.);
    let min = 250_f32.min(max);
    let preferred = (width * fraction).clamp(min, max);
    egui::Panel::right(id)
        .default_size(preferred)
        .size_range(min..=max)
        .resizable(true)
        .frame(
            egui::Frame::side_top_panel(&ctx.global_style())
                .fill(crate::chrome::workspace_color(
                    ctx.global_style().visuals.dark_mode,
                ))
                .inner_margin(PANE_MARGIN),
        )
        .show(root, |ui| {
            // The empty page and recent files can be much narrower than the pane.
            ui.take_available_width();
            show(ui);
        });
    // Track the divider, independent of the width of the rendered contents.
    let actual = width - root.available_rect_before_wrap().width();
    if (actual - preferred).abs() > 0.5 && width > 0. {
        ctx.data_mut(|data| data.insert_temp(id, actual / width));
    }
}
