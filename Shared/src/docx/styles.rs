//! Native paragraph and character styles. Keep the font, spacing and colour
//! decisions in the shared document model and the Word units here.
use super::*;
use crate::{
    document::{Family, Settings, Style},
    paper::Ink,
};

// Word needs a family name, not the PostScript face name used by the shaper.
fn family_name(family: Family) -> &'static str {
    match family {
        Family::Georgia => "Georgia",
        Family::Arial => "Arial",
        Family::Times => "Times New Roman",
        Family::Baskerville => {
            if cfg!(windows) {
                "Georgia"
            } else {
                "Baskerville"
            }
        }
        Family::Helvetica => {
            if cfg!(windows) {
                "Arial"
            } else {
                "Helvetica Neue"
            }
        }
        Family::Palatino => {
            if cfg!(windows) {
                "Palatino Linotype"
            } else {
                "Palatino"
            }
        }
        Family::Menlo => {
            if cfg!(windows) {
                "Consolas"
            } else {
                "Menlo"
            }
        }
    }
}

pub(super) fn color(style: &'static Style, ink: Ink) -> String {
    let [r, g, b] = paper::print_color(style, ink);
    format!("{r:02X}{g:02X}{b:02X}")
}

fn font(family: Family, size: f64, bold: bool, italic: bool, color: &str) -> String {
    spaced_font(family, size, bold, italic, color, None)
}

fn spaced_font(
    family: Family,
    size: f64,
    bold: bool,
    italic: bool,
    color: &str,
    tracking: Option<i16>,
) -> String {
    let spacing = tracking
        .map(|value| letter_spacing(value, size))
        .unwrap_or_default();
    let name = family_name(family);
    let half_points = (size * 2.).round();
    let b = if bold { "<w:b/>" } else { "" };
    let i = if italic { "<w:i/>" } else { "" };
    format!(
        r#"<w:rFonts w:ascii="{name}" w:hAnsi="{name}"/>{b}{i}<w:color w:val="{color}"/>{spacing}<w:sz w:val="{half_points}"/>"#
    )
}

// Run spacing is signed twentieths of a point in Word. Keep it out of
// Normal so captions, code, tables and notes cannot inherit body tracking.
pub(super) fn letter_spacing(tracking: i16, size: f64) -> String {
    let twips = (f64::from(tracking) * size / 50.).round() as i32;
    format!(r#"<w:spacing w:val="{twips}"/>"#)
}

fn spacing(before: f64, after: f64, height: f64) -> String {
    // A fixed line box clips equations and inline pictures.
    format!(
        r#"<w:spacing w:before="{}" w:after="{}" w:line="{}" w:lineRule="atLeast"/>"#,
        twips(before),
        twips(after),
        twips(height)
    )
}

fn paragraph(out: &mut String, id: &str, name: &str, properties: &str, text: &str) {
    let quick =
        if id.starts_with("Heading") || matches!(id, "Title" | "Subtitle" | "Caption" | "Quote") {
            "<w:qFormat/>"
        } else {
            ""
        };
    out.push_str(&format!(
        r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/>
<w:basedOn w:val="Normal"/><w:next w:val="Normal"/>{quick}
<w:pPr>{properties}</w:pPr><w:rPr>{text}</w:rPr></w:style>"#
    ));
}

pub(super) fn border(edge: &str, points: f64, space: u32, color: &str) -> String {
    if points <= 0. {
        return String::new();
    }
    let eighths = (points * 8.).round().clamp(2., 96.);
    format!(r#"<w:{edge} w:val="single" w:sz="{eighths}" w:space="{space}" w:color="{color}"/>"#)
}

fn rail(points: f64, space: u32, color: &str) -> String {
    if points <= 0. {
        return String::new();
    }
    format!("<w:pBdr>{}</w:pBdr>", border("left", points, space, color))
}

pub(super) fn shading(fill: &str) -> String {
    format!(r#"<w:shd w:val="clear" w:fill="{fill}"/>"#)
}

pub(super) fn xml(
    settings: &Settings,
    language: Language,
    width: u32,
    blocks: &[markdown::Block],
    product: &str,
) -> String {
    let style = settings.style();
    let (size, line, gap) = settings.body_metrics();
    let lang = if language == Language::Bokmal {
        "nb-NO"
    } else {
        "en-US"
    };
    let body = color(style, Ink::Body);
    let accent = color(style, Ink::Accent);
    let muted = color(style, Ink::Muted);
    let mut out = format!(
        r#"<w:styles xmlns:w="{W}">
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/>
<w:pPr>{}</w:pPr><w:rPr>{}<w:lang w:val="{lang}"/></w:rPr></w:style>"#,
        spacing(0., gap, line),
        font(style.body, size, false, false, &body)
    );
    let body_spacing = settings.layout.body_spacing();
    let heading_spacing = settings.layout.heading_spacing();
    if body_spacing != 0 {
        paragraph(
            &mut out,
            "LinjeBody",
            &format!("{product} Body"),
            "",
            &letter_spacing(body_spacing, size),
        );
    }
    for (i, h) in style.headings.iter().enumerate() {
        let level = i + 1;
        let ink = if level <= style.accent_levels {
            &accent
        } else {
            &body
        };
        let heading_font = spaced_font(
            h.family,
            h.size,
            h.bold,
            h.italic,
            ink,
            (heading_spacing != 0).then_some(heading_spacing),
        );
        let mut props = String::from("<w:keepNext/><w:keepLines/>");
        if level == 2 && style.section_rule > 0. {
            let rule = border("bottom", style.section_rule, 2, &color(style, Ink::Rule));
            props.push_str(&format!("<w:pBdr>{rule}</w:pBdr>"));
        }
        props.push_str(&spacing(h.before, h.after, h.line));
        // Keep the same typography without an outline level so Word's TOC
        // field will still skip this paragraph when refreshed.
        if blocks.iter().any(|b| {
            b.omit_from_contents && matches!(b.kind,markdown::BlockKind::Heading(n) if n==level)
        }) {
            paragraph(
                &mut out,
                &format!("LinjeNoToc{level}"),
                &format!("{product} {level} (no TOC)"),
                &props,
                &heading_font,
            );
        }
        props.push_str(&format!(r#"<w:outlineLvl w:val="{i}"/>"#));
        paragraph(
            &mut out,
            &format!("Heading{level}"),
            &format!("Heading {level}"),
            &props,
            &heading_font,
        );
    }
    front_matter(&mut out, style, width);
    let graphics = style.graphics;
    paragraph(
        &mut out,
        "Caption",
        "caption",
        &format!(
            r#"<w:keepLines/>{}<w:jc w:val="center"/>"#,
            spacing(0., gap, graphics.caption_line)
        ),
        &font(
            style.secondary,
            graphics.caption_size,
            false,
            graphics.caption_italic,
            &muted,
        ),
    );
    paragraph(
        &mut out,
        "LinjeMargin",
        &format!("{product} Margin"),
        &spacing(0., 0., style.margin_size + 3.),
        &font(
            style.metadata.unwrap_or(style.secondary),
            style.margin_size,
            false,
            false,
            &muted,
        ),
    );
    for (id, name) in [
        ("FootnoteText", "footnote text"),
        ("EndnoteText", "endnote text"),
    ] {
        let notes = style.notes;
        paragraph(
            &mut out,
            id,
            name,
            &spacing(0., notes.spacing, notes.line),
            &font(
                style.secondary,
                notes.size.min(size * 0.9),
                false,
                false,
                &body,
            ),
        );
    }
    for (index, id, name) in [
        (0, "LinjeTableHeader", "Table Header"),
        (1, "LinjeTableText", "Table Text"),
    ] {
        let table = style.table;
        let ink = color(style, style.table_inks(index).0);
        paragraph(
            &mut out,
            id,
            &format!("{product} {name}"),
            &spacing(0., 0., table.size * table.leading),
            &font(style.secondary, table.size, index == 0, false, &ink),
        );
    }
    let quote = style.quote;
    let mut props = rail(quote.rail, 6, &color(style, Ink::QuoteRail));
    props.push_str(&spacing(quote.gap, quote.gap, line * quote.scale));
    paragraph(
        &mut out,
        "Quote",
        "Quote",
        &props,
        &font(style.body, size * quote.scale, false, quote.italic, &muted),
    );
    for title in ["Note", "Tip", "Important", "Warning", "Caution"] {
        let mut props = rail(quote.rail.max(0.8), 5, &color(style, Ink::AlertRail(title)));
        if quote.alert_tint {
            props.push_str(&shading(&color(style, Ink::AlertFill(title))));
        }
        props.push_str(&spacing(quote.alert_padding, quote.alert_padding, line));
        paragraph(
            &mut out,
            &format!("Linje{title}"),
            &format!("{product} {title}"),
            &props,
            "",
        );
        let label = font(
            style.headings[0].family,
            style.table.size,
            true,
            false,
            &color(style, Ink::Alert(title)),
        );
        out.push_str(&format!(r#"<w:style w:type="character" w:styleId="Linje{title}Label"><w:name w:val="{product} {title} Label"/><w:rPr>{label}</w:rPr></w:style>"#));
    }
    let code = style.code;
    let mut props = rail(code.rail, 4, &color(style, Ink::Rule));
    props.push_str(&shading(&color(style, Ink::Code)));
    props.push_str(&spacing(code.y_pad, code.y_pad, code.line));
    paragraph(
        &mut out,
        "LinjeCode",
        &format!("{product} Code"),
        &props,
        &font(Family::Menlo, code.size, false, false, &body),
    );
    let mono = spaced_font(
        Family::Menlo,
        size * code.inline_scale,
        false,
        false,
        &body,
        (heading_spacing != 0 || body_spacing != 0).then_some(0),
    );
    out.push_str(&format!(r#"<w:style w:type="character" w:styleId="LinjeInlineCode"><w:name w:val="{product} Inline Code"/><w:rPr>{mono}</w:rPr></w:style></w:styles>"#));
    out
}

fn front_matter(out: &mut String, style: &'static Style, width: u32) {
    let cover = style.cover;
    let heading = style.headings[0];
    let heading_ink = if style.accent_levels > 0 {
        Ink::Accent
    } else {
        Ink::Body
    };
    let subtitle_ink = if style.muted_subtitle {
        Ink::Muted
    } else {
        Ink::Body
    };
    for (id, name, family, size, before, bold, ink) in [
        (
            "Title",
            "Title",
            heading.family,
            cover.title,
            0.,
            heading.bold,
            heading_ink,
        ),
        (
            "Subtitle",
            "Subtitle",
            style.body,
            cover.subtitle,
            cover.subtitle_gap,
            false,
            subtitle_ink,
        ),
        (
            "TitleDetails",
            "Title Details",
            style.metadata.unwrap_or(style.secondary),
            cover.details,
            cover.details_gap,
            false,
            Ink::Muted,
        ),
    ] {
        let align = if cover.centered { "center" } else { "left" };
        paragraph(
            out,
            id,
            name,
            &format!(
                r#"<w:keepLines/>{}<w:jc w:val="{align}"/>"#,
                spacing(before, 0., size + 6.)
            ),
            &font(family, size, bold, false, &color(style, ink)),
        );
    }
    let title_size = style.contents.label_size;
    paragraph(
        out,
        "TOCHeading",
        "TOC Heading",
        &format!("<w:keepNext/>{}", spacing(0., 10., title_size + 5.)),
        &font(
            heading.family,
            title_size,
            true,
            false,
            &color(style, heading_ink),
        ),
    );
    // Pages regenerates the field. Use consistent, compact metrics and put the
    // right tab just inside the text edge so long titles have room for numbers.
    let tab = width.saturating_sub(40);
    for level in 1..=6 {
        let indent = (level - 1) * 240.min(tab / 15);
        let props = format!(
            r#"<w:keepLines/><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="{tab}"/></w:tabs>{}<w:ind w:left="{indent}"/>"#,
            spacing(0., 5., 12.)
        );
        paragraph(
            out,
            &format!("TOC{level}"),
            &format!("toc {level}"),
            &props,
            &font(Family::Times, 10., false, false, &color(style, Ink::Body)),
        );
    }
}
