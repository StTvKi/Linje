//! A PDFKit document belongs to a single reader thread for its whole lifetime.
use super::*;
use crate::pdf::reader::{Text, invalid, normalized};
use core_graphics::{color_space::CGColorSpace, context::CGContext};
use foreign_types::ForeignType;
use objc2_foundation::NSRect;
use std::io;

pub struct PdfSource(Retained<PDFDocument>);
struct ContextRef;
unsafe impl objc2::encode::RefEncode for ContextRef {
    const ENCODING_REF: objc2::encode::Encoding =
        objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGContext", &[]));
}

impl PdfSource {
    pub fn open(bytes: &[u8]) -> io::Result<Self> {
        objc2::rc::autoreleasepool(|_| {
            let data = NSData::with_bytes(bytes);
            // SAFETY: PDFKit retains the data. No PDFKit object leaves the worker.
            unsafe {
                let doc: Option<Retained<PDFDocument>> =
                    msg_send![PDFDocument::alloc(),initWithData:&*data];
                let doc = doc.ok_or_else(invalid)?;
                let locked: bool = msg_send![&*doc, isLocked];
                if locked {
                    return Err(invalid());
                }
                Ok(Self(doc))
            }
        })
    }
    pub fn count(&self) -> usize {
        unsafe { msg_send![&*self.0, pageCount] }
    }
    fn page(&self, index: usize) -> io::Result<Retained<PDFPage>> {
        if index >= self.count() {
            return Err(invalid());
        }
        let page: Option<Retained<PDFPage>> = unsafe { msg_send![&*self.0,pageAtIndex:index] };
        page.ok_or_else(invalid)
    }
    fn geometry(page: &PDFPage) -> (NSRect, i64) {
        unsafe {
            (
                msg_send![page,boundsForBox:1_isize],
                msg_send![page, rotation],
            )
        }
    }
    pub fn size(&self, index: usize) -> io::Result<[f32; 2]> {
        objc2::rc::autoreleasepool(|_| {
            let page = self.page(index)?;
            let (b, r) = Self::geometry(&page);
            let mut size = [b.size.width as f32, b.size.height as f32];
            if r.rem_euclid(180) == 90 {
                size.swap(0, 1)
            }
            Ok(size)
        })
    }
    pub fn render(&self, index: usize, [w, h]: [usize; 2]) -> io::Result<egui::ColorImage> {
        objc2::rc::autoreleasepool(|_| {
            let page = self.page(index)?;
            let [pw, ph] = self.size(index)?;
            let mut canvas = CGContext::create_bitmap_context(
                None,
                w,
                h,
                8,
                w * 4,
                &CGColorSpace::create_device_rgb(),
                1,
            );
            canvas.set_rgb_fill_color(1., 1., 1., 1.);
            canvas.fill_rect(core_graphics::geometry::CGRect::new(
                &core_graphics::geometry::CGPoint::new(0., 0.),
                &core_graphics::geometry::CGSize::new(w as f64, h as f64),
            ));
            canvas.scale(w as f64 / f64::from(pw), h as f64 / f64::from(ph));
            // PDFDisplayBox.cropBox. PDFKit applies rotation, crop and visible annotations.
            let ptr: *mut ContextRef = canvas.as_ptr().cast();
            unsafe {
                let _: () = msg_send![&*page,drawWithBox:1_isize,toContext:ptr];
            }
            Ok(egui::ColorImage::from_rgba_premultiplied(
                [w, h],
                canvas.data(),
            ))
        })
    }
    pub fn search_text(&mut self, index: usize, _: &std::sync::Arc<Vec<u8>>) -> io::Result<String> {
        objc2::rc::autoreleasepool(|_| {
            let page = self.page(index)?;
            // Searching does not need character bounds until a hit is visible.
            unsafe {
                let copy: bool = msg_send![&*self.0, allowsCopying];
                if !copy {
                    return Ok(String::new());
                }
                let value: Option<Retained<NSString>> = msg_send![&*page, string];
                Ok(value
                    .map(|s| s.to_string().chars().take(100_000).collect())
                    .unwrap_or_default())
            }
        })
    }
    pub fn text(&mut self, index: usize, _: &std::sync::Arc<Vec<u8>>) -> io::Result<Text> {
        objc2::rc::autoreleasepool(|_| {
            let page = self.page(index)?;
            let (b, r) = Self::geometry(&page);
            let bounds = [b.origin.x, b.origin.y, b.size.width, b.size.height];
            // PDFKit indexes NSString by UTF-16 code unit, including surrogate pairs.
            let mut out = Text::default();
            unsafe {
                let copy: bool = msg_send![&*self.0, allowsCopying];
                if !copy {
                    return Ok(out);
                }
                let string: Option<Retained<NSString>> = msg_send![&*page, string];
                let Some(string) = string else { return Ok(out) };
                let count: usize = msg_send![&*page, numberOfCharacters];
                let mut i = 0;
                for c in string.to_string().chars().take(100_000) {
                    if i >= count {
                        break;
                    }
                    let rect: NSRect = msg_send![&*page,characterBoundsAtIndex:i as isize];
                    let xy = [
                        rect.origin.x,
                        rect.origin.y,
                        rect.origin.x + rect.size.width,
                        rect.origin.y + rect.size.height,
                    ];
                    out.push(c, normalized(bounds, r, xy));
                    i += c.len_utf16();
                }
            }
            Ok(out)
        })
    }
}
pub fn print_pdf(bytes: &[u8], _: usize) -> Result<(), String> {
    print(bytes)
}
