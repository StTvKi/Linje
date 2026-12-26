//! Verify source colour spaces in the final file, including resources of
//! placed pages, patterns and transparency groups. An output intent alone
//! does not describe RGB input.
use super::*;
use lopdf::ObjectId;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Check {
    // A single profile often occurs on every page.
    rgb_profiles: HashMap<ObjectId, bool>,
}

impl Check {
    pub(super) fn check(
        &mut self,
        doc: &Document,
        d: &Dictionary,
        press: &Press,
    ) -> io::Result<()> {
        if d.has(b"Resources") {
            let spaces = d
                .get_deref(b"Resources", doc)
                .and_then(Object::as_dict)
                .and_then(|r| r.get_deref(b"ColorSpace", doc))
                .and_then(Object::as_dict)
                .map_err(invalid)?;
            if !spaces.has(b"DefaultRGB") {
                return Err(unsupported());
            }
            for (name, space) in spaces.iter() {
                self.space(doc, space, name == b"DefaultRGB", press)?;
            }
        }
        if d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Image")
            && let Ok(space) = d.get(b"ColorSpace")
        {
            self.space(doc, space, false, press)?;
        }
        if let Ok(group) = d.get_deref(b"Group", doc).and_then(Object::as_dict)
            && group.get(b"S").and_then(Object::as_name).ok() == Some(b"Transparency")
            && let Ok(space) = group.get(b"CS")
        {
            self.space(doc, space, false, press)?;
        }
        Ok(())
    }

    fn space(
        &mut self,
        doc: &Document,
        space: &Object,
        default_rgb: bool,
        press: &Press,
    ) -> io::Result<()> {
        let (_, space) = doc.dereference(space).map_err(invalid)?;
        let Ok(array) = space.as_array() else {
            return if default_rgb {
                Err(unsupported())
            } else {
                Ok(())
            };
        };
        let kind = array.first().and_then(|v| v.as_name().ok());
        if kind != Some(b"ICCBased") {
            if default_rgb && !calibrated_rgb(doc, array) {
                return Err(unsupported());
            }
            return Ok(());
        }
        let [_, profile] = array.as_slice() else {
            return Err(unsupported());
        };
        let (id, object) = doc.dereference(profile).map_err(invalid)?;
        let id = id.ok_or_else(unsupported)?;
        let rgb = if let Some(&rgb) = self.rgb_profiles.get(&id) {
            rgb
        } else {
            let stream = object.as_stream().map_err(invalid)?;
            let n = stream
                .dict
                .get_deref(b"N", doc)
                .and_then(Object::as_i64)
                .map_err(invalid)?;
            let bytes = stream
                .get_plain_content_with_limit(LIMIT)
                .map_err(invalid)?;
            if !icc::source_matches(&bytes, n) || bytes == press.bytes.as_ref() {
                return Err(unsupported());
            }
            let rgb = &bytes[16..20] == b"RGB ";
            self.rgb_profiles.insert(id, rgb);
            rgb
        };
        if default_rgb && !rgb {
            return Err(unsupported());
        }
        Ok(())
    }
}

fn calibrated_rgb(doc: &Document, array: &[Object]) -> bool {
    let [Object::Name(kind), params] = array else {
        return false;
    };
    if kind != b"CalRGB" {
        return false;
    }
    let Ok(white) = doc
        .dereference(params)
        .and_then(|(_, value)| value.as_dict())
        .and_then(|d| d.get_deref(b"WhitePoint", doc))
        .and_then(Object::as_array)
    else {
        return false;
    };
    let [x, y, z] = white.as_slice() else {
        return false;
    };
    x.as_float_f64().is_ok_and(|v| v > 0.)
        && y.as_float_f64().ok() == Some(1.)
        && z.as_float_f64().is_ok_and(|v| v > 0.)
}
