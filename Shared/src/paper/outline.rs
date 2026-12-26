use core_foundation::{
    array::CFArray,
    base::{CFType, TCFType},
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    string::{CFString, CFStringRef},
};
use core_graphics::geometry::{CGPoint, CGRect, CGSize};

use super::{Bookmark, CGContext, ForeignType, Native};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGPDFOutlineChildren: CFStringRef;
    static kCGPDFOutlineTitle: CFStringRef;
    static kCGPDFOutlineDestination: CFStringRef;
    static kCGPDFOutlineDestinationRect: CFStringRef;
    fn CGRectCreateDictionaryRepresentation(rect: CGRect) -> CFDictionaryRef;
    fn CGPDFContextSetOutline(context: Native, outline: CFDictionaryRef);
}

pub fn install(canvas: &CGContext, height: f64, headings: &[Bookmark]) {
    if headings.is_empty() {
        return;
    }
    let mut pending = headings.iter().peekable();
    let children = children(&mut pending, 0, height);
    unsafe {
        let root = CFDictionary::from_CFType_pairs(&[(
            CFString::wrap_under_get_rule(kCGPDFOutlineChildren),
            CFArray::from_CFTypes(&children).as_CFType(),
        )]);
        CGPDFContextSetOutline(canvas.as_ptr().cast(), root.as_concrete_TypeRef());
    }
}

fn children<'a>(
    pending: &mut std::iter::Peekable<impl Iterator<Item = &'a Bookmark>>,
    parent_level: usize,
    height: f64,
) -> Vec<CFDictionary<CFString, CFType>> {
    let mut result = Vec::new();
    while let Some(heading) = pending.next_if(|heading| heading.level > parent_level) {
        let nested = children(pending, heading.level, height);
        unsafe {
            let mut fields = vec![
                (
                    CFString::wrap_under_get_rule(kCGPDFOutlineTitle),
                    CFString::new(&heading.title).as_CFType(),
                ),
                (
                    CFString::wrap_under_get_rule(kCGPDFOutlineDestination),
                    CFNumber::from(heading.page as i64 + 1).as_CFType(),
                ),
            ];
            let rect = CGRect::new(
                &CGPoint::new(heading.x, height - heading.y - 18.0),
                &CGSize::new(1.0, 18.0),
            );
            let dictionary = CGRectCreateDictionaryRepresentation(rect);
            if !dictionary.is_null() {
                let rect: CFDictionary = CFDictionary::wrap_under_create_rule(dictionary);
                fields.push((
                    CFString::wrap_under_get_rule(kCGPDFOutlineDestinationRect),
                    rect.as_CFType(),
                ));
            }
            if !nested.is_empty() {
                fields.push((
                    CFString::wrap_under_get_rule(kCGPDFOutlineChildren),
                    CFArray::from_CFTypes(&nested).as_CFType(),
                ));
            }
            result.push(CFDictionary::from_CFType_pairs(&fields));
        }
    }
    result
}
