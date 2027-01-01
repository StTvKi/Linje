use super::*;
use core_graphics::path::SysCGPathRef;
pub(super) type Native = *const c_void;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    pub(super) static kCTFontAttributeName: CFStringRef;
    pub(super) static kCTForegroundColorFromContextAttributeName: CFStringRef;
    pub(super) static kCTForegroundColorAttributeName: CFStringRef;
    pub(super) static kCTBaselineOffsetAttributeName: CFStringRef;
    pub(super) static kCTUnderlineStyleAttributeName: CFStringRef;
    pub(super) static kCTLanguageAttributeName: CFStringRef;
    pub(super) static kCTKernAttributeName: CFStringRef;
    pub(super) fn CTFontCreateWithName(name: CFStringRef, size: f64, matrix: Native) -> Native;
    pub(super) fn CTFontCopyPostScriptName(font: Native) -> CFStringRef;
    pub(super) fn CTFontGetUnderlinePosition(font: Native) -> f64;
    pub(super) fn CTFontGetUnderlineThickness(font: Native) -> f64;
    pub(super) fn CTFontCreatePathForGlyph(
        font: Native,
        glyph: u16,
        matrix: Native,
    ) -> SysCGPathRef;
    pub(super) fn CTFontCopyFontDescriptor(font: Native) -> Native;
    pub(super) fn CTFontDescriptorCreateCopyWithFeature(
        descriptor: Native,
        feature: Native,
        selector: Native,
    ) -> Native;
    pub(super) fn CTFontCreateWithFontDescriptor(
        descriptor: Native,
        size: f64,
        matrix: Native,
    ) -> Native;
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
    pub(super) fn CTLineGetTrailingWhitespaceWidth(line: Native) -> f64;
    pub(super) fn CTLineGetImageBounds(line: Native, canvas: Native) -> CGRect;
    pub(super) fn CTLineGetOffsetForStringIndex(
        line: Native,
        index: isize,
        secondary: *mut f64,
    ) -> f64;
    pub(super) fn CTLineEnumerateCaretOffsets(
        line: Native,
        block: &block2::Block<dyn Fn(f64, isize, u8, *mut u8) + '_>,
    );
    pub(super) fn CTLineDraw(line: Native, canvas: Native);
    pub(super) fn CTLineGetGlyphRuns(line: Native) -> CFArrayRef;
    pub(super) fn CTRunGetAttributes(run: Native) -> CFDictionaryRef;
    pub(super) fn CTRunGetGlyphCount(run: Native) -> isize;
    pub(super) fn CTRunGetPositions(run: Native, range: CFRange, positions: *mut CGPoint);
    pub(super) fn CTRunGetGlyphs(run: Native, range: CFRange, glyphs: *mut u16);
    pub(super) fn CTRunGetImageBounds(run: Native, context: Native, range: CFRange) -> CGRect;
    pub(super) fn CTRunGetTypographicBounds(
        run: Native,
        range: CFRange,
        ascent: *mut f64,
        descent: *mut f64,
        leading: *mut f64,
    ) -> f64;
    pub(super) fn CTRunGetStringRange(run: Native) -> CFRange;
    pub(super) fn CTRunDraw(run: Native, canvas: Native, range: CFRange);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CGPathCreateCopyByIntersectingPath(
        path: SysCGPathRef,
        mask: SysCGPathRef,
        even_odd: bool,
    ) -> SysCGPathRef;
    pub(super) fn CGPathGetPathBoundingBox(path: SysCGPathRef) -> CGRect;
    pub(super) static kCGPDFContextTitle: CFStringRef;
    pub(super) static kCGPDFContextCreator: CFStringRef;
    pub(super) static kCGPDFTagPropertyAlternativeText: CFStringRef;
    pub(super) static kCGPDFTagPropertyActualText: CFStringRef;
    pub(super) fn CGDataConsumerCreateWithCFData(data: Native) -> Native;
    pub(super) fn CGDataConsumerRelease(consumer: Native);
    pub(super) fn CGPDFContextCreate(
        consumer: Native,
        media_box: *const CGRect,
        info: CFDictionaryRef,
    ) -> *mut c_void;
    pub(super) fn CGPDFContextBeginPage(canvas: Native, info: CFDictionaryRef);
    pub(super) fn CGPDFContextEndPage(canvas: Native);
    pub(super) fn CGPDFContextBeginTag(canvas: Native, tag: i32, properties: CFDictionaryRef);
    pub(super) fn CGPDFContextEndTag(canvas: Native);
    pub(super) fn CGPDFContextClose(canvas: Native);
    pub(super) fn CGPDFContextAddDestinationAtPoint(
        canvas: Native,
        name: CFStringRef,
        point: CGPoint,
    );
    pub(super) fn CGPDFContextSetDestinationForRect(
        canvas: Native,
        name: CFStringRef,
        rect: CGRect,
    );
    pub(super) fn CGPDFContextSetURLForRect(canvas: Native, url: CFURLRef, rect: CGRect);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CFDataCreateMutable(allocator: Native, capacity: isize) -> Native;
    pub(super) fn CFLocaleCopyCurrent() -> Native;
    pub(super) fn CFLocaleCreate(allocator: Native, identifier: CFStringRef) -> Native;
    pub(super) fn CFStringIsHyphenationAvailableForLocale(locale: Native) -> u8;
    pub(super) fn CFAttributedStringGetString(string: Native) -> CFStringRef;
    pub(super) fn CFStringGetCharacterAtIndex(string: CFStringRef, index: isize) -> u16;
    pub(super) fn CFStringGetRangeOfComposedCharactersAtIndex(
        string: CFStringRef,
        index: isize,
    ) -> CFRange;
    pub(super) fn CFStringGetHyphenationLocationBeforeIndex(
        string: CFStringRef,
        index: isize,
        range: CFRange,
        options: usize,
        locale: Native,
        character: *mut u32,
    ) -> isize;
}

pub(super) struct TextObject(pub(super) Native);

impl TextObject {
    pub(super) fn new(owned: Native) -> Self {
        assert!(!owned.is_null(), "Core Text failed to allocate an object");
        Self(owned)
    }
}

impl Clone for TextObject {
    fn clone(&self) -> Self {
        // Each shared line owns one reference to the immutable Core Text object.
        Self(unsafe { CFRetain(self.0) })
    }
}

impl Drop for TextObject {
    fn drop(&mut self) {
        // The Create functions transfer one owned Core Foundation reference.
        unsafe { CFRelease(self.0) }
    }
}
