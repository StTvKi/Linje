//! Draw the same positioned lines into a PDF page or a cropped preview.
//! Windows.Data.Pdf rasterizes that page at the requested preview resolution.
use super::*;
use ark_desktop::pdf::WindowsTags;
use eframe::egui::ColorImage;
use krilla::{
    color::rgb,
    geom::{Path, PathBuilder, Size, Transform},
    metadata::Metadata,
    num::NormalizedF32,
    page::PageSettings,
    paint::{Fill, FillRule, LineCap, Stroke, StrokeDash},
    surface::Surface,
};
use std::{io, rc::Rc};

// Windows.Data.Pdf can leave translucent pixels at page edges. Composite
// over white paper before either the preview or a file encoder sees them.
fn paper_rgb(image: image::DynamicImage) -> Vec<u8> {
    let rgba = image.into_rgba8();
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    for &image::Rgba([r, g, b, a]) in rgba.pixels() {
        let color = [r, g, b];
        if a == 255 {
            rgb.extend_from_slice(&color);
        } else {
            let alpha = u16::from(a);
            rgb.extend(
                color.map(|c| ((u16::from(c) * alpha + 255 * (255 - alpha) + 127) / 255) as u8),
            );
        }
    }
    rgb
}

#[test]
fn translucent_edges_blend_with_white_paper() {
    let pixels =
        image::RgbaImage::from_raw(3, 1, vec![1, 2, 3, 0, 0, 128, 255, 128, 5, 8, 13, 255])
            .unwrap();
    assert_eq!(
        paper_rgb(pixels.into()),
        [255, 255, 255, 127, 191, 255, 5, 8, 13]
    );
}

#[derive(Default)]
pub(super) struct Typesetter {
    fonts: Vec<String>,
}
impl Typesetter {
    pub(super) fn shape(
        &mut self,
        p: &Paragraph,
        frame: &Frame,
        lines: &mut Vec<Line>,
    ) -> Result<(), String> {
        let (size, leading, gap) = markdown::metrics(frame.sizes, p.heading, p.list);
        if self.fonts.is_empty() {
            self.fonts = ark_desktop::paper::print_fonts();
        }
        let mut runs = vec![];
        for run in &p.runs {
            let (family, bold, italic, em) = run.style.resolve(frame, p.heading, size);
            let face = family.face(bold, italic);
            if !self.fonts.iter().any(|f| f == face) {
                return Err(ark_desktop::tr_format!(
                    "Missing printable font: {face}.",
                    "Mangler skrift for utskrift: {face}."
                ));
            }
            runs.push((run.text.as_str(), face, em));
        }
        let limit = frame.column_width();
        let start = lines.len();
        let mut append = |runs: &[(&str, &str, f64)]| -> Result<(), String> {
            for native in ark_desktop::paper::print_lines(runs, limit) {
                let (width, ascent, descent) = native.metrics();
                if width > limit + 0.01 {
                    return Err(ark_desktop::locale::pick(
                        "Text is too wide. Widen the column or reduce font.",
                        "Teksten er for bred. Gjør spalten bredere eller reduser skriftstørrelsen.",
                    )
                    .into());
                }
                let height =
                    (if frame.vertical { size * 1.12 } else { leading }).max(ascent + descent);
                lines.push(Line {
                    native: Rc::new(native),
                    width,
                    height,
                    baseline: (height + ascent - descent) * 0.5,
                    gap: if lines.len() == start { gap } else { 0. },
                    tag: ark_desktop::pdf::TextTag::new(p.heading, lines.len() > start)
                        .with_list_depth(p.list_depth),
                    bookmark: None,
                    keep_next: p.heading != 0,
                    x: 0.,
                    y: 0.,
                });
            }
            Ok(())
        };
        if frame.vertical {
            // Combining marks can cross Markdown style boundaries.
            let text: String = runs.iter().map(|r| r.0).collect();
            let mut clusters = text.grapheme_indices(true).peekable();
            let mut end = 0;
            for (run, face, em) in runs {
                end += run.len();
                while let Some((_, ch)) = clusters.next_if(|(start, _)| *start < end) {
                    append(&[(ch, face, em)])?;
                }
            }
        } else {
            append(&runs)?;
        }
        let end = lines.len();
        if end >= start + 4 {
            lines[start].keep_next = true;
            lines[end - 2].keep_next = true;
        }
        Ok(())
    }
}

fn outline(r: Rect, shape: Shape, radius: f64) -> Option<Path> {
    let mut path = PathBuilder::new();
    let mut point = |i: usize, x: f64, y: f64| {
        if i == 0 {
            path.move_to(x as f32, y as f32)
        } else {
            path.line_to(x as f32, y as f32)
        }
    };
    match shape {
        Shape::Rectangle if radius <= 0. => {
            point(0, r.x, r.y);
            point(1, r.x + r.w, r.y);
            point(2, r.x + r.w, r.y + r.h);
            point(3, r.x, r.y + r.h);
        }
        Shape::Rectangle | Shape::Circle | Shape::Ellipse => {
            let (rx, ry) = if shape == Shape::Rectangle {
                (radius.min(r.w * 0.5), radius.min(r.h * 0.5))
            } else {
                (r.w * 0.5, r.h * 0.5)
            };
            for (i, (x, y)) in [
                (r.w - rx, ry),
                (r.w - rx, r.h - ry),
                (rx, r.h - ry),
                (rx, ry),
            ]
            .into_iter()
            .enumerate()
            {
                for k in 0..=24 {
                    let angle = (i as f64 - 1. + k as f64 / 24.) * std::f64::consts::FRAC_PI_2;
                    point(
                        i * 25 + k,
                        r.x + x + rx * angle.cos(),
                        r.y + y + ry * angle.sin(),
                    );
                }
            }
        }
        _ => {
            for (i, &(x, y)) in shape.vertices().iter().enumerate() {
                point(i, r.x + x * r.w, r.y + y * r.h);
            }
        }
    }
    path.close();
    path.finish()
}

fn paint(s: &mut Surface, path: &Path, [r, g, b]: Color) {
    s.set_stroke(None);
    s.set_fill(Some(Fill {
        paint: rgb::Color::new(r, g, b).into(),
        ..Default::default()
    }));
    s.draw_path(path);
}
fn rectangle(s: &mut Surface, rect: Rect, color: Color) {
    if let Some(path) = outline(rect, Shape::Rectangle, 0.) {
        paint(s, &path, color)
    }
}
fn rotate(s: &mut Surface, r: Rect, degrees: f64) {
    s.push_transform(&Transform::from_rotate_at(
        degrees as f32,
        (r.x + r.w / 2.) as f32,
        (r.y + r.h / 2.) as f32,
    ));
}
fn stroke(s: &mut Surface, path: &Path, [r, g, b]: Color, width: f64, style: BorderStyle) {
    let w = width as f32;
    let dash = match style {
        BorderStyle::Solid => None,
        BorderStyle::Dashed => Some(StrokeDash {
            array: vec![4. * w, 2.5 * w],
            offset: 0.,
        }),
        BorderStyle::Dotted => Some(StrokeDash {
            array: vec![0., 2.5 * w],
            offset: 0.,
        }),
    };
    s.set_fill(None);
    s.set_stroke(Some(Stroke {
        paint: rgb::Color::new(r, g, b).into(),
        width: w,
        line_cap: if style == BorderStyle::Dotted {
            LineCap::Round
        } else {
            LineCap::Butt
        },
        dash,
        ..Default::default()
    }));
    s.draw_path(path);
}
fn draw(s: &mut Surface, block: &Block, mut tags: Option<&mut WindowsTags>) {
    let f = &block.frame;
    let r = f.shape_rect();
    if r.w <= 0. || r.h <= 0. {
        return;
    }
    if let Some(style) = f.line_style {
        let mut p = PathBuilder::new();
        let y = (r.y + r.h / 2.) as f32;
        p.move_to(r.x as f32, y);
        p.line_to((r.x + r.w) as f32, y);
        if let (Some(path), Some(fill)) = (p.finish(), f.fill) {
            if tags.is_some() {
                WindowsTags::artifact(s);
            }
            stroke(s, &path, fill, r.h, style);
            if tags.is_some() {
                s.end_tagged();
            }
        }
        return;
    }
    let Some(shape) = outline(r, f.shape, f.corner_radius()) else {
        return;
    };
    if tags.is_some() {
        WindowsTags::artifact(s);
    }
    if let Some((rect, color)) = f.cell_background {
        rectangle(s, rect, color)
    }
    rotate(s, r, f.rotation);
    s.push_clip_path(&shape, &FillRule::NonZero);
    if let Some(fill) = f.fill {
        paint(s, &shape, fill)
    }
    if let Some([a, b]) = f.art.gradient {
        use krilla::paint::{LinearGradient, Stop};
        let stop = |offset, [r, g, b]: Color| Stop {
            offset,
            color: rgb::Color::new(r, g, b).into(),
            opacity: NormalizedF32::ONE,
        };
        let g = LinearGradient {
            x1: r.x as f32,
            y1: 0.,
            x2: (r.x + r.w) as f32,
            y2: 0.,
            transform: Transform::default(),
            spread_method: Default::default(),
            stops: vec![stop(NormalizedF32::ZERO, a), stop(NormalizedF32::ONE, b)],
            anti_alias: true,
        };
        s.set_stroke(None);
        s.set_fill(Some(Fill {
            paint: g.into(),
            ..Default::default()
        }));
        s.draw_path(&shape);
    }
    f.art.draw(r, |color, path| {
        let mut p = PathBuilder::new();
        for seg in path {
            match *seg {
                Segment::Move(x, y) => p.move_to(x as f32, y as f32),
                Segment::Line(x, y) => p.line_to(x as f32, y as f32),
                Segment::Curve(v) => {
                    let [a, b, c, d, x, y] = v.map(|v| v as f32);
                    p.cubic_to(a, b, c, d, x, y)
                }
                Segment::Close => p.close(),
            }
        }
        if let Some(path) = p.finish() {
            paint(s, &path, color)
        }
    });
    let d = f.decoration;
    if let Some(accent) = d.accent {
        let inset = d.border_width.unwrap_or_default();
        let r = Rect {
            x: r.x + inset,
            y: r.y + inset,
            w: r.w - 2. * inset,
            h: r.h - 2. * inset,
        };
        let w = d.accent_width.unwrap_or(4. * MM);
        let stripe = match d.accent_side {
            Side::Left => Rect { w, ..r },
            Side::Right => Rect {
                x: r.x + r.w - w,
                w,
                ..r
            },
            Side::Top => Rect { h: w, ..r },
            Side::Bottom => Rect {
                y: r.y + r.h - w,
                h: w,
                ..r
            },
        };
        rectangle(s, stripe, accent);
    }
    let fallback = (f.shape != Shape::Rectangle && f.fill.is_none())
        .then(|| if f.dark_background() { WHITE } else { NAVY });
    if let Some(border) = d.border.or(fallback) {
        stroke(
            s,
            &shape,
            border,
            2. * d.border_width.unwrap_or(0.5 * MM),
            d.border_style,
        );
    }
    if tags.is_some() {
        s.end_tagged();
    }
    if let Some(photo) = &block.photo {
        let edges = f.safe_insets();
        let area = Rect {
            x: f.rect.x + edges.left,
            y: f.rect.y + photo.top + photo.offset,
            w: f.rect.w - edges.left - edges.right,
            h: photo.height,
        };
        let (iw, ih) = photo.image.dimensions();
        let (sx, sy) = (area.w / iw as f64, area.h / ih as f64);
        let scale = if f.image.cover {
            sx.max(sy)
        } else {
            sx.min(sy)
        };
        let (w, h) = (iw as f64 * scale, ih as f64 * scale);
        if let (Some(clip), Some(size)) = (
            outline(area, Shape::Rectangle, 0.),
            Size::from_wh(w as f32, h as f32),
        ) {
            s.push_clip_path(&clip, &FillRule::NonZero);
            s.push_transform(&Transform::from_translate(
                (area.x + (area.w - w) * f.align) as f32,
                (area.y + (area.h - h) * 0.5) as f32,
            ));
            if let (Some(tags), Some(alt)) = (&mut tags, &f.image.alt) {
                tags.image(s, alt);
            }
            s.draw_image(
                krilla::image::Image::from_rgba8(photo.image.as_raw().clone(), iw, ih),
                size,
            );
            if tags.is_some() && f.image.alt.is_some() {
                s.end_tagged();
            }
            s.pop();
            s.pop();
        }
    }
    rotate(s, f.rect.inset(&f.insets()), f.text_rotation);
    for line in &block.lines {
        if let Some(tags) = &mut tags {
            tags.begin(s, line.tag, line.native.logical_text());
        }
        line.native
            .draw(s, line.x, line.y, f.text_color(line.tag.is_heading()));
        if let Some(tags) = &mut tags {
            tags.end(s);
        }
    }
    s.pop();
    s.pop();
    s.pop();
}
impl Paper {
    fn render(
        &self,
        title: &str,
        pages: std::ops::Range<usize>,
        bookmarks: &[ark_desktop::paper::Bookmark],
        area: Rect,
    ) -> io::Result<(Vec<u8>, ark_desktop::pdf::ReadingOrder)> {
        let mut doc = krilla::Document::new();
        doc.set_metadata(
            Metadata::new()
                .title(title.into())
                .creator("Linje Layout".into()),
        );
        ark_desktop::paper::install_bookmarks(&mut doc, bookmarks);
        let mut tree = krilla::tagging::TagTree::new();
        let mut order = Default::default();
        for index in pages {
            let mut tags = WindowsTags::default();
            let mut page = doc.start_page_with(PageSettings::new(area.w as f32, area.h as f32));
            let mut s = page.surface();
            s.push_transform(&Transform::from_translate(-area.x as f32, -area.y as f32));
            for block in self.blocks.iter().filter(|b| b.page == index) {
                let alpha = block.frame.opacity;
                if alpha < 1. {
                    // Opacity moves the drawing to a Form. Tag the page invocation once.
                    let image = block.layer_image();
                    if let Some(role) = block.group_tag() {
                        if let Some(alt) = image {
                            tags.layer_image(alt);
                        }
                        let text = block
                            .lines
                            .iter()
                            .map(|l| l.native.logical_text())
                            .collect::<Vec<_>>()
                            .join("\n");
                        tags.begin(&mut s, role, &text);
                    } else if let Some(alt) = image {
                        tags.image(&mut s, alt);
                    } else if block.photo.is_none() {
                        WindowsTags::artifact(&mut s);
                    }
                    s.push_opacity(NormalizedF32::new(alpha as f32).unwrap());
                    draw(&mut s, block, None);
                    s.pop();
                    if !block.lines.is_empty() {
                        tags.end(&mut s);
                    } else if block.photo.is_none() || image.is_some() {
                        s.end_tagged();
                    }
                } else {
                    draw(&mut s, block, Some(&mut tags));
                }
            }
            s.pop();
            tags.append_to(&mut tree, &mut order);
        }
        if !tree.children.is_empty() {
            doc.set_tag_tree(tree);
        }
        doc.finish()
            .map(|bytes| (bytes, order))
            .map_err(|e| io::Error::other(format!("PDF export failed: {e:?}")))
    }
    pub(super) fn render_pdf(
        &self,
        title: &str,
    ) -> io::Result<(Vec<u8>, ark_desktop::pdf::ReadingOrder)> {
        self.check_export()?;
        self.render(
            title,
            0..self.pages,
            &self.bookmarks(),
            Rect {
                x: 0.,
                y: 0.,
                w: self.sheet.width,
                h: self.sheet.height,
            },
        )
    }
    pub(super) fn raster_page(&self, page: usize, width: u32, height: u32) -> io::Result<Vec<u8>> {
        let area = Rect {
            x: 0.,
            y: 0.,
            w: self.sheet.width,
            h: self.sheet.height,
        };
        let (pdf, _) = self.render("Export", page..page + 1, &[], area)?;
        let image = ark_desktop::pdf_preview::raster(&pdf, (width, height))?;
        if (image.width(), image.height()) != (width, height) {
            return Err(io::Error::other(ark_desktop::locale::pick(
                "Unexpected image size.",
                "Uventet bildestørrelse.",
            )));
        }
        Ok(paper_rgb(image))
    }

    pub fn preview_region(&self, page: usize, pixels: usize, area: Rect) -> ColorImage {
        let w = pixels.min(((4096. * area.w / area.h).floor() as usize).max(1));
        let h = (area.h * (w as f64 / area.w) - 1e-9)
            .ceil()
            .clamp(1., 4096.) as usize;
        match self
            .render("Preview", page..page + 1, &[], area)
            .and_then(|(pdf, _)| ark_desktop::pdf_preview::raster(&pdf, (w as u32, h as u32)))
        {
            Ok(image) => ColorImage::from_rgb(
                [image.width() as usize, image.height() as usize],
                &paper_rgb(image),
            ),
            Err(e) => {
                eprintln!(
                    "{}",
                    ark_desktop::tr_format!(
                        "Cannot render preview: {e}",
                        "Kan ikke vise forhåndsvisning: {e}"
                    )
                );
                ColorImage::filled([w, h], eframe::egui::Color32::LIGHT_RED)
            }
        }
    }
}
