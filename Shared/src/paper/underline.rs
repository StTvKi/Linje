//! Underlines in unscaled Core Text coordinates, relative to the line origin.
//! Measuring against a bitmap context would round the rule at each zoom level.
use super::*;
use core_foundation::dictionary::CFDictionaryGetValue;
use core_graphics::path::CGPath;
use std::ptr::null_mut;

// Intersect just the strip occupied by the underline with the outline. Using
// the entire glyph box would leave a gap as wide as the bowl of a 'p'.
fn crossing(run: Native, font: Native, glyph: CFRange, strip: CGRect) -> Option<Range<f64>> {
    // The caller passes a single glyph within the run, so both buffers hold
    // exactly one value. The run retains the font while we borrow it.
    let mut id = 0;
    let mut position = CGPoint::new(0., 0.);
    let path = unsafe {
        CTRunGetGlyphs(run, glyph, &mut id);
        CTRunGetPositions(run, glyph, &mut position);
        CTFontCreatePathForGlyph(font, id, null())
    };
    if path.is_null() {
        return None;
    }
    // Both Create calls return owned paths. Work in the glyph's local space.
    let outline = unsafe { CGPath::from_ptr(path) };
    let mask = CGPath::from_rect(
        CGRect::new(
            &CGPoint::new(strip.origin.x - position.x, strip.origin.y - position.y),
            &strip.size,
        ),
        None,
    );
    let path =
        unsafe { CGPathCreateCopyByIntersectingPath(outline.as_ptr(), mask.as_ptr(), false) };
    if path.is_null() {
        return None;
    }
    let intersection = unsafe { CGPath::from_ptr(path) };
    let bounds = unsafe { CGPathGetPathBoundingBox(intersection.as_ptr()) };
    let left = position.x + bounds.origin.x;
    (!bounds.is_empty()).then_some(left..left + bounds.size.width)
}

pub(super) fn segments(run: &CFType, line_width: f64, mut emit: impl FnMut(CGRect)) {
    let run = run.as_CFTypeRef();
    // The run is owned by the line. Read the actual font after fallback,
    // and the run origin including any superscript or subscript offset.
    let count = unsafe { CTRunGetGlyphCount(run) };
    let attributes = unsafe { CTRunGetAttributes(run) };
    if count == 0
        || unsafe { CFDictionaryContainsKey(attributes, kCTUnderlineStyleAttributeName.cast()) }
            == 0
    {
        return;
    }
    let font = unsafe { CFDictionaryGetValue(attributes, kCTFontAttributeName.cast()) };
    if font.is_null() {
        return;
    }
    let mut origin = CGPoint::new(0., 0.);
    let all = CFRange {
        location: 0,
        length: count,
    };
    let (width, offset, thickness) = unsafe {
        CTRunGetPositions(
            run,
            CFRange {
                location: 0,
                length: 1,
            },
            &mut origin,
        );
        (
            CTRunGetTypographicBounds(run, all, null_mut(), null_mut(), null_mut()),
            CTFontGetUnderlinePosition(font),
            CTFontGetUnderlineThickness(font).max(0.35),
        )
    };
    // Keep at least one stroke of white space below the baseline. A wrapped
    // run can include a final space excluded from the line's visible width.
    let y = origin.y + offset.min(-thickness) - thickness;
    let width = width.min(line_width - origin.x);
    if width <= 0. {
        return;
    }
    let strip = CGRect::new(&CGPoint::new(origin.x, y), &CGSize::new(width, thickness));
    let mut start = origin.x;
    let end = start + width;
    let mut draw = |left: f64, right: f64| {
        if right > left {
            emit(CGRect::new(
                &CGPoint::new(left, y),
                &CGSize::new(right - left, thickness),
            ));
        }
    };
    // Most runs never touch the rule. Only inspect individual outlines for
    // glyphs whose ink reaches it. NULL gets bounds in points at every zoom.
    let touches = |range| {
        let bounds = unsafe { CTRunGetImageBounds(run, null(), range) };
        bounds.origin.y < y + thickness && bounds.origin.y + bounds.size.height > y
    };
    if touches(all) {
        for location in 0..count {
            let glyph = CFRange {
                location,
                length: 1,
            };
            if touches(glyph)
                && let Some(ink) = crossing(run, font, glyph, strip)
            {
                draw(start, (ink.start - thickness).min(end));
                start = start.max(ink.end + thickness);
            }
        }
    }
    draw(start, end);
}
