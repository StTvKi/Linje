use super::*;
use eframe::egui::ColorImage;
const RGBA: u32 = 1;

fn page_rect(sheet: Page) -> CGRect {
    CGRect::new(
        &CGPoint::new(0., 0.),
        &CGSize::new(sheet.width, sheet.height),
    )
}
fn quartz_rect(r: Rect, sheet: Page) -> CGRect {
    CGRect::new(
        &CGPoint::new(r.x, sheet.height - r.y - r.h),
        &CGSize::new(r.w, r.h),
    )
}

fn ink(canvas: &CGContext, c: Color) {
    let [r, g, b] = c.map(|v| f64::from(v) / 255.);
    canvas.set_rgb_fill_color(r, g, b, 1.);
}

fn outline(bounds: CGRect, radius: f64) -> core_graphics::path::CGPath {
    use core_graphics::path::CGPath;
    if radius > 0. {
        unsafe { CGPath::from_ptr(CGPathCreateWithRoundedRect(bounds, radius, radius, null())) }
    } else {
        CGPath::from_rect(bounds, None)
    }
}

fn trace(canvas: &CGContext, shape: Shape, bounds: CGRect) {
    canvas.begin_path();
    match shape {
        Shape::Circle | Shape::Ellipse => unsafe {
            CGContextAddEllipseInRect(canvas.as_ptr().cast(), bounds);
        },
        Shape::Triangle | Shape::Diamond | Shape::Arrow | Shape::Star => {
            for (i, &(x, y)) in shape.vertices().iter().enumerate() {
                let x = bounds.origin.x + x * bounds.size.width;
                let y = bounds.origin.y + (1. - y) * bounds.size.height;
                if i == 0 {
                    canvas.move_to_point(x, y);
                } else {
                    canvas.add_line_to_point(x, y);
                }
            }
            canvas.close_path();
        }
        Shape::Rectangle => unreachable!(),
    }
}

// Clip matching fills together. Antialiasing adjacent rectangles separately
// can leave a hairline of white paper between them at fractional scales.
fn paint_rectangles<'a>(canvas: &CGContext, sheet: Page, frames: impl Iterator<Item = &'a Frame>) {
    let fills: Vec<_> = frames
        .filter_map(|f| {
            if f.line_style.is_some() {
                return None;
            }
            if f.shape == Shape::Rectangle && f.rotation == 0. && f.corner_radius() == 0. {
                f.fill.map(|color| (f.rect, color))
            } else {
                f.cell_background
            }
        })
        .collect();
    let mut rects = Vec::new();
    for run in fills.chunk_by(|a, b| a.1 == b.1) {
        rects.clear();
        rects.extend(run.iter().map(|(rect, _)| quartz_rect(*rect, sheet)));
        canvas.save();
        canvas.clip_to_rects(&rects);
        ink(canvas, run[0].1);
        canvas.fill_rect(page_rect(sheet));
        canvas.restore();
    }
}

// Fit complete dashes or dots at both margins. Use the same filled
// geometry on screen and in the PDF, including fractional millimetres.
fn divider(canvas: &CGContext, bounds: CGRect, style: BorderStyle, color: Color) {
    ink(canvas, color);
    let w = bounds.size.width;
    let h = bounds.size.height;
    let segment = match style {
        BorderStyle::Solid => return canvas.fill_rect(bounds),
        BorderStyle::Dashed => (4. * h).min(w),
        BorderStyle::Dotted => h.min(w),
    };
    let pitch = segment + 1.5 * h;
    let gaps = ((w - segment) / pitch).round().min(10000.) as usize;
    let mut mark = bounds;
    // Scale short dashes to leave a gap, or use one full-width dash.
    mark.size.width = if style == BorderStyle::Dashed {
        segment * w / (segment + gaps as f64 * pitch)
    } else {
        segment
    };
    for index in 0..=gaps {
        mark.origin.x = bounds.origin.x
            + (w - mark.size.width)
                * if gaps == 0 {
                    0.5
                } else {
                    index as f64 / gaps as f64
                };
        if style == BorderStyle::Dotted {
            canvas.fill_ellipse_in_rect(mark);
        } else {
            canvas.fill_rect(mark);
        }
    }
}

fn rotate(canvas: &CGContext, bounds: CGRect, degrees: f64) {
    if degrees != 0. {
        let x = bounds.origin.x + bounds.size.width * 0.5;
        let y = bounds.origin.y + bounds.size.height * 0.5;
        canvas.translate(x, y);
        canvas.rotate(-degrees.to_radians());
        canvas.translate(-x, -y);
    }
}

fn background(canvas: &CGContext, frame: &Frame, bounds: CGRect, sheet: Page) {
    let radius = if frame.shape == Shape::Rectangle {
        frame.corner_radius()
    } else {
        0.
    };
    // The caller clips to the frame. Paint through that clip so PDFKit
    // doesn't mistake square backgrounds and outlines for table cells.
    let paint = |color| {
        ink(canvas, color);
        canvas.fill_rect(if frame.rotation == 0. {
            page_rect(sheet)
        } else {
            bounds
        });
    };
    if let Some(fill) = frame.fill {
        if radius > 0. {
            ink(canvas, fill);
            canvas.add_path(&outline(bounds, radius));
            canvas.fill_path();
        } else if frame.shape != Shape::Rectangle || frame.rotation != 0. {
            paint(fill);
        }
    }
    if frame.art.active() {
        use core_graphics::{
            color_space::CGColorSpace,
            gradient::{CGGradient, CGGradientDrawingOptions},
        };
        canvas.save();
        if radius > 0. {
            canvas.add_path(&outline(bounds, radius));
            canvas.clip();
        }
        let r = frame.shape_rect();
        if let Some([a, b]) = frame.art.gradient {
            let [u, v, w] = a.map(|c| c as f64 / 255.);
            let [i, j, k] = b.map(|c| c as f64 / 255.);
            let g = CGGradient::create_with_color_components(
                &CGColorSpace::create_device_rgb(),
                &[u, v, w, 1., i, j, k, 1.],
                &[0., 1.],
                2,
            );
            canvas.draw_linear_gradient(
                &g,
                CGPoint::new(r.x, 0.),
                CGPoint::new(r.x + r.w, 0.),
                CGGradientDrawingOptions::empty(),
            );
        }
        frame.art.draw(r, |c, path| {
            canvas.begin_path();
            let h = sheet.height;
            for seg in path {
                match *seg {
                    Segment::Move(x, y) => canvas.move_to_point(x, h - y),
                    Segment::Line(x, y) => canvas.add_line_to_point(x, h - y),
                    Segment::Curve([a, b, c, d, x, y]) => {
                        canvas.add_curve_to_point(a, h - b, c, h - d, x, h - y)
                    }
                    Segment::Close => canvas.close_path(),
                }
            }
            ink(canvas, c);
            canvas.fill_path();
        });
        canvas.restore();
    }
    let d = frame.decoration;
    if let Some(color) = d.accent {
        let width = d.border_width.unwrap_or_default();
        let inner = bounds.inset(&CGSize::new(width, width));
        let mut stripe = inner;
        let w = d.accent_width.unwrap_or(4. * MM);
        // Quartz measures y from the bottom of the page.
        match d.accent_side {
            Side::Left => stripe.size.width = w,
            Side::Right => {
                stripe.origin.x += inner.size.width - w;
                stripe.size.width = w;
            }
            Side::Top => {
                stripe.origin.y += inner.size.height - w;
                stripe.size.height = w;
            }
            Side::Bottom => stripe.size.height = w,
        }
        canvas.save();
        canvas.add_path(&outline(inner, radius - width));
        canvas.clip();
        canvas.clip_to_rect(stripe);
        paint(color);
        canvas.restore();
    }
    // An unfilled shape still needs a visible outline, without moving its label.
    let fallback = (frame.shape != Shape::Rectangle && frame.fill.is_none())
        .then(|| if frame.dark_background() { WHITE } else { NAVY });
    if let Some(border) = d.border.or(fallback) {
        let width = d.border_width.unwrap_or(0.5 * MM);
        let half = width * 0.5;
        let mid = bounds.inset(&CGSize::new(half, half));
        canvas.save();

        match d.border_style {
            BorderStyle::Solid => {}
            BorderStyle::Dashed => canvas.set_line_dash(0., &[4. * width, 2.5 * width]),
            BorderStyle::Dotted => {
                canvas.set_line_cap(core_graphics::context::CGLineCap::CGLineCapRound);
                canvas.set_line_dash(0., &[0., 2.5 * width]);
            }
        }
        if frame.shape == Shape::Rectangle {
            canvas.set_line_width(width);
            canvas.add_path(&outline(mid, radius - half));
        } else {
            // The outer half of this stroke is clipped by the shape path.
            canvas.set_line_width(width * 2.);
            trace(canvas, frame.shape, bounds);
        }
        if frame.shape == Shape::Rectangle && radius == 0. {
            canvas.replace_path_with_stroked_path();
            canvas.clip();
            paint(border);
        } else {
            let [r, g, b] = border.map(|v| f64::from(v) / 255.);
            canvas.set_rgb_stroke_color(r, g, b, 1.);
            canvas.stroke_path();
        }
        canvas.restore();
    }
}

impl Paper {
    // Zoom the Quartz drawing itself so a small crop retains fine detail.
    pub fn preview_region(&self, page: usize, pixels: usize, area: Rect) -> ColorImage {
        let max = (4096. * area.w / area.h).floor() as usize;
        let w = pixels.min(max.max(1));
        // Subtracting two page coordinates can leave a square crop a
        // fraction of a pixel taller than wide. Ignore floating-point noise.
        let h = (area.h * (w as f64 / area.w) - 1e-9)
            .ceil()
            .clamp(1., 4096.) as usize;
        let mut canvas = self.bitmap(page, area, w, h);
        ColorImage::from_rgba_premultiplied([w, h], canvas.data())
    }

    pub(super) fn raster_page(
        &self,
        page: usize,
        width: u32,
        height: u32,
    ) -> std::io::Result<Vec<u8>> {
        let area = Rect {
            x: 0.,
            y: 0.,
            w: self.sheet.width,
            h: self.sheet.height,
        };
        let mut canvas = self.bitmap(page, area, width as usize, height as usize);
        // The page is painted on opaque paper. Drop the alpha channel for all file encoders.
        Ok(canvas
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect())
    }

    fn bitmap(&self, page: usize, area: Rect, w: usize, h: usize) -> CGContext {
        let space = CGColorSpace::create_device_rgb();
        let canvas = CGContext::create_bitmap_context(None, w, h, 8, w * 4, &space, RGBA);
        canvas.scale(w as f64 / area.w, h as f64 / area.h);
        canvas.translate(-area.x, area.y + area.h - self.sheet.height);
        self.draw(&canvas, page, false, &mut Default::default());
        canvas
    }

    pub(super) fn render_pdf(
        &self,
        title: &str,
    ) -> std::io::Result<(Vec<u8>, ark_desktop::pdf::ReadingOrder)> {
        let mut order = Default::default();
        self.check_export()?;
        // The data consumer appends PDF bytes to this retained mutable CFData buffer.
        unsafe {
            let data_ref = CFDataCreateMutable(null(), 0);
            if data_ref.is_null() {
                return Err(std::io::Error::other(ark_desktop::locale::pick(
                    "Could not create the PDF data.",
                    "Kunne ikke opprette PDF-data.",
                )));
            }
            let data = CFData::wrap_under_create_rule(data_ref.cast());
            let consumer = CGDataConsumerCreateWithCFData(data.as_CFTypeRef());
            if consumer.is_null() {
                return Err(std::io::Error::other(ark_desktop::locale::pick(
                    "Could not create the PDF document.",
                    "Kunne ikke opprette PDF-dokumentet.",
                )));
            }
            let title = CFString::new(title);
            let name = CFString::new("Linje Layout");
            let metadata = CFDictionary::from_CFType_pairs(&[
                (CFString::wrap_under_get_rule(kCGPDFContextTitle), title),
                (CFString::wrap_under_get_rule(kCGPDFContextCreator), name),
            ]);
            let bounds = page_rect(self.sheet);
            let canvas = CGPDFContextCreate(consumer, &bounds, metadata.as_concrete_TypeRef());
            CGDataConsumerRelease(consumer);
            if canvas.is_null() {
                return Err(std::io::Error::other(ark_desktop::locale::pick(
                    "Could not create the PDF pages.",
                    "Kunne ikke opprette PDF-sidene.",
                )));
            }
            let canvas = CGContext::from_ptr(canvas.cast());
            for page in 0..self.pages {
                CGPDFContextBeginPage(canvas.as_ptr().cast(), null());
                self.draw(&canvas, page, true, &mut order);
                CGPDFContextEndPage(canvas.as_ptr().cast());
            }
            ark_desktop::paper::install_bookmarks(&canvas, self.sheet.height, &self.bookmarks());
            CGPDFContextClose(canvas.as_ptr().cast());
            Ok((data.bytes().to_vec(), order))
        }
    }

    fn draw(
        &self,
        canvas: &CGContext,
        page: usize,
        pdf: bool,
        order: &mut ark_desktop::pdf::ReadingOrder,
    ) {
        let mut group = ark_desktop::paper::QuartzTags::new(pdf.then_some(canvas), order);
        group.artifact();
        ink(canvas, WHITE);
        canvas.fill_rect(page_rect(self.sheet));
        let blocks = self.blocks.iter().filter(|b| b.page == page);
        // Only non-overlapping opaque fills may be batched across boxes.
        let individual = |f: &Frame| f.layer.is_some() || f.opacity < 1.;
        paint_rectangles(
            canvas,
            self.sheet,
            blocks.clone().map(|b| &b.frame).filter(|f| !individual(f)),
        );
        for block in blocks {
            let frame = &block.frame;
            // The transparency group is one Form XObject. Tag its invocation
            // on the page, never individual lines inside the form.
            group.close();
            if frame.opacity < 1. {
                if let Some(tag) = block.group_tag() {
                    if let Some(alt) = block.layer_image() {
                        group.layer_image(alt);
                    }
                    group.line(tag, None);
                } else if let Some(alt) = block.layer_image() {
                    group.image(alt);
                } else if block.photo.is_none() {
                    group.artifact();
                }
                // Composite the finished box once, including text, image and trim.
                canvas.save();
                canvas.set_alpha(frame.opacity);
                unsafe { CGContextBeginTransparencyLayer(canvas.as_ptr().cast(), null()) };
            }
            if frame.opacity >= 1. {
                group.artifact();
            }
            if individual(frame) {
                paint_rectangles(canvas, self.sheet, std::iter::once(frame));
            }
            self.draw_block(canvas, block, (frame.opacity >= 1.).then_some(&mut group));
            if frame.opacity < 1. {
                unsafe { CGContextEndTransparencyLayer(canvas.as_ptr().cast()) };
                canvas.restore();
            }
        }
    }

    fn draw_block(
        &self,
        canvas: &CGContext,
        block: &Block,
        mut tags: Option<&mut ark_desktop::paper::QuartzTags<'_>>,
    ) {
        let frame = &block.frame;
        let bounds = quartz_rect(frame.shape_rect(), self.sheet);
        if let Some(style) = frame.line_style {
            if let Some(color) = frame.fill {
                divider(canvas, bounds, style, color);
            }
            return;
        }
        canvas.save();
        rotate(canvas, bounds, frame.rotation);
        if frame.shape == Shape::Rectangle {
            canvas.clip_to_rect(bounds);
        } else {
            trace(canvas, frame.shape, bounds);
            canvas.clip();
        }
        background(canvas, frame, bounds, self.sheet);
        if let Some(photo) = &block.photo {
            if let Some(tags) = &mut tags {
                tags.close();
                if let Some(alt) = &frame.image.alt {
                    tags.image(alt);
                }
            }
            canvas.save();
            if frame.shape == Shape::Rectangle {
                canvas.add_path(&outline(bounds, frame.corner_radius()));
                canvas.clip();
            }
            photo.draw(canvas, frame, self.sheet);
            canvas.restore();
        }
        if frame.text_rotation != 0. {
            let area = frame.rect.inset(&frame.insets());
            rotate(canvas, quartz_rect(area, self.sheet), frame.text_rotation);
        }
        for line in &block.lines {
            if let Some(tags) = &mut tags {
                tags.line(line.tag, None);
            }
            canvas.save();
            ink(canvas, frame.text_color(line.tag.is_heading()));
            canvas.set_text_position(line.x, self.sheet.height - line.y);
            unsafe { CTLineDraw(line.native.0, canvas.as_ptr().cast()) }
            canvas.restore();
        }
        if let Some(tags) = tags {
            tags.close();
        }
        canvas.restore();
    }
}
