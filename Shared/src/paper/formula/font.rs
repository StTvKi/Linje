//! Map mathematical alphabets and measure the exact same glyphs on both platforms.
//! All metrics are read in design units. Rounding to pixels here would make page
//! layout depend on the display or PDF preview zoom.
use super::{Graphic, Level, Mark, Style};
use crate::math::Variant;
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    charmap::Charmap,
    instance::{LocationRef, Size},
    metrics::GlyphMetrics,
    raw::{
        TableProvider,
        tables::gsub::{AlternateSubst, AlternateSubstFormat1, SubstitutionSubtables},
        tables::math::{
            MathConstant, MathConstants, MathGlyphInfo, MathVariants, PartFlags, StretchAxis,
        },
        types::Tag,
    },
};
use std::sync::OnceLock;

pub(in crate::paper) const DATA: &[u8] = include_bytes!("../../../assets/latinmodern-math.otf");

struct Metrics {
    advance: f64,
    top: f64,
    bottom: f64,
    left: f64,
    right: f64,
    italic: f64,
    attachment: Option<f64>,
}

struct Font {
    units: f64,
    charmap: Charmap<'static>,
    glyphs: GlyphMetrics<'static>,
    constants: MathConstants<'static>,
    info: MathGlyphInfo<'static>,
    variants: MathVariants<'static>,
    scripts: AlternateSubstFormat1<'static>,
    metrics: Vec<OnceLock<Metrics>>,
}

fn font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let face = FontRef::new(DATA).expect("bundled Latin Modern Math");
        let math = face.math().expect("Latin Modern Math table");
        let metrics = face.metrics(Size::unscaled(), LocationRef::default());
        Font {
            units: metrics.units_per_em.into(),
            charmap: face.charmap(),
            glyphs: face.glyph_metrics(Size::unscaled(), LocationRef::default()),
            constants: math.math_constants().unwrap(),
            info: math.math_glyph_info().unwrap(),
            variants: math.math_variants().unwrap(),
            scripts: script_alternates(&face).expect("Latin Modern script alternates"),
            metrics: (0..metrics.glyph_count).map(|_| OnceLock::new()).collect(),
        }
    })
}

// Latin Modern's ssty feature has one alternate substitution lookup. These
// wider forms keep small letters and numbers legible at 70% and 50% size.
fn script_alternates(face: &FontRef<'static>) -> Option<AlternateSubstFormat1<'static>> {
    let gsub = face.gsub().ok()?;
    let list = gsub.feature_list().ok()?;
    let record = list
        .feature_records()
        .iter()
        .find(|f| f.feature_tag() == Tag::new(b"ssty"))?;
    let feature = record.feature(list.offset_data()).ok()?;
    let index = feature.lookup_list_indices().first()?.get();
    let lookup = gsub
        .lookup_list()
        .ok()?
        .lookups()
        .get(index as usize)
        .ok()?;
    let SubstitutionSubtables::Alternate(tables) = lookup.subtables().ok()? else {
        return None;
    };
    let AlternateSubst::Format1(table) = tables.get(0).ok()? else {
        return None;
    };
    Some(table)
}

impl Font {
    fn script_glyph(&self, id: GlyphId, level: Level) -> Option<GlyphId> {
        let slot = match level {
            Level::Script => 0,
            Level::ScriptScript => 1,
            _ => return None,
        };
        let index = self.scripts.coverage().ok()?.get(id)?;
        let alternates = self.scripts.alternate_sets().get(index as usize).ok()?;
        let ids = alternates.alternate_glyph_ids();
        Some(ids.get(slot).or_else(|| ids.first())?.get().into())
    }

    fn metrics(&self, id: GlyphId) -> &Metrics {
        self.metrics[id.to_u32() as usize].get_or_init(|| {
            let bounds = self.glyphs.bounds(id).unwrap_or_default();
            let italic = self
                .info
                .math_italics_correction_info()
                .and_then(Result::ok)
                .and_then(|info| info.correction(id))
                .unwrap_or(0);
            let attachment = self
                .info
                .math_top_accent_attachment()
                .and_then(Result::ok)
                .and_then(|info| info.attachment(id));
            Metrics {
                advance: self.glyphs.advance_width(id).unwrap_or_default().into(),
                top: bounds.y_max.into(),
                bottom: bounds.y_min.into(),
                left: bounds.x_min.into(),
                right: bounds.x_max.into(),
                italic: italic.into(),
                attachment: attachment.map(f64::from),
            }
        })
    }
}

pub(super) fn percent(key: MathConstant) -> f64 {
    f64::from(font().constants.constant(key)) / 100.
}

pub(super) fn measure(key: MathConstant, size: f64) -> f64 {
    f64::from(font().constants.constant(key)) * size / font().units
}

fn alphabet(ch: char, variant: Variant) -> char {
    // Mathematical Alphanumeric Symbols. Italic h is in Letterlike Symbols.
    let bold = variant == Variant::Bold;
    if !bold && variant != Variant::Normal {
        return ch;
    }
    let (start, offset) = match ch {
        'h' if !bold => return 'ℎ',
        'A'..='Z' => (if bold { 0x1d400 } else { 0x1d434 }, 'A'),
        'a'..='z' => (if bold { 0x1d41a } else { 0x1d44e }, 'a'),
        '0'..='9' if bold => (0x1d7ce, '0'),
        'Α'..='Ω' if bold => (0x1d6a8, 'Α'),
        '∇' if bold => return '𝛁',
        'α'..='ω' => (if bold { 0x1d6c2 } else { 0x1d6fc }, 'α'),
        _ => {
            if let Some(i) = "∂ϵϑϰϕϱϖ".chars().position(|c| c == ch) {
                return char::from_u32((if bold { 0x1d6db } else { 0x1d715 }) + i as u32).unwrap();
            }
            return ch;
        }
    };
    char::from_u32(start + (ch as u32 - offset as u32)).unwrap()
}

impl Graphic {
    fn glyph(id: GlyphId, ch: char, size: f64) -> Self {
        let metrics = font().metrics(id);
        let k = size / font().units;
        Self {
            width: k * metrics.advance,
            ascent: k * metrics.top,
            descent: -k * metrics.bottom,
            italic: k * metrics.italic,
            attachment: metrics.attachment.map(|a| k * a),
            marks: vec![Mark::Glyph {
                id: id.to_u32() as u16,
                ch,
                x: 0.,
                y: 0.,
                size,
            }],
            ..Self::empty()
        }
    }

    pub(super) fn letter(ch: char, style: Style) -> Option<Self> {
        let mapped = alphabet(ch, style.variant);
        let id = font()
            .charmap
            .map(mapped)
            .or_else(|| font().charmap.map(ch))?;
        let id = font().script_glyph(id, style.level).unwrap_or(id);
        Some(Self::glyph(id, ch, style.em()))
    }

    pub(super) fn glyph_extent(&self) -> (f64, f64) {
        if let [Mark::Glyph { id, size, x, .. }] = self.marks.as_slice() {
            let m = font().metrics(GlyphId::new((*id).into()));
            let k = size / font().units;
            (x + m.left * k, x + m.right * k)
        } else {
            (0., self.width)
        }
    }

    /// Prefer a designed variant. Above the largest variant, join the font's
    /// own end pieces and repeatable sections without fattening the strokes.
    pub(super) fn stretch(ch: char, size: f64, target: f64, axis: StretchAxis) -> Self {
        let f = font();
        let Some(id) = f.charmap.map(ch) else {
            return Self::empty();
        };
        let Some(construction) = f.variants.glyph_construction(id, axis) else {
            return Self::glyph(id, ch, size);
        };
        let k = size / f.units;
        let mut selected = id;
        for record in construction.math_glyph_variant_records() {
            selected = record.variant_glyph().into();
            if f64::from(record.advance_measurement().to_u16()) * k >= target - 0.001 {
                return Self::glyph(selected, ch, size);
            }
        }
        let Some(Ok(assembly)) = construction.glyph_assembly() else {
            return Self::glyph(selected, ch, size);
        };
        let overlap = f64::from(f.variants.min_connector_overlap().to_u16()) * k;
        let parts = assembly.part_records();
        let mut fixed = overlap;
        let mut step = 0.;
        for part in parts {
            let advance = f64::from(part.full_advance().to_u16()) * k - overlap;
            if part.part_flags().contains(PartFlags::EXTENDER_FLAG) {
                step += advance;
            } else {
                fixed += advance;
            }
        }
        // Bound the work for pathological nested input.
        let count = ((target - fixed) / step).ceil().clamp(0., 128.) as usize;
        let mut result = Self::empty();
        let mut at = 0.;
        for part in parts {
            let copies = if part.part_flags().contains(PartFlags::EXTENDER_FLAG) {
                count
            } else {
                1
            };
            for _ in 0..copies {
                let glyph = Self::glyph(part.glyph_id().into(), ch, size);
                match axis {
                    StretchAxis::Vertical => result.place(glyph, 0., at),
                    StretchAxis::Horizontal => result.place(glyph, at, 0.),
                }
                at += f64::from(part.full_advance().to_u16()) * k - overlap;
            }
        }
        result
    }
}
