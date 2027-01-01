use std::sync::Arc;

#[cfg(target_os = "macos")]
use core_graphics::{
    context::{CGContext, CGPathDrawingMode},
    geometry::{CGPoint, CGRect, CGSize},
};
#[cfg(target_os = "macos")]
use foreign_types::ForeignType;

#[cfg(target_os = "macos")]
use super::{
    CGPDFContextEndTag, CTLineDraw, Face, Ink, Line, Palette, QuartzTags, Typesetter,
    begin_pdf_alt, line_height, plain,
};
#[cfg(windows)]
use super::{Canvas, Face, Ink, Line, Palette, Typesetter, line_height, plain};
use crate::mermaid::{Border, Kind, Label, LineStyle, Scene, Shape};

#[derive(Clone)]
pub(super) struct Diagram {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) kind: Kind,
    scene: Arc<Scene>,
    labels: Vec<Vec<Line>>,
    leading: f64,
}

// Adjacent slices vary in lightness. Numbers also connect slices to the legend in grayscale.
const PIE_COLORS: [[u8; 3]; 6] = [
    [137, 174, 198], // Dusty blue
    [185, 202, 155], // Sage
    [196, 158, 79],  // Ochre
    [224, 177, 157], // Terracotta
    [165, 145, 191], // Violet
    [169, 201, 192], // Blue green
];

const GANTT_COLORS: [[u8; 3]; 5] = [
    [211, 219, 224], // Scheduled
    [147, 179, 203], // Active
    [161, 187, 160], // Done
    [201, 143, 133], // Critical
    [190, 167, 119], // Milestone
];

// Use the same arc samples for Quartz, tiny-skia and PDF. The bounds stay
// fixed so connectors still meet the straight part of each side.
fn box_outline(x: f64, y: f64, w: f64, h: f64, border: Border, radius: f64) -> Vec<(f64, f64)> {
    let right = x + w;
    let bottom = y + h;
    if matches!(border, Border::Diamond) {
        return vec![
            (x, y + h / 2.),
            (x + w / 2., y),
            (right, y + h / 2.),
            (x + w / 2., bottom),
        ];
    }
    if radius == 0. && matches!(border, Border::Square) {
        return vec![(x, y), (right, y), (right, bottom), (x, bottom)];
    }
    // A single chord preserves the bevel used by the original styles.
    let (r, steps) = match (radius, border) {
        (_, Border::Terminal | Border::Circle) => (w.min(h) / 2., 20),
        (0., _) => (3.0_f64.min(w / 4.).min(h / 4.), 1),
        (_, Border::Rounded) => ((radius * 2.).min(w / 4.).min(h / 4.), 8),
        _ => (radius.min(w / 4.).min(h / 4.), 6),
    };

    let mut points = Vec::with_capacity(4 * (steps + 1));
    for (corner, (cx, cy)) in [
        (right - r, bottom - r),
        (x + r, bottom - r),
        (x + r, y + r),
        (right - r, y + r),
    ]
    .into_iter()
    .enumerate()
    {
        for step in 0..=steps {
            let angle = std::f64::consts::FRAC_PI_2 * (corner as f64 + step as f64 / steps as f64);
            points.push((cx + r * angle.cos(), cy + r * angle.sin()));
        }
    }
    points
}

fn box_radius(kind: Kind, palette: Palette) -> f64 {
    match kind {
        Kind::Flow | Kind::Sequence => palette.style.diagram_radius,
        Kind::Gantt => palette.style.diagram_radius.min(2.),
        Kind::Pie | Kind::XY => 0.,
    }
}

fn fill_color(kind: Kind, color: usize, border: Border, palette: Palette) -> [u8; 3] {
    match (kind, color, palette.style.accents) {
        (Kind::XY, 1.., _) => palette.tint(series_color(color - 1, palette), 0.92),
        (Kind::Pie, 1.., _) => PIE_COLORS[color - 1],
        (Kind::Gantt, 1.., _) => GANTT_COLORS[color - 1],
        (Kind::Flow | Kind::Sequence, _, Some(accents)) => match border {
            Border::Diamond => palette.tint(accents.ochre, 0.28),
            Border::Rounded | Border::Terminal | Border::Circle => palette.tint(accents.clay, 0.18),
            Border::Square => palette.tint(accents.sage, 0.18),
        },
        _ => palette.rgb(Ink::Code),
    }
}

fn series_color(index: usize, palette: Palette) -> [u8; 3] {
    palette.style.graphics.chart_colors[index]
}

// The marker is a single closed, filled shape with a paper-coloured edge.
// Choose the shape at paint time so a cached scene follows the document style.
fn marker(x: f64, y: f64, r: f64, series: usize, palette: Palette) -> Vec<(f64, f64)> {
    let square = palette.style.graphics.square_markers;
    match series {
        0 | 1 if (series == 0) == square => {
            let d = r * 0.88;
            vec![
                (x - d, y - d),
                (x + d, y - d),
                (x + d, y + d),
                (x - d, y + d),
            ]
        }
        0 | 1 => (0..32)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / 32.;
                (x + r * a.cos(), y + r * a.sin())
            })
            .collect(),
        2 | 4 => {
            let h = if series == 2 { r } else { -r };
            vec![
                (x, y - h * 1.2),
                (x + r * 1.1, y + h * 0.8),
                (x - r * 1.1, y + h * 0.8),
            ]
        }
        3 => box_outline(
            x - r * 1.15,
            y - r * 1.15,
            r * 2.3,
            r * 2.3,
            Border::Diamond,
            0.,
        ),
        _ => {
            let d = r * 0.46;
            vec![
                (x - d, y - r),
                (x + d, y - r),
                (x + d, y - d),
                (x + r, y - d),
                (x + r, y + d),
                (x + d, y + d),
                (x + d, y + r),
                (x - d, y + r),
                (x - d, y + d),
                (x - r, y + d),
                (x - r, y - d),
                (x - d, y - d),
            ]
        }
    }
}

fn label_offset(layout: Label, space: f64) -> f64 {
    match layout {
        Label::Left => 0.,
        Label::Right => space.max(0.),
        _ => space.max(0.) / 2.,
    }
}

fn stroke(style: LineStyle, palette: Palette) -> [u8; 3] {
    match style {
        LineStyle::Grid => palette.tint(palette.rgb(Ink::Muted), 0.27),
        LineStyle::Series(index) => series_color(index, palette),
        _ => palette.rgb(Ink::Muted),
    }
}

fn rule(style: LineStyle, normal: f64) -> f64 {
    match style {
        LineStyle::Thick => normal * 2.8,
        LineStyle::Grid => 0.45,
        LineStyle::Series(_) => 2.,
        _ => normal,
    }
}

impl Diagram {
    pub(super) fn prepare(
        scene: Arc<Scene>,
        typesetter: &mut Typesetter,
        face: Face,
        size: f64,
    ) -> Self {
        let leading = size + 1.5;
        let labels = scene
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text {
                    width,
                    height,
                    label,
                    layout,
                    ..
                } => {
                    let (face, size) = if *layout == Label::Title {
                        (face.with_emphasis(true, false), size * 1.2)
                    } else {
                        (face, size)
                    };
                    let mut lines = typesetter.lines(&[plain(label)], face, size, *width);
                    if lines
                        .iter()
                        .map(|line| line_height(leading, line))
                        .sum::<f64>()
                        > *height
                    {
                        lines = typesetter.lines(&[plain(label)], face, size - 1.5, *width);
                    }
                    Some(lines)
                }
                _ => None,
            })
            .collect();
        Self {
            width: scene.width,
            height: scene.height,
            kind: scene.kind,
            scene,
            labels,
            leading,
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn draw(
        &self,
        canvas: &CGContext,
        x: f64,
        top: f64,
        scale: f64,
        palette: Palette,
        tags: &mut QuartzTags<'_>,
    ) {
        let y = |top: f64| self.height - top;
        canvas.save();
        canvas.translate(x, top - self.height * scale);
        canvas.scale(scale, scale);
        canvas.set_line_width(palette.style.graphics.diagram_rule);
        let fill = |color, border| {
            let [r, g, b] =
                fill_color(self.kind, color, border, palette).map(|v| f64::from(v) / 255.);
            canvas.set_rgb_fill_color(r, g, b, 1.0);
        };
        let [r, g, b] = palette.rgb(Ink::Muted).map(|v| f64::from(v) / 255.0);
        canvas.set_rgb_stroke_color(r, g, b, 1.0);
        let mut labels = self.labels.iter();
        for shape in &self.scene.shapes {
            if matches!(shape, Shape::Text { .. }) {
                tags.close();
            } else {
                tags.artifact();
            }
            match shape {
                Shape::Box {
                    x,
                    y: top,
                    w,
                    h,
                    border,
                    color,
                } => {
                    fill(*color, *border);
                    let radius = box_radius(self.kind, palette);
                    if radius == 0. && matches!(border, Border::Square) {
                        let rect = CGRect::new(&CGPoint::new(*x, y(top + h)), &CGSize::new(*w, *h));
                        canvas.fill_rect(rect);
                        if self.kind != Kind::XY {
                            canvas.stroke_rect(rect);
                        }
                    } else {
                        let mut points = box_outline(*x, *top, *w, *h, *border, radius);
                        for point in &mut points {
                            point.1 = y(point.1);
                        }
                        path(canvas, &points);
                        canvas.close_path();
                        canvas.draw_path(CGPathDrawingMode::CGPathFillStroke);
                    }
                }
                Shape::Text {
                    x,
                    y: top,
                    width,
                    height: max_height,
                    layout,
                    on_fill,
                    label,
                } => {
                    let Some(lines) = labels.next() else { continue };
                    let gap = self.leading;
                    let height = lines.iter().map(|line| line_height(gap, line)).sum::<f64>();
                    let shrink = if height > *max_height {
                        max_height / height
                    } else {
                        1.0
                    };
                    let tagged = tags.is_pdf() && !lines.is_empty();
                    if tagged {
                        // Keep a wrapped label together for speech. Core Text can
                        // already emit ActualText for individual digits or ligatures.
                        // A second replacement on the Span duplicates text in MuPDF.
                        begin_pdf_alt(canvas, 500, label);
                    }
                    canvas.save();
                    canvas.translate(*x, y(*top));
                    if *layout == Label::Vertical {
                        canvas.rotate(std::f64::consts::FRAC_PI_2);
                        canvas.translate(-width / 2., 0.);
                    }
                    canvas.translate(0., height * shrink / 2.);
                    canvas.scale(shrink, shrink);
                    if *on_fill {
                        // This text sits directly on the colored sector.
                        canvas.set_rgb_fill_color(0.10, 0.11, 0.12, 1.0);
                    } else {
                        palette.set(canvas, Ink::Body);
                    }
                    let mut offset = 0.0;
                    for line in lines {
                        let height = line_height(gap, line);
                        let baseline = offset + (height + line.ascent - line.descent) / 2.0;
                        canvas.set_text_position(
                            label_offset(*layout, width / shrink - line.width),
                            -baseline,
                        );
                        unsafe { CTLineDraw(line.native.0, canvas.as_ptr().cast()) }
                        offset += height;
                    }
                    canvas.restore();
                    if tagged {
                        unsafe { CGPDFContextEndTag(canvas.as_ptr().cast()) };
                    }
                }
                Shape::Path {
                    points,
                    arrow,
                    style,
                } => {
                    let points: Vec<_> = points.iter().map(|&(x, top)| (x, y(top))).collect();
                    canvas.save();
                    if matches!(style, LineStyle::Series(_)) {
                        canvas.set_line_join(core_graphics::context::CGLineJoin::CGLineJoinRound);
                        canvas.set_rgb_stroke_color(1., 1., 1., 1.);
                        canvas.set_line_width(3.6);
                        path(canvas, &points);
                        canvas.stroke_path();
                    }
                    let [r, g, b] = stroke(*style, palette).map(|v| f64::from(v) / 255.);
                    canvas.set_rgb_stroke_color(r, g, b, 1.);
                    canvas.set_line_width(rule(*style, palette.style.graphics.diagram_rule));
                    if *style == LineStyle::Dashed {
                        canvas.set_line_dash(0.0, &[3.0, 3.0]);
                    }
                    path(canvas, &points);
                    canvas.stroke_path();
                    if *style == LineStyle::Dashed {
                        canvas.set_line_dash(0.0, &[]);
                    }
                    if *arrow && let [.., (x, y), (tip_x, tip_y)] = points.as_slice() {
                        let (dx, dy) = (tip_x - x, tip_y - y);
                        let length = dx.hypot(dy).max(1.0);
                        let (ux, uy) = (dx / length, dy / length);
                        let (base_x, base_y) = (tip_x - ux * 5.4, tip_y - uy * 5.4);
                        path(
                            canvas,
                            &[
                                (base_x - uy * 2.9, base_y + ux * 2.9),
                                (*tip_x, *tip_y),
                                (base_x + uy * 2.9, base_y - ux * 2.9),
                            ],
                        );
                        canvas.stroke_path();
                    }
                    canvas.restore();
                }
                Shape::Marker {
                    x,
                    y: top,
                    radius,
                    series,
                } => {
                    canvas.save();
                    let [r, g, b] = series_color(*series, palette).map(|v| f64::from(v) / 255.);
                    canvas.set_rgb_fill_color(r, g, b, 1.);
                    canvas.set_rgb_stroke_color(1., 1., 1., 1.);
                    canvas.set_line_width(radius * 0.3);
                    let points = marker(*x, *top, *radius, *series, palette);
                    let points: Vec<_> = points.iter().map(|&(x, top)| (x, y(top))).collect();
                    path(canvas, &points);
                    canvas.close_path();
                    canvas.draw_path(CGPathDrawingMode::CGPathFillStroke);
                    canvas.restore();
                }
                Shape::Wedge {
                    x,
                    y: top,
                    radius,
                    start,
                    end,
                    color,
                } => {
                    fill(*color, Border::Square);
                    canvas.begin_path();
                    canvas.move_to_point(*x, y(*top));
                    let steps = ((start - end).abs() * 17.0).ceil().max(2.0) as usize;
                    for part in 0..=steps {
                        let angle = start + (end - start) * part as f64 / steps as f64;
                        canvas.add_line_to_point(
                            x + radius * angle.cos(),
                            y(*top) + radius * angle.sin(),
                        );
                    }
                    canvas.close_path();
                    canvas.draw_path(CGPathDrawingMode::CGPathFillStroke);
                }
            }
        }
        tags.close();
        canvas.restore();
    }
    #[cfg(windows)]
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas,
        origin: f64,
        top: f64,
        scale: f64,
        palette: Palette,
    ) {
        let point = |x: f64, y: f64| (origin + x * scale, top + y * scale);
        let path = |canvas: &mut Canvas, points: &[(f64, f64)], closed: bool, style: LineStyle| {
            let points: Vec<_> = points.iter().map(|&(x, y)| point(x, y)).collect();
            canvas.artifact(|c| {
                if matches!(style, LineStyle::Series(_)) {
                    c.path(
                        &points,
                        false,
                        Some((palette.rgb(Ink::Paper), 3.6 * scale, false)),
                    );
                }
                c.path(
                    &points,
                    closed,
                    (!(closed && self.kind == Kind::XY)).then_some((
                        stroke(style, palette),
                        rule(style, palette.style.graphics.diagram_rule) * scale,
                        style == LineStyle::Dashed,
                    )),
                )
            });
        };
        let mut labels = self.labels.iter();
        for shape in &self.scene.shapes {
            match shape {
                Shape::Box {
                    x,
                    y: top,
                    w,
                    h,
                    border,
                    color,
                } => {
                    canvas.fill = fill_color(self.kind, *color, *border, palette);
                    let points =
                        box_outline(*x, *top, *w, *h, *border, box_radius(self.kind, palette));
                    path(canvas, &points, true, LineStyle::Solid);
                }
                Shape::Text {
                    x,
                    y: top,
                    width,
                    height: max_height,
                    layout,
                    on_fill,
                    label,
                } => {
                    let Some(lines) = labels.next() else { continue };
                    let gap = self.leading;
                    let height = lines.iter().map(|line| line_height(gap, line)).sum::<f64>();
                    let shrink = if height > *max_height {
                        max_height / height
                    } else {
                        1.0
                    };

                    canvas.begin_text(Default::default(), label);
                    canvas.fill = if *on_fill {
                        [26, 28, 31]
                    } else {
                        palette.rgb(Ink::Body)
                    };
                    let height_sum = height;
                    let mut offset = 0.0;
                    for line in lines {
                        let height = line_height(gap, line);
                        let baseline = offset + (height + line.ascent - line.descent) / 2.0;

                        let left = label_offset(*layout, width - line.width * shrink);
                        let down = shrink * (baseline - height_sum / 2.);
                        if *layout == Label::Vertical {
                            let (a, b) = point(x + down, top + width / 2. - left);
                            canvas.vertical_text(line, a, b, scale * shrink);
                        } else {
                            let (a, b) = point(x + left, top + down);
                            canvas.text(line, a, b, scale * shrink);
                        }
                        offset += height;
                    }
                    canvas.end_text();
                }
                Shape::Path {
                    points,
                    arrow,
                    style,
                } => {
                    path(canvas, points, false, *style);
                    if *arrow && let [.., (x, y), (tip_x, tip_y)] = points.as_slice() {
                        let (dx, dy) = (tip_x - x, tip_y - y);
                        let length = dx.hypot(dy).max(1.0);
                        let (ux, uy) = (dx / length, dy / length);
                        let (base_x, base_y) = (tip_x - ux * 5.4, tip_y - uy * 5.4);
                        path(
                            canvas,
                            &[
                                (base_x - uy * 2.9, base_y + ux * 2.9),
                                (*tip_x, *tip_y),
                                (base_x + uy * 2.9, base_y - ux * 2.9),
                            ],
                            false,
                            if *style == LineStyle::Dashed {
                                LineStyle::Solid
                            } else {
                                *style
                            },
                        );
                    }
                }
                Shape::Marker {
                    x,
                    y,
                    radius,
                    series,
                } => {
                    let points: Vec<_> = marker(*x, *y, *radius, *series, palette)
                        .into_iter()
                        .map(|(x, y)| point(x, y))
                        .collect();
                    canvas.fill = series_color(*series, palette);
                    canvas.artifact(|c| {
                        c.path(
                            &points,
                            true,
                            Some((palette.rgb(Ink::Paper), radius * 0.3 * scale, false)),
                        )
                    });
                }
                Shape::Wedge {
                    x,
                    y: top,
                    radius,
                    start,
                    end,
                    color,
                } => {
                    canvas.fill = fill_color(self.kind, *color, Border::Square, palette);
                    let mut points = vec![(*x, *top)];
                    let steps = ((start - end).abs() * 17.0).ceil().max(2.0) as usize;
                    for part in 0..=steps {
                        let angle = start + (end - start) * part as f64 / steps as f64;
                        points.push((x + radius * angle.cos(), top - radius * angle.sin()));
                    }
                    path(canvas, &points, true, LineStyle::Solid);
                }
            }
        }
    }
}
#[cfg(target_os = "macos")]
fn path(canvas: &CGContext, points: &[(f64, f64)]) {
    canvas.begin_path();
    if let Some((&(x, y), tail)) = points.split_first() {
        canvas.move_to_point(x, y);
        for &(x, y) in tail {
            canvas.add_line_to_point(x, y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{DocumentStyle, Settings};

    #[test]
    fn chart_points_and_print_colours_follow_the_style_on_a_cached_scene() {
        let source = "xychart\ntitle \"Library visits\"\nx-axis Month [Jan, Feb, Mar, Apr]\ny-axis Visitors\nline Visits [25,39,32,52]\nbar Loans [12,13,35,15]";
        let mut document =
            crate::document::Document::from_markdown(&format!("```mermaid\n{source}\n```"));
        let blocks = crate::markdown::parse(&document.text, None);
        let mut primary = std::collections::HashSet::new();
        let mut shapes = std::collections::HashSet::new();
        for style in DocumentStyle::ALL {
            document.settings.document_style = Some(style);
            let palette = Palette {
                style: document.settings.style(),
            };
            assert!(primary.insert(series_color(0, palette)), "{style:?}");
            shapes.insert(marker(0., 0., 3.9, 0, palette).len());
            let preview = crate::paper::editor_preview(
                &document.settings,
                crate::markdown::Element::Diagram,
                source,
            )
            .unwrap();
            let page = crate::paper::Paper::compose(&document, &blocks, "", None, Some("en"));
            let image = page.preview(0, 1200);
            let pdf = page.pdf().unwrap();
            if let Some(dir) = std::env::var_os("ARK_XY_SAMPLES") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join(format!("{style:?}.pdf")), &pdf).unwrap();
                image::save_buffer(
                    dir.join(format!("{style:?}.png")),
                    preview.as_raw(),
                    preview.width() as u32,
                    preview.height() as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
            for rgb in [
                series_color(0, palette),
                fill_color(Kind::XY, 2, Border::Square, palette),
            ] {
                for rendered in [&preview, &image] {
                    assert!(
                        rendered.pixels().iter().any(|c| c.to_array()[..3] == rgb),
                        "{style:?} {rgb:?}"
                    );
                }
            }
            let text = crate::native::pdf_page_text(&pdf, 0);
            for name in ["Library visits", "Visitors", "Month", "Loans"] {
                assert_eq!(text.matches(name).count(), 1, "{style:?} · {text}");
            }
        }
        assert_eq!(shapes.len(), 2);
    }

    #[test]
    fn contemporary_boxes_keep_their_bounds_and_distinguish_decisions() {
        let palette = Palette {
            style: Settings::default().style(),
        };
        let radius = box_radius(Kind::Flow, palette);
        assert_eq!(radius, 4.);
        assert_eq!(box_radius(Kind::Sequence, palette), radius);
        assert_eq!(box_radius(Kind::Pie, palette), 0.);
        let color = |border| fill_color(Kind::Flow, 0, border, palette);
        let [red, green, blue] = color(Border::Square);
        assert!(green > red && green > blue);
        let [red, green, blue] = color(Border::Diamond);
        assert!(red > green && green > blue);
        assert_ne!(color(Border::Rounded), color(Border::Diamond));
        let previous = Settings {
            document_style: Some(DocumentStyle::Signature),
            ..Default::default()
        };
        let previous = Palette {
            style: previous.style(),
        };
        assert_eq!(box_radius(Kind::Flow, previous), 0.);
        assert_eq!(
            fill_color(Kind::Flow, 0, Border::Square, previous),
            previous.rgb(Ink::Code)
        );
        for (w, h) in [(90., 28.), (1., 12.)] {
            for border in [Border::Square, Border::Rounded] {
                let points = box_outline(0., 0., w, h, border, 4.);
                assert!(points.len() > 8);
                assert!(
                    points
                        .iter()
                        .all(|&(x, y)| (0.0..=w).contains(&x) && (0.0..=h).contains(&y))
                );
                assert!(!points.contains(&(0., 0.)));
                for edge in [0., w] {
                    assert_eq!(points.iter().filter(|(x, _)| *x == edge).count(), 2);
                }
            }
            assert_eq!(
                box_outline(0., 0., w, h, Border::Diamond, 4.),
                [(0., h / 2.), (w / 2., 0.), (w, h / 2.), (w / 2., h)]
            );
        }
    }
}
