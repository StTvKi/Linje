use super::*;
use crate::assets::Bitmap;
use crate::locale::{pick as tr, tr_format};
use krilla::{
    action::LinkAction,
    annotation::{Annotation, LinkAnnotation, Target},
    color::rgb,
    destination::{Destination, XyzDestination},
    geom::{self, Point},
    metadata::Metadata,
    page::PageSettings,
    paint::{Fill, Stroke, StrokeDash},
    surface::Surface,
    tagging::TagTree,
    text::{GlyphId, KrillaGlyph},
};
use skrifa::{
    MetadataProvider,
    instance::{LocationRef, Size},
    outline::DrawSettings,
};
use tiny_skia as sk;

enum Output<'a, 'b> {
    Raster(&'a mut sk::Pixmap, f32),
    Pdf(&'a mut Surface<'b>),
}
pub(super) struct Canvas<'a, 'b> {
    output: Output<'a, 'b>,
    palette: Palette,
    pub fill: [u8; 3],
    links: Vec<Annotation>,
    tags: crate::pdf::WindowsTags,
}
type Pen = ([u8; 3], f64, bool);
fn pdf_color([r, g, b]: [u8; 3]) -> krilla::paint::Paint {
    rgb::Color::new(r, g, b).into()
}
fn paint([r, g, b]: [u8; 3]) -> sk::Paint<'static> {
    let mut paint = sk::Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    paint
}

struct Outline(sk::PathBuilder);
impl skrifa::outline::OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, b, x, y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

impl Canvas<'_, '_> {
    // Formula rules are part of the surrounding text sequence. Only wrap
    // standalone paths, never nest an artifact inside another marked run.
    pub(super) fn artifact(&mut self, draw: impl FnOnce(&mut Self)) {
        if let Output::Pdf(s) = &mut self.output {
            crate::pdf::WindowsTags::artifact(s);
        }
        draw(self);
        if let Output::Pdf(s) = &mut self.output {
            s.end_tagged();
        }
    }
    pub(super) fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        if w > 0. && h > 0. {
            self.path(
                &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
                true,
                None,
            );
        }
    }
    pub(super) fn path(&mut self, points: &[(f64, f64)], closed: bool, pen: Option<Pen>) {
        let Some((&(x, y), tail)) = points.split_first() else {
            return;
        };
        match &mut self.output {
            Output::Raster(pixmap, k) => {
                let mut path = sk::PathBuilder::new();
                path.move_to(x as f32, y as f32);
                for &(a, b) in tail {
                    path.line_to(a as f32, b as f32);
                }
                if closed {
                    path.close();
                }
                let Some(path) = path.finish() else {
                    return;
                };
                let transform = sk::Transform::from_scale(*k, *k);
                if closed {
                    pixmap.fill_path(
                        &path,
                        &paint(self.fill),
                        sk::FillRule::Winding,
                        transform,
                        None,
                    );
                }
                if let Some((color, w, dash)) = pen {
                    let stroke = sk::Stroke {
                        width: w as f32,
                        dash: if dash {
                            sk::StrokeDash::new(vec![3., 3.], 0.)
                        } else {
                            None
                        },
                        ..Default::default()
                    };
                    pixmap.stroke_path(&path, &paint(color), &stroke, transform, None);
                }
            }
            Output::Pdf(surface) => {
                let mut path = geom::PathBuilder::new();
                path.move_to(x as f32, y as f32);
                for &(a, b) in tail {
                    path.line_to(a as f32, b as f32);
                }
                if closed {
                    path.close();
                }
                let Some(path) = path.finish() else {
                    return;
                };
                surface.set_fill(closed.then(|| Fill {
                    paint: pdf_color(self.fill),
                    ..Default::default()
                }));
                surface.set_stroke(pen.map(|(color, w, dash)| Stroke {
                    paint: pdf_color(color),
                    width: w as f32,
                    dash: dash.then(|| StrokeDash {
                        array: vec![3., 3.],
                        offset: 0.,
                    }),
                    ..Default::default()
                }));
                surface.draw_path(&path);
            }
        }
    }
    pub(super) fn begin_text(&mut self, tag: crate::pdf::TextTag, text: &str) {
        if let Output::Pdf(s) = &mut self.output {
            self.tags.begin(s, tag, text);
        }
    }
    pub(super) fn end_text(&mut self) {
        if let Output::Pdf(s) = &mut self.output {
            self.tags.end(s);
        }
    }
    pub(super) fn text(&mut self, line: &Line, x: f64, baseline: f64, scale: f64) {
        for run in &line.runs {
            let color = run
                .token
                .and_then(|token| {
                    self.palette
                        .style
                        .code
                        .token_color(token, self.palette.dark())
                })
                .unwrap_or(self.fill);
            let mut left = x + run.x * scale;
            let y = baseline - run.shift * scale;
            match &mut self.output {
                Output::Raster(pixmap, k) => {
                    let outlines = run.font.face.outline_glyphs();
                    let size = (*k as f64 * run.size * scale
                        / f64::from(run.font.font.units_per_em()))
                        as f32;
                    for g in &run.glyphs {
                        let mut path = Outline(sk::PathBuilder::new());
                        if let Some(outline) = outlines.get(skrifa::GlyphId::new(g.id))
                            && outline
                                .draw(
                                    DrawSettings::unhinted(
                                        Size::unscaled(),
                                        LocationRef::default(),
                                    ),
                                    &mut path,
                                )
                                .is_ok()
                            && let Some(path) = path.0.finish()
                        {
                            let transform = sk::Transform::from_row(
                                size,
                                0.,
                                0.,
                                -size,
                                (left + g.dx * scale) as f32 * *k,
                                (y - g.dy * scale) as f32 * *k,
                            );
                            pixmap.fill_path(
                                &path,
                                &paint(color),
                                sk::FillRule::Winding,
                                transform,
                                None,
                            );
                        }
                        left += g.advance * scale;
                    }
                }
                Output::Pdf(surface) => {
                    pdf_run(surface, run, left, y, scale, color);
                }
            }
        }
    }
    fn image(&mut self, image: &Bitmap, x: f64, y: f64, w: f64, h: f64, alt: &str) {
        let (iw, ih) = image.dimensions();
        match &mut self.output {
            Output::Raster(pixmap, k) => {
                let mut rgba = image.as_raw().clone();
                for p in rgba.as_chunks_mut::<4>().0 {
                    let alpha = p[3] as u16;
                    for c in &mut p[..3] {
                        *c = ((*c as u16 * alpha + 127) / 255) as u8;
                    }
                }
                if let Some(size) = sk::IntSize::from_wh(iw, ih)
                    && let Some(bitmap) = sk::Pixmap::from_vec(rgba, size)
                {
                    let transform = sk::Transform::from_row(
                        w as f32 * *k / iw as f32,
                        0.,
                        0.,
                        h as f32 * *k / ih as f32,
                        x as f32 * *k,
                        y as f32 * *k,
                    );
                    let p = sk::PixmapPaint {
                        quality: sk::FilterQuality::Bilinear,
                        ..Default::default()
                    };
                    pixmap.draw_pixmap(0, 0, bitmap.as_ref(), &p, transform, None);
                }
            }
            Output::Pdf(surface) => {
                if let Some(size) = geom::Size::from_wh(w as f32, h as f32) {
                    let image = krilla::image::Image::from_rgba8(image.as_raw().clone(), iw, ih);
                    self.tags.image(surface, alt);
                    surface.push_transform(&geom::Transform::from_translate(x as f32, y as f32));
                    surface.draw_image(image, size);
                    surface.pop();
                    surface.end_tagged();
                }
            }
        }
    }
}

impl Paper {
    fn raster(&self, page: usize, palette: Palette, width: usize) -> sk::Pixmap {
        let scale = width as f64 / self.geometry.width;
        let mut pixmap =
            sk::Pixmap::new(width as u32, (self.geometry.height * scale).ceil() as u32).unwrap();
        pixmap.fill(sk::Color::WHITE);
        let mut canvas = Canvas {
            output: Output::Raster(&mut pixmap, scale as f32),
            palette,
            fill: [255; 3],
            links: vec![],
            tags: Default::default(),
        };
        self.draw(&mut canvas, page);
        pixmap
    }
    pub fn preview(&self, page: usize, dark: bool, pixels: usize) -> ColorImage {
        let p = self.raster(
            page,
            Palette::preview(self.style, dark),
            pixels.clamp(64, 1600),
        );
        ColorImage::from_rgba_premultiplied([p.width() as usize, p.height() as usize], p.data())
    }
    #[cfg(windows)]
    pub fn print_bitmap(&self, page: usize) -> sk::Pixmap {
        self.raster(
            page,
            Palette {
                style: self.style,
                appearance: Appearance::Print,
            },
            (self.geometry.width * 300. / 72.).round() as usize,
        )
    }
    pub(super) fn render_pdf(&self) -> std::io::Result<(Vec<u8>, crate::pdf::ReadingOrder)> {
        let mut order = crate::pdf::ReadingOrder::default();
        #[cfg(feature = "pdf-covers")]
        self.check_cover()?;
        let mut doc = krilla::Document::new();
        doc.set_metadata(
            Metadata::new()
                .title(self.title.clone())
                .creator(self.creator.name().into()),
        );
        install_bookmarks(&mut doc, &self.outline);
        let mut tree = TagTree::new();
        for index in 0..self.pages.len() {
            let mut page = doc.start_page_with(PageSettings::new(
                self.geometry.width as f32,
                self.geometry.height as f32,
            ));
            let links = {
                let mut surface = page.surface();
                let mut canvas = Canvas {
                    output: Output::Pdf(&mut surface),
                    palette: Palette {
                        style: self.style,
                        appearance: Appearance::Print,
                    },
                    fill: [255; 3],
                    links: vec![],
                    tags: Default::default(),
                };
                self.draw(&mut canvas, index);
                canvas.tags.append_to(&mut tree, &mut order);
                canvas.links
            };
            for link in links {
                page.add_annotation(link);
            }
        }
        if !tree.children.is_empty() {
            doc.set_tag_tree(tree);
        }
        doc.finish().map(|bytes| (bytes, order)).map_err(|error| {
            std::io::Error::other(tr_format!(
                "PDF export failed: {error:?}",
                "PDF-eksport mislyktes. {error:?}"
            ))
        })
    }
    fn draw(&self, canvas: &mut Canvas, index: usize) {
        #[cfg(feature = "pdf-covers")]
        if let Some(Ok(cover)) = self.cover_at(index) {
            let (w, h) = self.dimensions();
            match &mut canvas.output {
                Output::Pdf(surface) => {
                    surface.draw_pdf_page(&cover.page.pdf, cover.page.size, cover.page.index)
                }
                Output::Raster(..) => canvas.image(
                    cover.page.bitmap.as_ref().expect("prepared cover"),
                    0.,
                    0.,
                    w,
                    h,
                    "",
                ),
            }
            return;
        }
        let palette = canvas.palette;
        canvas.fill = palette.rgb(Ink::Paper);
        canvas.artifact(|c| c.rect(0., 0., self.geometry.width, self.geometry.height));
        #[cfg(feature = "pdf-covers")]
        if let Some((page, x, y, scale)) = self.sheet(index) {
            let (w, h) = (self.geometry.width * scale, self.geometry.height * scale);
            match &mut canvas.output {
                Output::Pdf(surface) => {
                    surface.push_transform(&geom::Transform::from_translate(x as f32, y as f32));
                    surface.draw_pdf_page(
                        &page.pdf,
                        geom::Size::from_wh(w as f32, h as f32).unwrap(),
                        page.index,
                    );
                    surface.pop();
                }
                Output::Raster(..) => canvas.image(
                    page.bitmap.as_ref().expect("prepared sheet"),
                    x,
                    y,
                    w,
                    h,
                    "",
                ),
            }
        }
        let pdf = matches!(canvas.output, Output::Pdf(_));
        let internal = |key: &str| {
            self.destinations.get(key).map(|p| {
                Target::Destination(Destination::Xyz(XyzDestination::new(
                    p.page,
                    Point::from_xy(self.geometry.left as f32, p.y as f32),
                )))
            })
        };
        for mark in &self.pages[index].0 {
            match mark {
                Mark::Text {
                    x,
                    baseline,
                    line,
                    ink,
                } => {
                    for d in line.decorations.iter().filter(|d| d.highlight) {
                        canvas.fill = if palette.dark() {
                            [96, 79, 40]
                        } else {
                            [244, 232, 203]
                        };
                        canvas.artifact(|c| {
                            c.rect(
                                x + d.left,
                                baseline - line.ascent,
                                d.right - d.left,
                                line.ascent + line.descent,
                            )
                        });
                    }
                    canvas.fill = palette.rgb(*ink);
                    canvas.begin_text(line.tag, &line.logical_text);
                    canvas.text(line, *x, *baseline, 1.);
                    for f in &line.formulas {
                        f.draw(canvas, *x, *baseline);
                    }
                    canvas.end_text();
                    for d in &line.decorations {
                        let w = d.right - d.left;
                        if d.strike {
                            canvas.artifact(|c| {
                                c.rect(
                                    x + d.left,
                                    baseline - line.ascent * 0.34,
                                    w,
                                    self.style.rule_weight,
                                )
                            });
                        }
                        if d.underline {
                            canvas.artifact(|c| {
                                c.rect(x + d.left, baseline + 1., w, self.style.rule_weight)
                            });
                        }
                        if pdf
                            && let Some(link) = &d.link
                            && let Some(rect) = geom::Rect::from_xywh(
                                (x + d.left) as f32,
                                (baseline - line.ascent) as f32,
                                w as f32,
                                (line.ascent + line.descent) as f32,
                            )
                        {
                            let target = self
                                .destination(d)
                                .and_then(|key| internal(&key))
                                .or_else(|| {
                                    external_link(link).then(|| {
                                        Target::Action(LinkAction::new(link.clone()).into())
                                    })
                                });
                            if let Some(target) = target {
                                canvas.tags.order.link(index, d.label(), false);
                                canvas.links.push(LinkAnnotation::new(rect, target).into());
                            }
                        }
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
                    canvas.fill = palette.rgb(*ink);
                    if *radii == [0.; 2] {
                        canvas.artifact(|c| c.rect(*x, *y, *w, *h));
                    } else {
                        let points = alert_outline(*x, *y, *w, *h, *radii, *ink);
                        canvas.artifact(|c| c.path(&points, true, None));
                    }
                }
                Mark::Diagram {
                    x,
                    y,
                    scale,
                    diagram,
                } => diagram.draw(canvas, *x, *y, *scale, palette),
                Mark::Image {
                    x,
                    y,
                    w,
                    h,
                    image,
                    alt,
                } => canvas.image(image, *x, *y, *w, *h, alt),
                Mark::Jump { heading, y, height } if pdf => {
                    if let Some(target) = internal(&format!("heading-{heading}"))
                        && let Some(rect) = geom::Rect::from_xywh(
                            self.geometry.left as f32,
                            *y as f32,
                            self.geometry.content() as f32,
                            *height as f32,
                        )
                    {
                        canvas
                            .tags
                            .order
                            .link(index, &self.outline[*heading].title, true);
                        canvas.links.push(LinkAnnotation::new(rect, target).into());
                    }
                }
                _ => {}
            }
        }
    }
}

// Use the same shaper and paint primitives as document preview and PDF.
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
    fn raster(
        width: f64,
        height: f64,
        palette: Palette,
        draw: impl FnOnce(&mut Canvas, f64),
    ) -> Result<ColorImage, String> {
        let scale = 3.0_f64
            .min(1800. / width.max(1.))
            .min(1400. / height.max(1.));
        let w = (width * scale).ceil() as u32 + 24;
        let h = (height * scale).ceil() as u32 + 24;
        let mut pixmap = sk::Pixmap::new(w, h).ok_or(tr(
            "Could not allocate preview",
            "Kunne ikke opprette forhåndsvisningen",
        ))?;
        let [r, g, b] = palette.rgb(Ink::Paper);
        pixmap.fill(sk::Color::from_rgba8(r, g, b, 255));
        draw(
            &mut Canvas {
                output: Output::Raster(&mut pixmap, scale as f32),
                palette,
                fill: palette.rgb(Ink::Body),
                links: vec![],
                tags: Default::default(),
            },
            12. / scale,
        );
        Ok(ColorImage::from_rgba_premultiplied(
            [w as usize, h as usize],
            pixmap.data(),
        ))
    }
    if kind == Element::Diagram {
        let scene = crate::mermaid::cached(source)
            .map_err(|e| tr_format!("Line {} · {}", "Linje {} · {}", e.line + 1, e.message))?;
        let d = diagram::Diagram::prepare(
            scene,
            &mut typesetter,
            style.secondary.regular(),
            style.graphics.diagram_size,
        );

        raster(d.width, d.height, palette, |c, p| {
            d.draw(c, p, p, 1., palette)
        })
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

        raster(
            graphic.width,
            graphic.ascent + graphic.descent,
            palette,
            |c, p| {
                let y = p + graphic.ascent;
                formula::Placement {
                    x: 0.,
                    scale: 1.,
                    graphic,
                }
                .draw(c, p, y)
            },
        )
    }
}

fn pdf_run(surface: &mut Surface, run: &Run, left: f64, y: f64, scale: f64, color: [u8; 3]) {
    let glyphs: Vec<_> = run
        .glyphs
        .iter()
        .map(|g| {
            KrillaGlyph::new(
                GlyphId::new(g.id),
                (g.advance / run.size) as f32,
                (g.dx / run.size) as f32,
                (g.dy / run.size) as f32,
                0.,
                g.bytes.clone(),
                None,
            )
        })
        .collect();
    surface.set_stroke(None);
    surface.set_fill(Some(Fill {
        paint: pdf_color(color),
        ..Default::default()
    }));
    surface.draw_glyphs(
        Point::from_xy(left as f32, y as f32),
        &glyphs,
        run.font.pdf.clone(),
        &run.text,
        (run.size * scale) as f32,
        false,
    );
}

impl PrintLine {
    pub fn logical_text(&self) -> &str {
        &self.0.logical_text
    }
    pub fn draw(&self, surface: &mut Surface, x: f64, y: f64, color: [u8; 3]) {
        for run in &self.0.runs {
            pdf_run(surface, run, x + run.x, y - run.shift, 1., color);
        }
    }
}
