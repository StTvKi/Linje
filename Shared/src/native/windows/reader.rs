//! Render in one worker-owned MTA. WinRT does not expose text runs, so use the
//! already bundled Hayro interpreter for the selectable text layer only.
use crate::{
    pdf::reader::{Text, invalid},
    pdf_preview as raster,
};
use ::windows::{Data::Pdf::PdfDocument, core::Interface};
use eframe::egui;
use hayro::{
    hayro_interpret::{font::Glyph, hayro_cmap::BfString, *},
    hayro_syntax::Pdf,
};
use kurbo::{Affine, BezPath, Rect};
use std::{io, sync::Arc};

pub struct PdfSource {
    pdf: PdfDocument,
    _stream: raster::Close,
    _apartment: raster::Apartment,
    text: Option<Pdf>,
}
impl PdfSource {
    pub fn open(bytes: &[u8]) -> io::Result<Self> {
        let apartment = raster::Apartment::enter()?;
        let (pdf, stream) = raster::load(bytes).map_err(|_| invalid())?;
        Ok(Self {
            pdf,
            _stream: stream,
            _apartment: apartment,
            text: None,
        })
    }
    pub fn count(&self) -> usize {
        self.pdf.PageCount().unwrap_or(0) as usize
    }
    pub fn size(&self, index: usize) -> io::Result<[f32; 2]> {
        let page = self.pdf.GetPage(index as u32)?;
        let _close = raster::Close(page.cast()?);
        let s = page.Size()?;
        Ok([s.Width * 0.75, s.Height * 0.75])
    }
    pub fn render(&self, index: usize, [w, h]: [usize; 2]) -> io::Result<egui::ColorImage> {
        let size = (w as u32, h as u32);
        if !crate::mcp::raster::valid_size(size) {
            return Err(invalid());
        }
        let png = raster::render_at(&self.pdf, index as u32, size)?;
        let image = raster::decode(png, size)?.to_rgba8();
        Ok(egui::ColorImage::from_rgba_unmultiplied([w, h], &image))
    }
    pub fn search_text(&mut self, index: usize, bytes: &Arc<Vec<u8>>) -> io::Result<String> {
        self.text(index, bytes).map(|t| t.string)
    }
    pub fn text(&mut self, index: usize, bytes: &Arc<Vec<u8>>) -> io::Result<Text> {
        if self.text.is_none() {
            self.text = Some(Pdf::new(bytes.clone()).map_err(|_| invalid())?)
        }
        let pdf = self.text.as_ref().ok_or_else(invalid)?;
        let page = pdf.pages().get(index).ok_or_else(invalid)?;
        let (w, h) = page.render_dimensions();
        let cache = InterpreterCache::new();
        let mut ctx = Context::new(
            page.initial_transform(true).to_kurbo(),
            Rect::new(0., 0., w as f64, h as f64),
            &cache,
            page.xref(),
            Default::default(),
        );
        let mut layer = Layer {
            w,
            h,
            out: Text::default(),
        };
        interpret_page(page, &mut ctx, &mut layer);
        Ok(layer.out)
    }
}
struct Layer {
    w: f32,
    h: f32,
    out: Text,
}
impl<'a> Device<'a> for Layer {
    fn set_soft_mask(&mut self, _: Option<SoftMask<'a>>) {}
    fn set_blend_mode(&mut self, _: BlendMode) {}
    fn draw_path(&mut self, _: &BezPath, _: Affine, _: &Paint<'a>, _: &PathDrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn pop_transparency_group(&mut self) {}
    fn pop_clip_path(&mut self) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: Affine) {}
    fn draw_glyph(
        &mut self,
        glyph: &Glyph<'a>,
        matrix: Affine,
        local: Affine,
        _: &Paint<'a>,
        mode: &GlyphDrawMode,
    ) {
        if self.out.boxes.len() >= 100_000 || matches!(mode, GlyphDrawMode::Invisible) {
            return;
        }
        let Some(text) = glyph.as_unicode() else {
            return;
        };
        let Glyph::Outline(g) = glyph else { return };
        let advance = g.advance_width().unwrap_or(500.) as f64;
        let width = if advance <= 2. {
            advance * 1000.
        } else {
            advance
        };
        let b = (matrix * local).transform_rect_bbox(Rect::new(0., -200., width, 800.));
        let r = egui::Rect::from_min_max(
            egui::pos2(b.x0 as f32 / self.w, b.y0 as f32 / self.h),
            egui::pos2(b.x1 as f32 / self.w, b.y1 as f32 / self.h),
        );
        if !r.is_finite() {
            return;
        }
        if let Some(prev) = self.out.boxes.last().copied() {
            if r == prev && matches!(mode, GlyphDrawMode::Stroke(_)) {
                return;
            }
            if (prev.center().y - r.center().y).abs() > r.height() * 0.7 {
                self.out.push('\n', egui::Rect::NOTHING)
            } else if r.left() - prev.right() > r.height() * 0.18 * self.h / self.w
                && !self.out.string.ends_with(' ')
            {
                self.out.push(' ', egui::Rect::NOTHING)
            }
        }
        match text {
            BfString::Char(c) => self.out.push(c, r),
            BfString::String(s) => {
                for c in s.chars() {
                    self.out.push(c, r)
                }
            }
        }
    }
}
