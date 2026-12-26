//! Take one offline snapshot of fonts available to this process. Core Text
//! also works in the PDF exporter and the MCP server without an AppKit window.
use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFType, CFTypeRef, TCFType},
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    set::{CFSet, CFSetRef},
    string::{CFString, CFStringRef},
};
use std::ptr;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontCollectionCreateFromAvailableFonts(options: CFDictionaryRef) -> CFTypeRef;
    fn CTFontCollectionCopyFontAttributes(
        collection: CFTypeRef,
        names: CFSetRef,
        options: u32,
    ) -> CFArrayRef;
    static kCTFontFamilyNameAttribute: CFStringRef;
    static kCTFontStyleNameAttribute: CFStringRef;
    static kCTFontNameAttribute: CFStringRef;
    static kCTFontTraitsAttribute: CFStringRef;
    static kCTFontSymbolicTrait: CFStringRef;
    static kCTFontWeightTrait: CFStringRef;
    static kCTFontWidthTrait: CFStringRef;
}

use super::Face;
pub(super) fn available() -> Vec<Face> {
    // The collection and attribute array are owned. Only Rust strings
    // and numbers leave this function.
    unsafe {
        let collection =
            CFType::wrap_under_create_rule(CTFontCollectionCreateFromAvailableFonts(ptr::null()));
        let names = CFSet::from_slice(
            &[
                kCTFontFamilyNameAttribute,
                kCTFontStyleNameAttribute,
                kCTFontNameAttribute,
                kCTFontTraitsAttribute,
            ]
            .map(|key| CFString::wrap_under_get_rule(key)),
        );
        let attributes: CFArray<CFDictionary<CFType, CFType>> =
            CFArray::wrap_under_create_rule(CTFontCollectionCopyFontAttributes(
                collection.as_CFTypeRef(),
                names.as_concrete_TypeRef(),
                0,
            ));
        attributes
            .iter()
            .filter_map(|entry| {
                let string = |key: CFStringRef| {
                    let s = entry.find(key.cast())?.downcast::<CFString>()?.to_string();
                    (!s.trim().is_empty() && !s.contains(['\n', '\r'])).then_some(s)
                };
                let family = string(kCTFontFamilyNameAttribute)?;
                let postscript = string(kCTFontNameAttribute)?;
                let label = string(kCTFontStyleNameAttribute)
                    .map_or_else(|| postscript.clone(), |style| format!("{family} {style}"));
                let traits = entry
                    .find(kCTFontTraitsAttribute.cast())
                    .and_then(|v| v.downcast::<CFDictionary>());
                let number = |key: CFStringRef| {
                    let value = traits.as_ref()?.find(key.cast())?;
                    CFType::wrap_under_get_rule(*value)
                        .downcast::<CFNumber>()?
                        .to_f64()
                };
                let flags = number(kCTFontSymbolicTrait).unwrap_or_default() as i64;
                Some(Face {
                    family,
                    label,
                    postscript,
                    italic: flags & 1 != 0,
                    bold: flags & 2 != 0,
                    weight: number(kCTFontWeightTrait).unwrap_or_default(),
                    width: number(kCTFontWidthTrait).unwrap_or_default(),
                })
            })
            .collect()
    }
}
