use super::*;
use std::sync::Arc;

pub(crate) struct Page {
    pub index: usize,
    pub pdf: krilla::pdf::PdfDocument,
    pub size: krilla::geom::Size,
    pub bitmap: Option<crate::assets::Bitmap>,
}

impl Page {
    pub fn source(pdf: hayro_syntax::Pdf, _: (f64, f64), index: usize) -> io::Result<Self> {
        let (w, h) = pdf
            .pages()
            .get(index)
            .ok_or_else(invalid)?
            .render_dimensions();
        Ok(Self {
            index,
            size: krilla::geom::Size::from_wh(w, h).ok_or_else(invalid)?,
            pdf: krilla::pdf::PdfDocument::new(Arc::new(pdf)),
            bitmap: None,
        })
    }
    pub fn open(bytes: Vec<u8>, size: (f64, f64)) -> io::Result<Self> {
        Self::render(bytes, size, 300.)
    }
    pub fn render(bytes: Vec<u8>, size: (f64, f64), dpi: f64) -> io::Result<Self> {
        let pixels = |points: f64| (points * dpi / 72.).round() as u32;
        let bitmap = crate::pdf_preview::raster(&bytes, (pixels(size.0), pixels(size.1)))?;
        let mut page = Self::source(
            hayro_syntax::Pdf::new(Arc::new(bytes)).map_err(|_| invalid())?,
            size,
            0,
        )?;
        page.bitmap = Some(crate::assets::graphics_image(bitmap));
        Ok(page)
    }
}
