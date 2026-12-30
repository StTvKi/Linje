use crate::locale::pick as tr;
use eframe::egui::{self, Align, Color32, Id, Layout, RichText, Sense, Vec2, vec2};

/// Floating editors keep the source selection locked until Apply or Cancel.
/// Use the window's own edge handles, drag behavior and remembered geometry.
pub fn editor(
    ctx: &egui::Context,
    title: &str,
    default_size: Vec2,
    content: impl FnOnce(&mut egui::Ui),
) {
    let id = Id::unique(title);
    let layer = egui::LayerId::new(egui::Order::Foreground, id);
    ctx.memory_mut(|m| m.set_modal_layer(layer));
    let screen = ctx.content_rect();
    ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, id.with("shade")))
        .rect_filled(
            screen,
            0,
            Color32::from_black_alpha(if ctx.global_style().visuals.dark_mode {
                100
            } else {
                65
            }),
        );
    let frame = egui::Frame::window(&ctx.global_style()).inner_margin(16);
    let bounds = screen.shrink(5.);
    let margin = frame.total_margin().sum();
    let max_size = (bounds.size() - margin).max(Vec2::splat(1.));
    let size = default_size.min(max_size);
    egui::Window::new(title)
        .id(id)
        .order(layer.order)
        .frame(frame)
        .title_bar(false)
        .collapsible(false)
        .movable(true)
        .resizable(true)
        .constrain_to(bounds)
        .default_pos(screen.center() - (size + margin) * 0.5)
        .default_size(size)
        .min_size(vec2(560., 316.).min(size))
        .max_size(max_size)
        .show(ctx, |ui| {
            let ui = &mut bounded_content(ui);
            let handle = egui::Rect::from_min_size(
                ui.min_rect().min - vec2(10., 10.),
                vec2(ui.available_width() + 20., 36.),
            );
            if ui.rect_contains_pointer(handle) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            content(ui);
        });
}

// Resize and Window grow to the previous content bounds by default. Reserve
// only the requested rectangle, even when a child needs more space.
fn bounded_content(ui: &mut egui::Ui) -> egui::Ui {
    let rect = ui.available_rect_before_wrap();
    ui.set_min_size(rect.size());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.shrink_clip_rect(rect);
    child
}

fn draw_grip(ui: &egui::Ui, grip: egui::Rect) {
    for x in [-2., 2.] {
        for y in [-4., 0., 4.] {
            ui.painter()
                .circle_filled(grip.center() + vec2(x, y), 1., crate::secondary_ink(ui));
        }
    }
}

pub fn editor_title(ui: &mut egui::Ui, title: &str, detail: &str) {
    ui.horizontal(|ui| {
        let (grip, _) = ui.allocate_exact_size(vec2(9., 16.), Sense::hover());
        draw_grip(ui, grip);
        ui.add(egui::Label::new(RichText::new(title).heading()).selectable(false));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(detail)
                    .size(12.)
                    .color(crate::secondary_ink(ui)),
            );
        });
    });
    ui.separator();
}

/// Enable title dragging for this application, including its shared About dialog.
pub fn enable_title_drag(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("dialog-title-drag"), true));
}

/// A modal with fixed controls around a body that can scroll independently.
pub fn show<B, F>(
    ctx: &egui::Context,
    (id, title): (&'static str, &str),
    default_size: [f32; 2],
    header: impl FnOnce(&mut egui::Ui),
    body_id: impl std::hash::Hash + std::fmt::Debug,
    body: impl FnOnce(&mut egui::Ui) -> B,
    footer: impl FnOnce(&mut egui::Ui, B) -> F,
) -> egui::ModalResponse<F> {
    let id = Id::unique(id);
    let screen = ctx.content_rect();
    let bounds = screen.shrink(14.0);
    let frame = egui::Frame::window(&ctx.global_style()).inner_margin(0);
    let max_size = (bounds.size() - frame.total_margin().sum()).max(Vec2::splat(1.0));
    let min_size = vec2(300.0, 156.0).min(max_size);
    let size = Vec2::from(default_size).clamp(min_size, max_size);
    let movable = ctx.data(|d| {
        d.get_temp::<bool>(Id::unique("dialog-title-drag"))
            .unwrap_or(false)
    });
    let handle = id.with("move-dialog");
    let mut area = egui::Area::new(id)
        .kind(egui::UiKind::Modal)
        .order(egui::Order::Foreground)
        .sense(Sense::hover())
        .movable(false)
        .default_pos(bounds.center() - size * 0.5)
        .default_size(size)
        .constrain_to(screen);

    // The modal consumes drags over its backdrop and body. Move only from the
    // title, before drawing, so the hit targets and visible controls stay together.
    if movable
        && let Some(drag) = ctx.read_response(handle)
        && drag.dragged()
        && let Some(rect) = ctx.memory(|m| m.area_rect(id))
        && let Some((origin, pointer)) =
            ctx.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()))
    {
        // A click may arrive in the same frame as the first pointer move.

        let offset = ctx.data_mut(|data| {
            if drag.drag_started() {
                data.insert_temp(handle, origin - rect.min);
            }
            data.get_temp::<Vec2>(handle).unwrap_or(origin - rect.min)
        });
        area = area.current_pos(pointer - offset);
    }

    egui::Modal::new(id)
        .area(area)
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(
            if ctx.global_style().visuals.dark_mode {
                115
            } else {
                58
            },
        ))
        .show(ctx, |ui| {
            egui::Resize::default()
                .id(id.with("size"))
                .min_size(min_size)
                .max_size(max_size)
                .default_size(size)
                .with_stroke(false)
                .show(ui, |ui| {
                    let ui = &mut bounded_content(ui);
                    let spacing = ui.spacing().item_spacing.y;
                    ui.spacing_mut().item_spacing.y = 0.0;
                    egui::Frame::new()
                        .fill(ui.visuals().panel_fill)
                        .corner_radius(egui::CornerRadius {
                            nw: 8,
                            ne: 8,
                            ..Default::default()
                        })
                        .inner_margin(egui::Margin::symmetric(17, 10))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = spacing;
                            ui.set_min_width(ui.available_width());
                            if movable {
                                let row = ui.horizontal(|ui| {
                                    let (grip, _) =
                                        ui.allocate_exact_size(vec2(9., 16.), Sense::hover());
                                    draw_grip(ui, grip);
                                    ui.add(
                                        egui::Label::new(RichText::new(title).heading())
                                            .selectable(false),
                                    );
                                });
                                let mut rect = row.response.rect.expand2(vec2(16., 0.));
                                rect.min.y -= 10.;
                                rect.max.x = ui.max_rect().right() + 16.;
                                ui.interact(rect, handle, Sense::drag())
                                    .on_hover_cursor(egui::CursorIcon::Grab)
                                    .on_hover_text(tr("Drag to move", "Dra for å flytte"));
                                if ui.ctx().is_being_dragged(handle) {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                }
                            } else {
                                crate::chrome::section(ui, title);
                            }
                            ui.horizontal_wrapped(header);
                        });
                    rule(ui);

                    let footer_height = ui.spacing().interact_size.y + 13.0;
                    let height = (ui.available_height() - footer_height - 1.0).max(0.0);
                    ui.spacing_mut().scroll = dialog_scroll_style();
                    let body = egui::ScrollArea::both()
                        .scroll_source(egui::scroll_area::ScrollSource {
                            drag: egui::scroll_area::DragScroll::Never,
                            ..Default::default()
                        })
                        .id_salt(body_id)
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = spacing;
                            body(ui)
                        })
                        .inner;
                    rule(ui);

                    egui::Frame::new()
                        .fill(ui.visuals().panel_fill)
                        .corner_radius(egui::CornerRadius {
                            sw: 8,
                            se: 8,
                            ..Default::default()
                        })
                        .inner_margin(egui::Margin {
                            left: 17,
                            right: 21,
                            top: 7,
                            bottom: 6,
                        })
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), ui.spacing().interact_size.y),
                                Layout::right_to_left(Align::Center),
                                |ui| footer(ui, body),
                            )
                            .inner
                        })
                        .inner
                })
        })
}

pub fn body_frame() -> egui::Frame {
    egui::Frame::new().inner_margin(egui::Margin::symmetric(19, 15))
}

pub fn status(ui: &mut egui::Ui, message: &str) {
    ui.label(RichText::new(message).weak());
}

fn dialog_scroll_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        floating_allocated_width: 7.0,
        floating_width: 5.0,
        foreground_color: true,
        dormant_handle_opacity: 0.58,
        ..egui::style::ScrollStyle::floating()
    }
}

fn rule(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, ui.visuals().window_stroke);
}

pub fn editor_actions(ui: &mut egui::Ui, label: &str, valid: bool, hint: &str) -> Option<bool> {
    use crate::chrome;
    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add_enabled(valid, chrome::primary(label)).clicked() {
            return Some(true);
        }
        if ui.button(tr("Cancel", "Avbryt")).clicked() {
            return Some(false);
        }
        ui.add(
            egui::Label::new(
                RichText::new(hint)
                    .size(12.)
                    .color(crate::secondary_ink(ui)),
            )
            .truncate(),
        )
        .on_hover_text(hint);
        None
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect};

    #[test]
    fn changing_content_does_not_resize_open_dialog() {
        let ctx = egui::Context::default();
        let frame = |width| {
            let mut size = egui::Vec2::ZERO;
            let _ = crate::desktop::test_frame(
                &ctx,
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 780.))),
                    ..Default::default()
                },
                |root| {
                    let ctx = &root.ctx().clone();
                    size = show(
                        ctx,
                        ("stable", "Settings"),
                        [450., 360.],
                        |_| {},
                        (),
                        |ui| {
                            ui.allocate_space(vec2(width, 950.));
                        },
                        |ui, ()| ui.button("Done").clicked(),
                    )
                    .response
                    .rect
                    .size();
                },
            );
            size
        };
        frame(100.);
        let size = frame(100.);
        for width in [1200., 1300., 100., 1350., 100.] {
            assert_eq!(frame(width), size);
        }
    }
    #[test]
    fn dragging_resizes_the_dialog_and_wheel_scrolls_only_the_body() {
        let ctx = egui::Context::default();
        enable_title_drag(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(900.0, 650.0));
        let render = |events| {
            let mut layout = None;
            let _ = crate::desktop::test_frame(
                &ctx,
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |root| {
                    let ctx = &root.ctx().clone();
                    let modal = show(
                        ctx,
                        ("test-dialog", "Test Dialog"),
                        [470.0, 340.0],
                        |_| {},
                        (),
                        |ui| {
                            let first = ui.label("First line").rect;
                            for n in 0..80 {
                                ui.label(format!("Line {n}"));
                            }
                            first
                        },
                        |ui, first| (first, ui.button("Done").rect),
                    );
                    layout = Some((modal.response.rect, modal.inner.0, modal.inner.1));
                },
            );
            layout.unwrap()
        };
        render(vec![]);
        let (original, _, _) = render(vec![]);
        let corner = original.right_bottom() - vec2(6.0, 6.0);
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(vec![Event::PointerMoved(corner)]);
        render(vec![pointer(corner, true)]);
        let target = corner - vec2(100.0, 100.0);
        render(vec![Event::PointerMoved(target)]);
        render(vec![pointer(target, false)]);
        let (smaller, top, footer) = render(vec![]);
        assert!(
            smaller.width() < original.width() - 50.0,
            "{original:?} {smaller:?}"
        );
        assert!(
            smaller.height() < original.height() - 50.0,
            "{original:?} {smaller:?}"
        );
        assert!(smaller.contains_rect(footer));

        render(vec![
            Event::PointerMoved(smaller.center()),
            Event::MouseWheel {
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                unit: MouseWheelUnit::Point,
                delta: vec2(0.0, -190.0),
                modifiers: Modifiers::NONE,
            },
        ]);
        let (_, scrolled, fixed_footer) = render(vec![]);
        assert!(scrolled.top() < top.top(), "{top:?} {scrolled:?}");
        assert_eq!(footer, fixed_footer);

        let title = smaller.min + vec2(44., 18.);
        let drag = |to| {
            render(vec![Event::PointerMoved(title)]);
            render(vec![pointer(title, true)]);
            render(vec![Event::PointerMoved(to)]);
            render(vec![pointer(to, false)]);
            render(vec![]).0
        };
        let moved = drag(title + vec2(-145., 83.));
        assert_eq!(moved.size(), smaller.size());
        assert_eq!(moved.min, smaller.min + vec2(-145., 83.));
        let start = moved.min + vec2(22., 15.);
        render(vec![Event::PointerMoved(start), pointer(start, true)]);
        render(vec![Event::PointerMoved(screen.max)]);
        render(vec![pointer(screen.max, false)]);
        assert!(screen.contains_rect(render(vec![]).0));
    }
}
