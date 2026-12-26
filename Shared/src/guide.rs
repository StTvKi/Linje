use eframe::egui::{
    self, FontId, Layout, RichText,
    text::{LayoutJob, TextFormat},
};

use crate::{
    document_style::Family,
    fonts::writing_font,
    markdown::{Block, BlockKind, Span},
    paper::{Ink, preview_color},
};

pub fn document(ui: &mut egui::Ui, blocks: &[Block]) {
    let dark = ui.visuals().dark_mode;
    let inset = (ui.available_width() * 0.075).clamp(18.0, 48.0) as i8;
    egui::Frame::new()
        .fill(preview_color(dark, Ink::Paper))
        .inner_margin(egui::Margin::symmetric(inset, 24))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let width = ui.available_width().min(610.0);
            ui.with_layout(Layout::top_down(egui::Align::Center), |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 0.0),
                    Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(width);
                        let mut first = true;
                        for block in blocks {
                            match block.kind {
                                BlockKind::Heading(level) => {
                                    if !first {
                                        ui.add_space(if level == 1 { 14.0 } else { 15.0 });
                                    }
                                    paragraph(ui, &block.spans, Some(level), dark);
                                }
                                BlockKind::Text => {
                                    paragraph(ui, &block.spans, None, dark);
                                }
                                BlockKind::Code => code(ui, &block.spans, dark),
                                BlockKind::Rule => {
                                    ui.separator();
                                }
                                _ => {}
                            }
                            first = false;
                        }
                    },
                );
            });
        });
}

fn paragraph(ui: &mut egui::Ui, spans: &[Span], heading: Option<usize>, dark: bool) {
    let (title, body) = (Family::Georgia, Family::Georgia);
    let (family, size, line_height) = match heading {
        Some(1) => (title, 34.0, 42.0),
        Some(_) => (title, 22.0, 29.0),
        None => (body, 16.0, 24.0),
    };
    let mut job = LayoutJob::default();
    for span in spans {
        job.append(
            &span.text,
            0.0,
            TextFormat {
                font_id: if span.code {
                    FontId::monospace(size - 2.0)
                } else {
                    writing_font(family, size, span.bold, span.italic)
                },
                line_height: Some(line_height),
                color: preview_color(dark, Ink::Body),
                ..Default::default()
            },
        );
    }
    ui.add(egui::Label::new(job).wrap().selectable(true));
}

fn code(ui: &mut egui::Ui, spans: &[Span], dark: bool) {
    let text: String = spans.iter().map(|span| span.text.as_str()).collect();
    egui::Frame::new()
        .fill(preview_color(dark, Ink::Code))
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(text.trim_end_matches('\n'))
                        .font(FontId::monospace(13.0))
                        .color(preview_color(dark, Ink::Body)),
                )
                .wrap()
                .selectable(true),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn help_fonts_cover_menu_paths_and_shortcuts() {
        let ctx = egui::Context::default();
        crate::fonts::install_fonts(&ctx);
        let family = Family::Georgia;
        let _ = crate::desktop::test_frame(&ctx, egui::RawInput::default(), |root| {
            let ctx = &root.ctx().clone();
            ctx.fonts_mut(|fonts| {
                for bold in [false, true] {
                    let font = writing_font(family, 16.0, bold, false);
                    assert!(fonts.has_glyphs(&font, crate::platform::shortcut("›→⌘…", "›→Ctrl+…")));
                }
            });
        });
    }
}
