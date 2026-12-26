use super::*;
use core_graphics::{
    context::CGContext,
    data_provider::CGDataProvider,
    geometry::{CGAffineTransform, CGPoint, CGRect, CGSize},
};
use foreign_types::ForeignType;
use std::{ffi::c_void, sync::Arc};

type Native = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPDFDocumentCreateWithProvider(provider: Native) -> Native;
    fn CGPDFDocumentRelease(doc: Native);
    fn CGPDFDocumentIsEncrypted(doc: Native) -> bool;
    fn CGPDFDocumentGetNumberOfPages(doc: Native) -> usize;
    fn CGPDFDocumentGetPage(doc: Native, number: usize) -> Native;
    fn CGPDFPageGetBoxRect(page: Native, kind: i32) -> CGRect;
    fn CGPDFPageGetRotationAngle(page: Native) -> i32;
    fn CGPDFPageGetDrawingTransform(
        page: Native,
        kind: i32,
        bounds: CGRect,
        rotation: i32,
        aspect: bool,
    ) -> CGAffineTransform;
    fn CGContextDrawPDFPage(ctx: Native, page: Native);
}

pub(crate) struct Page {
    index: usize,
    doc: Native,
    transform: CGAffineTransform,
}
impl Drop for Page {
    fn drop(&mut self) {
        // SAFETY: The document owns the borrowed page and retains its provider.
        unsafe { CGPDFDocumentRelease(self.doc) }
    }
}

impl Page {
    pub fn source(pdf: hayro_syntax::Pdf, size: (f64, f64), index: usize) -> io::Result<Self> {
        Self::at(
            pdf.data().as_ref().as_ref().to_vec(),
            size,
            index + 1,
            pdf.pages().len(),
        )
    }
    pub fn open(bytes: Vec<u8>, size: (f64, f64)) -> io::Result<Self> {
        Self::at(bytes, size, 1, 1)
    }
    fn at(bytes: Vec<u8>, (w, h): (f64, f64), index: usize, count: usize) -> io::Result<Self> {
        let provider = CGDataProvider::from_buffer(Arc::new(bytes));
        // SAFETY: The provider is live during creation. Take ownership only on success.
        unsafe {
            let doc = CGPDFDocumentCreateWithProvider(provider.as_ptr().cast());
            if doc.is_null() {
                return Err(invalid());
            }

            if CGPDFDocumentIsEncrypted(doc)
                || CGPDFDocumentGetNumberOfPages(doc) != count
                || CGPDFDocumentGetPage(doc, index).is_null()
            {
                CGPDFDocumentRelease(doc);
                return Err(invalid());
            }
            let page = CGPDFDocumentGetPage(doc, index);
            let mut size = CGPDFPageGetBoxRect(page, 0).size;
            if CGPDFPageGetRotationAngle(page).rem_euclid(180) == 90 {
                std::mem::swap(&mut size.width, &mut size.height);
            }
            // Use the original box to avoid scaling type by rounding fractions.
            let bounds = CGRect::new(&CGPoint::new(0., 0.), &size);
            let result = Self {
                index,
                doc,
                transform: CGPDFPageGetDrawingTransform(page, 0, bounds, 0, true),
            };
            if !super::matches_size((size.width, size.height), (w, h)) {
                return Err(invalid());
            }
            Ok(result)
        }
    }

    pub fn draw(&self, canvas: &CGContext, (w, h): (f64, f64)) {
        // SAFETY: The selected page was checked at creation. Quartz accounts for the
        // inherited page rotation and a non-zero media box origin.
        unsafe {
            let page = CGPDFDocumentGetPage(self.doc, self.index);
            let bounds = CGRect::new(&CGPoint::new(0., 0.), &CGSize::new(w, h));
            canvas.save();
            canvas.set_rgb_fill_color(1., 1., 1., 1.);
            canvas.fill_rect(bounds);
            canvas.concat_ctm(self.transform);
            CGContextDrawPDFPage(canvas.as_ptr().cast(), page);
            canvas.restore();
        }
    }
}
