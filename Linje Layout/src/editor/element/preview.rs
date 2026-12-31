//! A measured detail and its position on the page. The guides and empty
//! labels live in the editor overlay and never enter the source or PDF.
use super::*;
use source::{MM, Page, Rect, Shape};

type Focus = (Rect, Page, Shape);

#[derive(Default)]
pub(super) struct Preview {
    pub(super) source: String,
    pub(super) error: Option<String>,
    pub(super) focus: Option<Focus>,
    pub(super) lines: Vec<usize>,
    frames: Vec<Option<Focus>>,
    texture: Option<egui::TextureHandle>,
    detail: Option<(Rect, egui::TextureHandle)>,
    number: usize,
    count: usize,
}

fn details_area(frame: Rect, sheet: Page) -> Rect {
    let margin = (frame.w * 0.035).clamp(3., 15.);
    let x = (frame.x - margin).max(0.);
    let y = (frame.y - margin).max(0.);
    Rect {
        x,
        y,
        w: (frame.x + frame.w + margin).min(sheet.width) - x,
        h: (frame.y + frame.h + margin).min(sheet.height) - y,
    }
}

impl Draft {
    pub(super) fn refresh(&mut self, editor: &Editor, ctx: &Context) {
        self.pending = None;
        self.preview = Some(self.measure(editor, ctx).unwrap_or_else(|error| Preview {
            error: Some(error),
            ..Default::default()
        }));
    }

    fn measure(&self, editor: &Editor, ctx: &Context) -> Result<Preview, String> {
        let (source, lines) =
            model::render_with_lines(&self.seed, &self.base, &self.parts, self.action)?;
        let page = editor.layout(&source);
        let block = page
            .blocks
            .iter()
            .find(|b| b.frame.line == lines[0] || b.group_line == lines[0]);
        let error = page.issues.first().map(ToString::to_string);
        if block.is_none() && self.action != Action::Defaults {
            return Err(error.unwrap_or_else(|| {
                tr(
                    "Add content to preview.",
                    "Legg til innhold for å se forhåndsvisningen.",
                )
                .into()
            }));
        }
        let number = block.map_or(0, |b| b.page);
        let mut frames = vec![None; lines.len()];
        for b in page.blocks.iter().filter(|b| b.page == number) {
            if let Ok(index) = lines.binary_search(&b.frame.line) {
                frames[index] = Some((b.frame.rect, page.sheet, b.frame.shape));
            }
            if self.group() && b.group_line == lines[0] {
                frames[0] = Some((b.group_rect, page.sheet, Shape::Rectangle));
            }
        }
        let focus = frames[self.edit_part];
        let texture = (page.pages > 0).then(|| {
            ctx.load_texture(
                "layout-draft",
                page.preview_page(number, 760),
                Default::default(),
            )
        });
        let detail = frames[0].and_then(|(rect, sheet, _)| {
            let area = details_area(rect, sheet);
            (area.w > 0. && area.h > 0. && (self.group() || rect.h < sheet.height * 0.55)).then(
                || {
                    let image = page.preview_region(number, 1040, area);
                    (
                        area,
                        ctx.load_texture("element-detail", image, Default::default()),
                    )
                },
            )
        });
        Ok(Preview {
            source,
            lines,
            frames,
            texture,
            detail,
            focus,
            number,
            count: page.pages,
            error,
        })
    }
}

fn project(canvas: egui::Rect, area: Rect, r: Rect) -> egui::Rect {
    let scale = canvas.width() / area.w as f32;
    egui::Rect::from_min_size(
        canvas.min + vec2((r.x - area.x) as f32, (r.y - area.y) as f32) * scale,
        vec2(r.w as f32, r.h as f32) * scale,
    )
}

fn picture(
    ui: &mut Ui,
    tex: &egui::TextureHandle,
    height: f32,
    interactive: bool,
) -> egui::Response {
    let size = tex.resolution_vec2();
    let w = ui.available_width().max(1.);
    let size = size * (w / size.x).min(height.max(1.) / size.y);
    let (space, _) = ui.allocate_exact_size(vec2(w, size.y), egui::Sense::hover());
    let canvas = egui::Rect::from_center_size(space.center(), size);
    ui.put(
        canvas,
        egui::Image::new((tex.id(), size)).sense(if interactive {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        }),
    )
}
impl Preview {
    pub(super) fn select(&mut self, index: usize) {
        self.focus = self.frames.get(index).copied().flatten();
    }
    pub(super) fn show(&self, ui: &mut Ui, draft: &Draft, updating: bool) -> Option<usize> {
        let mut selected = None;
        let group = draft.group();
        let Some(texture) = &self.texture else {
            // Keep the preview heading stable. The footer explains any error.
            ui.strong(tr("Preview", "Forhåndsvisning"));
            return None;
        };
        let n = self.number + 1;
        let total = self.count;
        let page_label = tr_format!("Page {n} of {total}", "Side {n} av {total}");
        let h = ui.available_height();
        let compact = h < 300. && self.detail.is_some();
        let interactive = group && !updating;
        let accent = SELECTED_FRAME;
        if let Some((area, texture)) = &self.detail {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr("Preview", "Forhåndsvisning"));
                if interactive && self.frames.len() > 1 {
                    ui.weak(if draft.action == Action::Layers {
                        tr("Click a layer to edit", "Klikk på et lag for å redigere")
                    } else {
                        tr("Click a box to edit", "Klikk på en boks for å redigere")
                    });
                }
            });
            let max_h = if compact {
                (h - 100.).max(34.)
            } else {
                (h * 0.39).min(260.)
            };
            let r = picture(ui, texture, max_h, interactive);
            let painter = ui.painter_at(r.rect);
            let mut hovered = None;
            for (i, frame) in self.frames.iter().enumerate().skip(usize::from(group)) {
                let Some((rect, _, _)) = frame else { continue };
                let bounds = project(r.rect, *area, *rect);
                let blank = draft.parts.get(i).is_some_and(|p| {
                    p.story.trim().is_empty()
                        && p.get("image").is_empty()
                        && p.get("line style").is_empty()
                        && p.get("fill").is_empty()
                        && p.get("shape").is_empty()
                });
                if interactive && r.hover_pos().is_some_and(|p| bounds.contains(p)) {
                    hovered = Some(i);
                }
                if group || blank {
                    painter.rect_stroke(
                        bounds,
                        1,
                        (0.8, Color32::from_black_alpha(65)),
                        StrokeKind::Outside,
                    );
                }
                if blank
                    && draft.action == Action::Layers
                    && draft.parts[0].get("fill").is_empty()
                    && draft.parts[i].style.is_empty()
                    && bounds.width() > 25.
                    && bounds.height() > 13.
                {
                    let label = if bounds.width() > 55. {
                        draft.member_name(i)
                    } else {
                        i.to_string()
                    };
                    painter.text(
                        bounds.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(11.),
                        Color32::from_gray(103),
                    );
                }
            }
            if let Some(i) = hovered {
                if r.clicked() {
                    selected = Some(i);
                }
                r.clone()
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(draft.member_name(i));
            }
            if group
                && let Some(i) = hovered.or((draft.edit_part > 0).then_some(draft.edit_part))
                && let Some(Some((rect, _, _))) = self.frames.get(i)
            {
                let frame = project(r.rect, *area, *rect);
                painter.rect_stroke(frame.expand(2.), 2, (2., accent), StrokeKind::Outside);
            }
            // Give short and empty boxes a larger click target. Show the actual
            // widths after gaps, fixed sizes, percentages and shares.
            if draft.action == Action::Row {
                let (strip, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 20.), egui::Sense::hover());
                for (i, frame) in self.frames.iter().enumerate().skip(1) {
                    let Some((rect, _, _)) = frame else { continue };
                    let projected = project(r.rect, *area, *rect);
                    let slot = egui::Rect::from_center_size(
                        egui::pos2(projected.center().x, strip.center().y),
                        vec2(projected.width(), strip.height()),
                    );
                    let name = draft.member_name(i);
                    let width = format!("{:.1} mm", rect.w / MM);
                    let caption = if slot.width() > 95. {
                        format!("{name}  ·  {width}")
                    } else if slot.width() > 52. {
                        width.clone()
                    } else {
                        i.to_string()
                    };
                    let response = ui.interact(
                        slot,
                        ui.scope_id().with(("width", i)),
                        if interactive {
                            egui::Sense::click()
                        } else {
                            egui::Sense::hover()
                        },
                    );
                    let ink = if response.hovered() {
                        ui.visuals().text_color()
                    } else {
                        chrome::secondary_ink(ui)
                    };
                    ui.painter_at(slot).text(
                        slot.center(),
                        egui::Align2::CENTER_CENTER,
                        caption,
                        FontId::proportional(11.),
                        ink,
                    );
                    response
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    if response.clicked() {
                        selected = Some(i);
                    }
                    if interactive {
                        response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!("{name} · {width}"));
                    }
                }
            }
            ui.add_space(3.);
        }
        if let Some((r, _, _)) = self.focus {
            let decimals = if draft.line_tool() { 2 } else { 1 };
            let numbers = format!(
                "{:.1} × {:.decimals$} mm   ·   X {:.1}   Y {:.1}",
                r.w / MM,
                r.h / MM,
                r.x / MM,
                r.y / MM
            );
            ui.add(egui::Label::new(RichText::new(&numbers).weak().size(12.)).truncate())
                .on_hover_text(numbers);
        }
        if !compact {
            if self.detail.is_some() {
                ui.add_space(5.);
                ui.separator();
            }
            ui.weak(page_label);
            let r = picture(ui, texture, ui.available_height() - 4., interactive);
            if let Some((rect, sheet, _)) = self.focus {
                let area = Rect {
                    x: 0.,
                    y: 0.,
                    w: sheet.width,
                    h: sheet.height,
                };
                let bounds = project(r.rect, area, rect);
                ui.painter()
                    .rect_stroke(bounds.expand(1.), 1, (1.4, accent), StrokeKind::Outside);
                if interactive
                    && let Some(pos) = r.hover_pos()
                    && let Some((i, _)) =
                        self.frames
                            .iter()
                            .enumerate()
                            .skip(1)
                            .rev()
                            .find(|(_, entry)| {
                                entry.is_some_and(|(rect, _, _)| {
                                    project(r.rect, area, rect).contains(pos)
                                })
                            })
                {
                    if r.clicked() {
                        selected = Some(i);
                    }
                    r.on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(draft.member_name(i));
                }
            }
        }
        selected
    }
}
