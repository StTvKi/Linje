use super::*;
pub(super) type Native = *const c_void;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    pub(super) static kCTFontAttributeName: CFStringRef;
    pub(super) static kCTForegroundColorFromContextAttributeName: CFStringRef;
    pub(super) fn CTFontCreateWithName(name: CFStringRef, size: f64, matrix: Native) -> Native;
    pub(super) fn CTFontCopyPostScriptName(font: Native) -> CFStringRef;
    pub(super) fn CTTypesetterCreateWithAttributedString(string: Native) -> Native;
    pub(super) fn CTTypesetterSuggestLineBreak(
        typesetter: Native,
        start: isize,
        width: f64,
    ) -> isize;
    pub(super) fn CTTypesetterSuggestClusterBreak(
        typesetter: Native,
        start: isize,
        width: f64,
    ) -> isize;
    pub(super) fn CTTypesetterCreateLine(typesetter: Native, range: CFRange) -> Native;
    pub(super) fn CTLineGetTypographicBounds(
        line: Native,
        ascent: *mut f64,
        descent: *mut f64,
        leading: *mut f64,
    ) -> f64;
    pub(super) fn CTLineGetStringRange(line: Native) -> CFRange;
    pub(super) fn CTLineGetOffsetForStringIndex(
        line: Native,
        index: isize,
        secondary: *mut f64,
    ) -> f64;
    pub(super) fn CTLineGetTrailingWhitespaceWidth(line: Native) -> f64;
    pub(super) fn CTLineDraw(line: Native, canvas: Native);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CGContextBeginTransparencyLayer(ctx: *mut c_void, info: CFDictionaryRef);
    pub(super) fn CGContextEndTransparencyLayer(ctx: *mut c_void);
    pub(super) fn CGContextAddEllipseInRect(ctx: *mut c_void, rect: CGRect);
    pub(super) fn CGPathCreateWithRoundedRect(
        rect: CGRect,
        rx: f64,
        ry: f64,
        transform: Native,
    ) -> *mut core_graphics::sys::CGPath;
    pub(super) static kCGPDFContextTitle: CFStringRef;
    pub(super) static kCGPDFContextCreator: CFStringRef;
    pub(super) fn CGDataConsumerCreateWithCFData(data: Native) -> Native;
    pub(super) fn CGDataConsumerRelease(consumer: Native);
    pub(super) fn CGPDFContextCreate(
        consumer: Native,
        media_box: *const CGRect,
        info: CFDictionaryRef,
    ) -> *mut c_void;
    pub(super) fn CGPDFContextBeginPage(canvas: Native, info: CFDictionaryRef);
    pub(super) fn CGPDFContextEndPage(canvas: Native);
    pub(super) fn CGPDFContextClose(canvas: Native);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CFDataCreateMutable(allocator: Native, capacity: isize) -> Native;
}

pub(super) struct TextObject(pub(super) Native);

impl TextObject {
    pub(super) fn new(owned: Native) -> Self {
        assert!(!owned.is_null(), "Core Text failed to allocate an object");
        Self(owned)
    }
}
impl Drop for TextObject {
    fn drop(&mut self) {
        // The Create functions transfer one owned Core Foundation reference.
        unsafe { CFRelease(self.0) }
    }
}
