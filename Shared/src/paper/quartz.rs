use super::*;
use crate::locale::{pick as tr, tr_format};
// Render the actual document graphic in isolation. Keep the backing image
// bounded and let egui fit it to the live viewport without repaginating.
pub fn editor_preview(
    settings: &Settings,
    dark: bool,
    kind: crate::markdown::Element,
    source: &str,
) -> Result<ColorImage, String> {
    use crate::markdown::Element;
    let style = settings.style();
    let palette = Palette::preview(style, dark);
    let mut typesetter = Typesetter {
        style,
        ..Default::default()
    };
    let bitmap = |width: f64, height: f64| {
        let scale = 3.0_f64
            .min(1800. / width.max(1.))
            .min(1400. / height.max(1.));
        let w = (width * scale).ceil() as usize + 24;
        let h = (height * scale).ceil() as usize + 24;
        let space = CGColorSpace::create_device_rgb();
        let canvas = CGContext::create_bitmap_context(None, w, h, 8, w * 4, &space, RGBA);
        palette.set(&canvas, Ink::Paper);
        canvas.fill_rect(CGRect::new(
            &CGPoint::new(0., 0.),
            &CGSize::new(w as f64, h as f64),
        ));
        palette.set(&canvas, Ink::Body);
        canvas.translate(12., 12.);
        canvas.scale(scale, scale);
        (canvas, [w, h])
    };
    let (mut canvas, size) = if kind == Element::Diagram {
        let scene = crate::mermaid::cached(source)
            .map_err(|e| tr_format!("Line {} · {}", "Linje {} · {}", e.line + 1, e.message))?;
        let d = diagram::Diagram::prepare(
            scene,
            &mut typesetter,
            style.secondary.regular(),
            style.graphics.diagram_size,
        );
        let bmp = bitmap(d.width, d.height);
        let mut order = Default::default();
        let mut tags = QuartzTags::new(None, &mut order);
        d.draw(&bmp.0, 0., d.height, 1., palette, &mut tags);
        bmp
    } else {
        let math = crate::math::editor_expression(source).ok_or(tr(
            "Check the brackets, commands and line breaks in this expression.",
            "Sjekk parenteser, kommandoer og linjeskift i uttrykket.",
        ))?;
        let graphic = Rc::new(formula::Graphic::prepare(
            &math,
            style.body.regular(),
            18.,
            &mut typesetter,
            kind == Element::DisplayMath,
        ));
        let bmp = bitmap(graphic.width, graphic.ascent + graphic.descent);
        let baseline = graphic.descent;
        formula::Placement {
            position: 0,
            x: 0.,
            scale: 1.,
            graphic,
        }
        .draw(&bmp.0, 0., baseline);
        bmp
    };
    Ok(ColorImage::from_rgba_premultiplied(size, canvas.data()))
}

impl Paper {
    pub fn preview(&self, page: usize, dark: bool, pixels: usize) -> ColorImage {
        let w = pixels.clamp(64, 1600);
        let scale = w as f64 / self.geometry.width;
        let h = (self.geometry.height * scale).ceil() as usize;
        let space = CGColorSpace::create_device_rgb();
        let mut canvas = CGContext::create_bitmap_context(None, w, h, 8, w * 4, &space, RGBA);
        canvas.scale(
            w as f64 / self.geometry.width,
            h as f64 / self.geometry.height,
        );
        self.draw(
            &canvas,
            page,
            Palette::preview(self.style, dark),
            &mut Default::default(),
        );
        ColorImage::from_rgba_premultiplied([w, h], canvas.data())
    }

    pub(super) fn render_pdf(&self) -> std::io::Result<(Vec<u8>, crate::pdf::ReadingOrder)> {
        let mut order = crate::pdf::ReadingOrder::default();
        #[cfg(feature = "pdf-covers")]
        self.check_cover()?;
        // The data consumer appends PDF bytes to this retained mutable CFData buffer.
        unsafe {
            let data_ref = CFDataCreateMutable(null(), 0);
            if data_ref.is_null() {
                return Err(std::io::Error::other(tr(
                    "Could not create the PDF data.",
                    "Kunne ikke opprette PDF-data.",
                )));
            }
            let data = CFData::wrap_under_create_rule(data_ref.cast());
            let consumer = CGDataConsumerCreateWithCFData(data.as_CFTypeRef());
            if consumer.is_null() {
                return Err(std::io::Error::other(tr(
                    "Could not create the PDF document.",
                    "Kunne ikke opprette PDF-dokumentet.",
                )));
            }
            let title = CFString::new(&self.title);
            let name = CFString::new(self.creator.name());
            let metadata = CFDictionary::from_CFType_pairs(&[
                (CFString::wrap_under_get_rule(kCGPDFContextTitle), title),
                (CFString::wrap_under_get_rule(kCGPDFContextCreator), name),
            ]);
            let bounds = self
                .geometry
                .rect(0.0, 0.0, self.geometry.width, self.geometry.height);
            let canvas = CGPDFContextCreate(consumer, &bounds, metadata.as_concrete_TypeRef());
            CGDataConsumerRelease(consumer);
            if canvas.is_null() {
                return Err(std::io::Error::other(tr(
                    "Could not create the PDF pages.",
                    "Kunne ikke opprette PDF-sidene.",
                )));
            }
            let canvas = CGContext::from_ptr(canvas.cast());
            for page in 0..self.pages.len() {
                CGPDFContextBeginPage(canvas.as_ptr().cast(), null());
                self.draw(
                    &canvas,
                    page,
                    Palette {
                        style: self.style,
                        appearance: Appearance::Print,
                    },
                    &mut order,
                );
                CGPDFContextEndPage(canvas.as_ptr().cast());
            }
            install_bookmarks(&canvas, self.geometry.height, &self.outline);
            CGPDFContextClose(canvas.as_ptr().cast());
            Ok((data.bytes().to_vec(), order))
        }
    }

    fn draw(
        &self,
        canvas: &CGContext,
        index: usize,
        palette: Palette,
        order: &mut crate::pdf::ReadingOrder,
    ) {
        #[cfg(feature = "pdf-covers")]
        if let Some(Ok(cover)) = self.cover_at(index) {
            order.imported_only = cover.source.is_none();
            cover.page.draw(canvas, self.dimensions());
            return;
        }
        let pdf = palette.appearance == Appearance::Print;
        let mut tags = QuartzTags::new(pdf.then_some(canvas), order);
        tags.artifact();
        palette.set(canvas, Ink::Paper);
        canvas.fill_rect(
            self.geometry
                .rect(0.0, 0.0, self.geometry.width, self.geometry.height),
        );
        tags.close();
        #[cfg(feature = "pdf-covers")]
        if let Some((page, x, y, scale)) = self.sheet(index) {
            canvas.save();
            canvas.translate(x, self.geometry.height * (1. - scale) - y);
            canvas.scale(scale, scale);
            page.draw(canvas, self.dimensions());
            canvas.restore();
        }
        let mut references = HashSet::new();
        for mark in &self.pages[index].0 {
            if !matches!(mark, Mark::Text { .. }) {
                tags.close();
            }
            match mark {
                Mark::Text {
                    x,
                    baseline,
                    line,
                    ink,
                } => {
                    let actual = if line.formulas.is_empty() {
                        None
                    } else {
                        line.logical_text.as_deref()
                    };
                    tags.line(line.tag, actual);
                    for decoration in line
                        .decorations
                        .iter()
                        .filter(|decoration| decoration.highlight)
                    {
                        canvas.set_rgb_fill_color(0.80, 0.64, 0.25, 0.26);
                        canvas.fill_rect(self.geometry.rect(
                            x + decoration.left,
                            baseline - line.ascent,
                            decoration.right - decoration.left,
                            line.ascent + line.descent,
                        ));
                    }
                    canvas.save();
                    palette.set(canvas, *ink);
                    canvas.set_text_position(*x, self.geometry.height - baseline);
                    // Core Text can change graphics state while drawing glyphs.
                    let native = if palette.dark() {
                        line.dark_native.as_ref().unwrap_or(&line.native)
                    } else {
                        &line.native
                    };
                    if line.formulas.is_empty() {
                        unsafe { CTLineDraw(native.0, canvas.as_ptr().cast()) };
                    } else {
                        // Draw the visible runs in place of the attachment glyph. This keeps
                        // the real text and avoids an object-replacement character in the PDF.
                        let runs = unsafe {
                            CFArray::<CFType>::wrap_under_get_rule(CTLineGetGlyphRuns(native.0))
                        };
                        for run in runs.iter() {
                            let run = run.as_CFTypeRef();
                            let attributes = unsafe { CTRunGetAttributes(run) };
                            let attachment = unsafe {
                                CFDictionaryContainsKey(
                                    attributes,
                                    formula::kCTRunDelegateAttributeName.cast(),
                                )
                            } != 0;
                            if attachment {
                                let range = unsafe { CTRunGetStringRange(run) };
                                for formula in line.formulas.iter().filter(|formula| {
                                    (range.location..range.location + range.length)
                                        .contains(&formula.position)
                                }) {
                                    palette.set(canvas, *ink);
                                    formula.draw(canvas, *x, self.geometry.height - baseline);
                                }
                            } else {
                                canvas.set_text_position(*x, self.geometry.height - baseline);
                                unsafe {
                                    CTRunDraw(
                                        run,
                                        canvas.as_ptr().cast(),
                                        CFRange {
                                            location: 0,
                                            length: 0,
                                        },
                                    )
                                };
                            }
                        }
                    }
                    if let Some(hyphen) = &line.hyphen {
                        canvas.set_text_position(
                            *x + line.width - hyphen.width,
                            self.geometry.height - baseline,
                        );
                        unsafe { CTLineDraw(hyphen.native.0, canvas.as_ptr().cast()) };
                    }
                    canvas.restore();
                    palette.set(canvas, *ink);
                    for decoration in &line.decorations {
                        let width = decoration.right - decoration.left;
                        if decoration.strike {
                            palette.set(canvas, *ink);
                            let weight = if self.style.legacy {
                                0.6
                            } else {
                                self.style.rule_weight
                            };
                            canvas.fill_rect(self.geometry.rect(
                                x + decoration.left,
                                baseline - line.ascent * 0.34,
                                width,
                                weight,
                            ));
                        }
                        if decoration.underline && !line.formulas.is_empty() {
                            canvas.fill_rect(self.geometry.rect(
                                x + decoration.left,
                                baseline + 1.0,
                                width,
                                self.style.rule_weight,
                            ));
                        }
                        if pdf && let Some(link) = decoration.link.as_deref() {
                            if let Some(key) = decoration.footnote
                                && references.insert(key)
                            {
                                let name = format!("linje-reference-{key}");
                                if self
                                    .destinations
                                    .get(&name)
                                    .is_some_and(|dest| dest.page == index)
                                {
                                    let name = CFString::new(&name);
                                    unsafe {
                                        CGPDFContextAddDestinationAtPoint(
                                            canvas.as_ptr().cast(),
                                            name.as_concrete_TypeRef(),
                                            CGPoint::new(
                                                x + decoration.left,
                                                self.geometry.height - baseline + line.ascent,
                                            ),
                                        );
                                    }
                                }
                            }
                            let bounds = self.geometry.rect(
                                x + decoration.left,
                                baseline - line.ascent,
                                width,
                                line.ascent + line.descent,
                            );
                            if let Some(destination) = self.destination(decoration) {
                                tags.order.link(index, decoration.label(), false);
                                let name = CFString::new(&destination);
                                unsafe {
                                    CGPDFContextSetDestinationForRect(
                                        canvas.as_ptr().cast(),
                                        name.as_concrete_TypeRef(),
                                        bounds,
                                    )
                                };
                            } else if external_link(link) {
                                let string = CFString::new(link);
                                let url_ref = unsafe {
                                    CFURLCreateWithString(
                                        null(),
                                        string.as_concrete_TypeRef(),
                                        null(),
                                    )
                                };
                                if !url_ref.is_null() {
                                    tags.order.link(index, decoration.label(), false);
                                    let url = unsafe { CFURL::wrap_under_create_rule(url_ref) };
                                    unsafe {
                                        CGPDFContextSetURLForRect(
                                            canvas.as_ptr().cast(),
                                            url.as_concrete_TypeRef(),
                                            bounds,
                                        )
                                    }
                                }
                            }
                        }
                    }
                    if actual.is_some() {
                        tags.close();
                    }
                }
                Mark::Rect {
                    x,
                    y,
                    w,
                    h,
                    ink,
                    radii,
                } => {
                    palette.set(canvas, *ink);
                    tags.artifact();
                    if *radii == [0.; 2] {
                        canvas.fill_rect(self.geometry.rect(*x, *y, *w, *h));
                    } else {
                        let points = alert_outline(*x, *y, *w, *h, *radii, *ink);
                        canvas.begin_path();
                        canvas.move_to_point(points[0].0, self.geometry.height - points[0].1);
                        for &(px, py) in &points[1..] {
                            canvas.add_line_to_point(px, self.geometry.height - py);
                        }
                        canvas.close_path();
                        canvas.draw_path(core_graphics::context::CGPathDrawingMode::CGPathFill);
                    }
                }
                Mark::Diagram {
                    x,
                    y,
                    scale,
                    diagram,
                } => diagram.draw(
                    canvas,
                    *x,
                    self.geometry.height - y,
                    *scale,
                    palette,
                    &mut tags,
                ),
                Mark::Image {
                    x,
                    y,
                    w,
                    h,
                    image,
                    alt,
                } => {
                    tags.image(alt);
                    canvas.draw_image(self.geometry.rect(*x, *y, *w, *h), image);
                    tags.close();
                }
                Mark::ChapterDestination { block, y } if pdf => {
                    let name = CFString::new(&format!("chapter-{block}"));
                    unsafe {
                        CGPDFContextAddDestinationAtPoint(
                            canvas.as_ptr().cast(),
                            name.as_concrete_TypeRef(),
                            CGPoint::new(self.geometry.left, self.geometry.height - y),
                        )
                    }
                }
                Mark::Destination { heading, x, y } if pdf => {
                    let name = CFString::new(&format!("heading-{heading}"));
                    unsafe {
                        CGPDFContextAddDestinationAtPoint(
                            canvas.as_ptr().cast(),
                            name.as_concrete_TypeRef(),
                            CGPoint::new(*x, self.geometry.height - y),
                        )
                    }
                }
                Mark::NoteDestination { number, x, y } if pdf => {
                    let name = CFString::new(&format!("linje-footnote-{number}"));
                    unsafe {
                        CGPDFContextAddDestinationAtPoint(
                            canvas.as_ptr().cast(),
                            name.as_concrete_TypeRef(),
                            CGPoint::new(*x, self.geometry.height - y),
                        )
                    }
                }
                Mark::Jump { heading, y, height } if pdf => {
                    tags.order.link(index, &self.outline[*heading].title, true);
                    let name = CFString::new(&format!("heading-{heading}"));
                    unsafe {
                        CGPDFContextSetDestinationForRect(
                            canvas.as_ptr().cast(),
                            name.as_concrete_TypeRef(),
                            self.geometry.rect(
                                self.geometry.left,
                                *y,
                                self.geometry.content(),
                                *height,
                            ),
                        )
                    }
                }
                _ => {}
            }
        }
    }
}

#[derive(PartialEq)]
enum OpenTag {
    Text(crate::pdf::TextRole),
    Figure,
}

/// A single, flat sequence per logical paragraph on a page. Quartz gives
/// nested tags only their child references, dropping the parent's own MCID.
pub struct QuartzTags<'a> {
    canvas: Option<&'a CGContext>,
    open: Option<OpenTag>,
    order: &'a mut crate::pdf::ReadingOrder,
}

impl<'a> QuartzTags<'a> {
    pub fn new(canvas: Option<&'a CGContext>, order: &'a mut crate::pdf::ReadingOrder) -> Self {
        Self {
            canvas,
            open: None,
            order,
        }
    }

    /// Exclude page furniture from the reading order, using the same flat
    /// NonStruct sequence as running margins. The next text tag closes it.
    pub fn artifact(&mut self) {
        self.line(
            crate::pdf::TextTag {
                role: crate::pdf::TextRole::Artifact,
                continued: true,
                ..Default::default()
            },
            None,
        );
    }

    pub fn layer_image(&mut self, alt: &str) {
        if self.canvas.is_some() {
            self.order.layer_image(alt);
        }
    }

    pub fn image(&mut self, alt: &str) {
        if alt.trim().is_empty() {
            self.artifact();
        } else if let Some(canvas) = self.canvas {
            self.close();
            begin_pdf_alt(canvas, 700, alt); // CGPDFTagTypeFigure
            self.open = Some(OpenTag::Figure);
        }
    }

    pub fn line(&mut self, tag: crate::pdf::TextTag, actual: Option<&str>) {
        use crate::pdf::TextRole;
        let Some(canvas) = self.canvas else { return };
        if actual.is_none() && tag.continued && self.open == Some(OpenTag::Text(tag.role)) {
            return;
        }
        self.close();
        let kind = match tag.role {
            TextRole::Heading(level) => 201 + i32::from(level),
            TextRole::Paragraph => 200,
            TextRole::Formula => 701,
            // NonStruct is converted to Artifact in the final PDF. The native
            // Artifact constant is unavailable on older supported macOS versions.
            TextRole::Artifact => 110,
        };
        if let Some(text) = actual {
            begin_pdf_text(canvas, kind, unsafe { kCGPDFTagPropertyActualText }, text);
        } else {
            unsafe { CGPDFContextBeginTag(canvas.as_ptr().cast(), kind, null()) }
        }
        self.order.push(tag);
        self.open = Some(OpenTag::Text(tag.role));
    }

    pub fn close(&mut self) {
        if self.open.take().is_some()
            && let Some(canvas) = self.canvas
        {
            unsafe { CGPDFContextEndTag(canvas.as_ptr().cast()) };
        }
    }
}

impl Drop for QuartzTags<'_> {
    fn drop(&mut self) {
        self.close();
    }
}

pub(super) fn begin_pdf_alt(canvas: &CGContext, tag: i32, text: &str) {
    begin_pdf_text(
        canvas,
        tag,
        unsafe { kCGPDFTagPropertyAlternativeText },
        text,
    );
}

fn begin_pdf_text(canvas: &CGContext, tag: i32, property: CFStringRef, text: &str) {
    let properties = CFDictionary::from_CFType_pairs(&[(
        unsafe { CFString::wrap_under_get_rule(property) },
        CFString::new(text),
    )]);
    unsafe {
        CGPDFContextBeginTag(
            canvas.as_ptr().cast(),
            tag,
            properties.as_concrete_TypeRef(),
        )
    };
}
