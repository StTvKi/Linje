use crate::locale::pick as tr;
use eframe::egui::{self, Align, Color32, Id, Layout, RichText, Sense, Vec2, vec2};

/// Initial outer bounds in logical points. The host window limits the opening
/// size, and the user's resize takes precedence on subsequent frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Large,
}

impl Size {
    pub fn points(self) -> Vec2 {
        match self {
            Self::Small => vec2(760., 560.),
            Self::Large => vec2(1040., 780.),
        }
    }
}

/// Window uses outer bounds including the title and frame, unlike Resize.
pub fn floating<'a>(ctx: &egui::Context, title: &'a str, size: Size) -> egui::Window<'a> {
    let bounds = ctx.content_rect().shrink(14.);
    let max_size = bounds.size().max(Vec2::splat(1.));
    let size = size.points().min(max_size);
    egui::Window::new(title)
        .resizable(true)
        .constrain_to(bounds)
        .default_pos(bounds.center() - size * 0.5)
        .default_size(size)
        .min_size(vec2(400., 260.).min(size))
        .max_size(max_size)
}

/// Floating editors keep the source selection locked until Apply or Cancel.
/// Use the window's own edge handles, drag behavior and remembered geometry.
pub fn editor(ctx: &egui::Context, title: &str, size: Size, content: impl FnOnce(&mut egui::Ui)) {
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
    floating(ctx, title, size)
        .id(id)
        .order(layer.order)
        .frame(frame)
        .title_bar(false)
        .collapsible(false)
        .movable(true)
        .min_size(vec2(560., 316.))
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
pub(crate) fn bounded_content(ui: &mut egui::Ui) -> egui::Ui {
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
    size: Size,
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
    let min_size = vec2(520., 280.).min(max_size);
    let size = (size.points() - frame.total_margin().sum()).clamp(min_size, max_size);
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
        .default_pos(bounds.center() - (size + frame.total_margin().sum()) * 0.5)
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

                    let button_height = action_height(ui);
                    let footer_height = button_height + 2. * f32::from(FOOTER_PADDING);
                    let height = (ui.available_height() - footer_height - 1.0).max(0.0);
                    ui.spacing_mut().scroll = dialog_scroll_style();
                    let body = egui::ScrollArea::both()
                        .scroll_source(egui::scroll_area::ScrollSource {
                            drag: egui::scroll_area::DragScroll::Never,
                            ..Default::default()
                        })
                        .id_salt(body_id)
                        .min_scrolled_height(0.)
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
                            top: FOOTER_PADDING,
                            bottom: FOOTER_PADDING,
                        })
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), button_height),
                                Layout::right_to_left(Align::Center),
                                |ui| footer(ui, body),
                            )
                            .inner
                        })
                        .inner
                })
        })
}

const FOOTER_PADDING: i8 = 12;

fn action_height(ui: &egui::Ui) -> f32 {
    let label = ui.text_style_height(&egui::TextStyle::Button);
    ui.spacing()
        .interact_size
        .y
        .max(label + 2. * ui.spacing().button_padding.y)
        .ceil()
        + 2.
}

/// Reserve the button row before laying out the editor. Keep overflowing
/// previews, fields and scroll areas inside their own clip rectangle.
pub fn editor_body(ui: &mut egui::Ui) -> egui::Ui {
    let mut rect = ui.available_rect_before_wrap();
    let gap = ui.spacing().item_spacing.y.max(8.);
    rect.max.y = (rect.bottom() - action_height(ui) - 2. * gap - 1.).max(rect.top());
    let mut body = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    body.shrink_clip_rect(rect);
    ui.spacing_mut().item_spacing.y = gap;
    ui.advance_cursor_after_rect(rect);
    rule(ui);
    body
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

/// Track edits in one field, not just focus anywhere in the dialog. A Tab
/// between two text edits ends the first edit even when both accept typing.
/// Validation still runs so that Apply can never accept an incomplete draft.
#[derive(Clone, Debug, Default)]
pub struct PendingEdit(Option<Id>);

impl PendingEdit {
    pub fn is_active(&self) -> bool {
        self.0.is_some()
    }

    pub fn active(&mut self, ctx: &egui::Context, changed: bool) -> bool {
        let focus = ctx.memory(|m| m.focused());
        if self.0 != focus {
            self.0 = None;
        }
        if changed {
            self.0 = focus.filter(|&id| egui::text_edit::TextEditState::load(ctx, id).is_some());
        }
        self.0.is_some()
    }
}

// Nested controls such as the MCP sharing switch can be several scroll areas
// away from the footer. Only report errors from this layer and this pass.
pub fn report_error(ui: &egui::Ui, message: &str) {
    let id = ui.layer_id().id.with("dialog-error");
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| {
        let (last, messages) = d.get_temp_mut_or_default::<(u64, String)>(id);
        if *last != pass {
            messages.clear();
            *last = pass;
        }
        if !messages.is_empty() {
            messages.push('\n');
        }
        messages.push_str(message);
    });
}

/// Fill the remaining space after the actions. A long message can be read
/// in full without resizing the body or moving any of the buttons.
pub fn footer_status(ui: &mut egui::Ui, message: &str, error: bool) {
    let id = ui.layer_id().id.with("dialog-error");
    let reported = ui
        .data_mut(|d| d.remove_temp::<(u64, String)>(id))
        .filter(|(pass, _)| *pass == ui.ctx().cumulative_pass_nr());
    let message = match &reported {
        Some((_, nested)) if error && !message.is_empty() && nested != message => {
            format!("{message}\n{nested}")
        }
        Some((_, nested)) => nested.clone(),
        None if message.is_empty() => tr("Ready", "Klar").to_owned(),
        None => message.to_owned(),
    };
    let error = error || reported.is_some();
    let color = if error {
        crate::chrome::ink(ui, "error")
    } else {
        crate::secondary_ink(ui)
    };
    let width = ui.available_width().max(0.);
    let height = action_height(ui);
    ui.allocate_ui_with_layout(
        vec2(width, height),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.shrink_clip_rect(ui.max_rect());
            if error && width > 50. {
                let (area, _) = ui.allocate_exact_size(vec2(14., 14.), Sense::hover());
                let center = area.center();
                let painter = ui.painter();
                painter.circle_stroke(center, 6., egui::Stroke::new(1.3, color));
                painter.line_segment(
                    [center - vec2(0., 3.4), center + vec2(0., 0.8)],
                    egui::Stroke::new(1.5, color),
                );
                painter.circle_filled(center + vec2(0., 3.), 0.9, color);
            }
            let text = RichText::new(message.replace(['\r', '\n'], " "))
                .size(12.5)
                .color(color);
            let response = ui
                .add(
                    egui::Label::new(text)
                        .truncate()
                        .show_tooltip_when_elided(false)
                        .sense(Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            egui::Popup::from_toggle_button_response(&response)
                .align(egui::RectAlign::TOP_START)
                .width((ui.ctx().content_rect().width() - 32.).clamp(1., 408.))
                .show(|ui| {
                    egui::ScrollArea::vertical()
                        .max_height(ui.ctx().content_rect().height() * 0.45)
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(&message).wrap().selectable(true));
                        });
                });
        },
    );
}

pub fn editor_actions(ui: &mut egui::Ui, label: &str, valid: bool, hint: &str) -> Option<bool> {
    editor_actions_with_status(ui, label, valid, hint, !valid && !hint.is_empty())
}

pub fn editor_actions_with_status(
    ui: &mut egui::Ui,
    label: &str,
    valid: bool,
    message: &str,
    error: bool,
) -> Option<bool> {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let apply = ui
            .add_enabled(valid, crate::chrome::primary(label))
            .clicked();
        let cancel = ui.button(tr("Cancel", "Avbryt")).clicked();
        footer_status(ui, message, error);
        if cancel {
            Some(false)
        } else {
            apply.then_some(true)
        }
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect};

    #[test]
    fn preset_bounds_and_actions_fit_at_different_display_scales() {
        for (screen, scale) in [
            (vec2(1710., 1042.), 2.),
            (vec2(1280., 880.), 1.25),
            (vec2(690., 460.), 1.),
        ] {
            for size in [Size::Small, Size::Large] {
                for tool in [true, false] {
                    let ctx = egui::Context::default();
                    crate::chrome::install(&ctx, tool);
                    let screen = Rect::from_min_size(Pos2::ZERO, screen);
                    let mut input = RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    };
                    input
                        .viewports
                        .get_mut(&egui::ViewportId::ROOT)
                        .unwrap()
                        .native_pixels_per_point = Some(scale);
                    let mut button = Rect::NOTHING;
                    let mut clip = Rect::NOTHING;
                    let mut body_bounds = Rect::NOTHING;
                    let id = if tool { "Editor" } else { "Dialog" };
                    for _ in 0..3 {
                        let _ = crate::desktop::test_frame(&ctx, input.clone(), |root| {
                            let ctx = &root.ctx().clone();
                            let mut actions = |ui: &mut egui::Ui| {
                                button = ui.add(crate::chrome::primary("Apply changes")).rect;
                                clip = ui.clip_rect();
                            };
                            let body = |ui: &mut egui::Ui| {
                                body_bounds = ui.clip_rect();
                                ui.allocate_space(vec2(1300., 2000.));
                            };
                            if tool {
                                editor(ctx, id, size, |ui| {
                                    editor_title(ui, id, "");
                                    let mut content = editor_body(ui);
                                    egui::ScrollArea::both().show(&mut content, body);
                                    ui.with_layout(Layout::right_to_left(Align::Center), actions);
                                });
                            } else {
                                show(ctx, (id, id), size, |_| {}, (), body, |ui, ()| actions(ui));
                            }
                        });
                    }
                    let rect = ctx.memory(|m| m.area_rect(Id::unique(id))).unwrap();
                    let expected = size.points().min(screen.shrink(14.).size());
                    assert!(
                        (rect.size() - expected).length() <= 2.,
                        "{id} {rect:?} {expected:?}"
                    );
                    assert!(screen.contains_rect(rect));
                    assert!(clip.contains_rect(button), "{id} {clip:?} {button:?}");
                    assert!(
                        rect.shrink(9.).contains_rect(button),
                        "{id} {rect:?} {button:?}"
                    );
                    assert!(
                        body_bounds.bottom() < button.top(),
                        "{id} {body_bounds:?} {button:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn footer_keeps_controls_fixed_and_reveals_long_nested_messages() {
        let ctx = egui::Context::default();
        crate::chrome::install(&ctx, true);
        let long = "Kontroller den valgte verdien. ".repeat(18);
        let frame = |error: bool, events| {
            crate::desktop::test_frame(
                &ctx,
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(520., 420.))),
                    ..Default::default()
                },
                |root| {
                    show(
                        root.ctx(),
                        ("fixed-footer", "Settings"),
                        Size::Small,
                        |_| {},
                        (),
                        |ui| {
                            ui.label("Field");
                            if error {
                                report_error(ui, &long);
                                report_error(ui, "Second message");
                            }
                        },
                        |ui, ()| {
                            ui.button("Done").clicked();
                            footer_status(ui, "Ready", false);
                        },
                    );
                },
            )
        };
        let find = |out: &egui::FullOutput, text: &str| {
            out.shapes.iter().find_map(|item| match &item.shape {
                egui::Shape::Text(t) if t.galley.text().contains(text) => {
                    Some((t.pos, t.galley.elided))
                }
                _ => None,
            })
        };
        frame(false, vec![]);
        let before = frame(false, vec![]);
        let alert = frame(true, vec![]);
        for label in ["Field", "Done"] {
            assert_eq!(find(&before, label).unwrap(), find(&alert, label).unwrap());
        }
        let (start, truncated) = find(&alert, "Kontroller").unwrap();
        assert!(truncated);
        assert!((start.y - find(&before, "Ready").unwrap().0.y).abs() < 1.);
        let pos = start + vec2(12., 6.);
        for pressed in [true, false] {
            frame(
                true,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        let expanded = frame(true, vec![]);
        assert!(
            expanded
                .shapes
                .iter()
                .any(|item| matches!(&item.shape, egui::Shape::Text(t)
            if t.galley.text().contains("Second message") && !t.galley.elided))
        );
        let clean = frame(false, vec![]);
        assert!(find(&clean, "Kontroller").is_none());
        assert_eq!(find(&clean, "Ready"), find(&before, "Ready"));
    }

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
                        Size::Small,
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
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 880.0));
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
                        Size::Small,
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
