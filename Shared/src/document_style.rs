use crate::locale::pick as tr;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum DocumentStyle {
    #[default]
    #[serde(rename = "contemporary")]
    Contemporary,
    #[serde(rename = "signature")]
    Signature,
    #[serde(rename = "corporate")]
    Corporate,
    #[serde(rename = "editorial_v2")]
    Editorial,
    #[serde(rename = "literary")]
    Literary,
    #[serde(rename = "technical")]
    Technical,
    #[serde(rename = "journal")]
    Journal,
    #[serde(rename = "classic")]
    Classic,
    #[serde(rename = "modern")]
    Modern,
    #[serde(rename = "editorial")]
    LegacyEditorial,
    #[serde(rename = "hybrid")]
    Hybrid,
}

impl DocumentStyle {
    pub const ALL: [Self; 7] = [
        Self::Contemporary,
        Self::Signature,
        Self::Corporate,
        Self::Editorial,
        Self::Literary,
        Self::Technical,
        Self::Journal,
    ];

    pub(crate) fn pagination(self) -> ark_core::pagination::Weights {
        use ark_core::pagination::Weights;
        // Only negotiate soft breaks. Every style observes the same minimum
        // opening, caption, note and explicit page break constraints.
        match self {
            Self::Contemporary => Weights {
                gap: 1.05,
                continuation: 1.10,
                ending: 1.05,
            },
            Self::Corporate => Weights {
                gap: 1.08,
                continuation: 1.15,
                ending: 1.0,
            },
            Self::Editorial => Weights {
                gap: 1.15,
                continuation: 1.0,
                ending: 1.0,
            },
            Self::Literary => Weights {
                gap: 0.90,
                continuation: 1.12,
                ending: 1.10,
            },
            Self::Technical => Weights {
                gap: 1.06,
                continuation: 1.0,
                ending: 1.0,
            },
            Self::Journal => Weights {
                gap: 1.0,
                continuation: 1.08,
                ending: 1.05,
            },
            _ => Weights::default(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Contemporary => "Contemporary",
            Self::Signature => "Signature",
            Self::Corporate => "Corporate",
            Self::Editorial | Self::LegacyEditorial => "Editorial",
            Self::Literary => "Literary",
            Self::Technical => "Technical",
            Self::Journal => "Journal",
            Self::Classic => "Classic",
            Self::Modern => "Modern",
            Self::Hybrid => "Hybrid",
        }
    }

    /// Keep external templates in sync with the actual print colours.
    pub fn publication_fields(self) -> crate::mcp::fields::Fields {
        let c = Style::for_document(Some(self)).colors;
        let mut fields = crate::mcp::fields::Fields::new();
        fields.insert("project.style".into(), self.label().into());
        for (key, [r, g, b]) in [
            ("accent", c.accent),
            ("ink", c.body),
            ("muted", c.muted),
            ("rule", c.rule),
        ] {
            fields.insert(format!("project.{key}"), format!("#{r:02X}{g:02X}{b:02X}"));
        }
        fields
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Contemporary => tr(
                "Georgia text with ink-blue headings, sage table rows and warm accents for quotes and diagrams.",
                "Georgia med blekkblå overskrifter, salviegrønne tabellrader og varme toner i sitater og diagrammer.",
            ),
            Self::Signature => tr(
                "Timeless, balanced and refined. An elegant all-purpose style for articles, reports, letters and everyday writing.",
                "En balansert, klassisk stil for artikler, rapporter, brev og annen tekst.",
            ),
            Self::Corporate => tr(
                "Navy headings, fine rules and shaded table headers for business reports, policies and procedures.",
                "Mørkeblå overskrifter, tynne streker og tonede tabellhoder for rapporter, retningslinjer og prosedyrer.",
            ),
            Self::Editorial => tr(
                "Magazine-style pages with a wide opening headline and two flowing columns for features, essays and cultural writing.",
                "Bred hovedoverskrift og to spalter for magasinartikler, essays og kulturstoff.",
            ),
            Self::Literary => tr(
                "Quiet, intimate and crafted for sustained reading. Ideal for manuscripts, stories, journals and long-form prose.",
                "Rolig typografi for lengre tekster som manus, fortellinger og dagbøker.",
            ),
            Self::Technical => tr(
                "Compact, neutral pages with more room for code, tables, equations and diagrams in manuals and specifications.",
                "Kompakte sider med plass til kode, tabeller, formler og diagrammer i håndbøker og spesifikasjoner.",
            ),
            Self::Journal => tr(
                "Scholarly, composed and authoritative. Designed for research, academic writing, formal analyses and professional papers.",
                "Formell stil for forskning, akademiske tekster, analyser og fagartikler.",
            ),
            _ => tr(
                "Legacy style. Choose a new style to update this document’s typography.",
                "Eldre stil. Velg en ny stil for å oppdatere typografien.",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Family {
    Baskerville,
    Helvetica,
    Palatino,
    Times,
    Menlo,
    Georgia,
    Arial,
}

impl Family {
    pub fn font_names(self, bold: bool, italic: bool) -> [&'static str; 3] {
        let index = usize::from(bold) + 2 * usize::from(italic);
        let georgia = [
            "Georgia",
            "Georgia-Bold",
            "Georgia-Italic",
            "Georgia-BoldItalic",
        ][index];
        let arial = [
            "ArialMT",
            "Arial-BoldMT",
            "Arial-ItalicMT",
            "Arial-BoldItalicMT",
        ][index];
        let times = [
            "TimesNewRomanPSMT",
            "TimesNewRomanPS-BoldMT",
            "TimesNewRomanPS-ItalicMT",
            "TimesNewRomanPS-BoldItalicMT",
        ][index];
        #[cfg(target_os = "macos")]
        {
            let helvetica = [
                "HelveticaNeue",
                "HelveticaNeue-Bold",
                "HelveticaNeue-Italic",
                "HelveticaNeue-BoldItalic",
            ][index];
            let palatino = [
                "Palatino-Roman",
                "Palatino-Bold",
                "Palatino-Italic",
                "Palatino-BoldItalic",
            ][index];
            let baskerville = [
                "Baskerville",
                "Baskerville-SemiBold",
                "Baskerville-Italic",
                "Baskerville-SemiBoldItalic",
            ][index];
            match self {
                Self::Baskerville => [baskerville, georgia, times],
                Self::Helvetica => [helvetica, arial, "Helvetica"],
                Self::Palatino => [palatino, georgia, times],
                Self::Times => [times, georgia, "Times-Roman"],
                Self::Menlo => ["Menlo-Regular", "Monaco", "Courier"],
                Self::Georgia => [georgia, times, "Times-Roman"],
                Self::Arial => [arial, helvetica, "Helvetica"],
            }
        }
        #[cfg(windows)]
        {
            let palatino = [
                "PalatinoLinotype-Roman",
                "PalatinoLinotype-Bold",
                "PalatinoLinotype-Italic",
                "PalatinoLinotype-BoldItalic",
            ][index];
            match self {
                Self::Baskerville => [georgia, times, arial],
                Self::Helvetica => [arial, georgia, times],
                Self::Palatino => [palatino, georgia, times],
                Self::Times => [times, georgia, "Times-Roman"],
                Self::Menlo => ["Consolas", "CourierNewPSMT", "Menlo-Regular"],
                Self::Georgia => [georgia, times, "Times-Roman"],
                Self::Arial => [arial, georgia, times],
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Measures {
    pub top: f64,
    pub bottom: f64,
    pub sides: f64,
    pub size: f64,
    pub leading: f64,
    pub gap: f64,
    pub prose_width: f64,
    pub first_indent: f64,
}

#[derive(Clone, Copy)]
pub struct Heading {
    pub family: Family,
    pub size: f64,
    pub line: f64,
    pub before: f64,
    pub after: f64,
    pub bold: bool,
    pub italic: bool,
}

const fn heading(
    family: Family,
    size: f64,
    line: f64,
    before: f64,
    after: f64,
    bold: bool,
    italic: bool,
) -> Heading {
    Heading {
        family,
        size,
        line,
        before,
        after,
        bold,
        italic,
    }
}

#[derive(Clone, Copy)]
pub enum TableShading {
    None,
    Header,
    Alternating,
}

#[derive(Clone, Copy)]
pub struct Table {
    pub size: f64,
    pub leading: f64,
    pub x_pad: f64,
    pub y_pad: f64,
    pub top_rule: f64,
    pub row_rule: f64,
    pub head_rule: f64,
    pub shading: TableShading,
    pub numeric: bool,
}

#[derive(Clone, Copy)]
pub struct Code {
    pub size: f64,
    pub line: f64,
    pub x_pad: f64,
    pub y_pad: f64,
    pub rail: f64,
    pub inline_scale: f64,
    pub color_strength: f64,
}

#[derive(Clone, Copy)]
pub struct Notes {
    pub size: f64,
    pub line: f64,
    pub gap: f64,
    pub spacing: f64,
    pub rule_width: f64,
    pub hang: bool,
}

#[derive(Clone, Copy)]
pub struct Cover {
    pub title: f64,
    pub subtitle: f64,
    pub details: f64,
    pub subtitle_gap: f64,
    pub details_gap: f64,
    pub centered: bool,
    pub height_fraction: f64,
}

#[derive(Clone, Copy)]
pub struct Contents {
    pub label_size: f64,
    pub tracking: f64,
    pub size: f64,
    pub line: f64,
    pub indent: f64,
    pub gap: f64,
}

#[derive(Clone, Copy)]
pub struct BlockSpacing {
    pub table: f64,
    pub code: f64,
    pub formula: f64,
    pub diagram: f64,
    pub alert: f64,
}

#[derive(Clone, Copy)]
pub struct Quote {
    pub indent: f64,
    pub gap: f64,
    pub rail: f64,
    pub italic: bool,
    pub scale: f64,
    pub alert_tint: bool,
    pub alert_radius: f64,
    pub alert_padding: f64,
    pub alert_strength: f64,
}

#[derive(Clone, Copy)]
pub struct Graphics {
    pub caption_size: f64,
    pub caption_line: f64,
    pub caption_italic: bool,
    pub diagram_size: f64,
    pub diagram_rule: f64,
    pub diagram_height: f64,
    pub flow_scale: f64,
    pub formula_scale: f64,
}

#[derive(Clone, Copy)]
pub struct Colors {
    pub body: [u8; 3],
    pub muted: [u8; 3],
    pub rule: [u8; 3],
    pub accent: [u8; 3],
    pub code: [u8; 3],
}

#[derive(Clone, Copy)]
pub struct Accents {
    pub sage: [u8; 3],
    pub ochre: [u8; 3],
    pub clay: [u8; 3],
}

#[derive(Clone, Copy)]
pub struct Style {
    pub accents: Option<Accents>,
    pub diagram_radius: f64,
    pub body: Family,
    pub secondary: Family,
    pub two_columns: bool,
    pub measures: Measures,
    pub headings: [Heading; 6],
    pub accent_levels: usize,
    pub metadata: Option<Family>,
    pub muted_subtitle: bool,
    pub quote_after: f64,
    pub list_indent: f64,
    pub list_gap: f64,
    pub rule_width: f64,
    pub rule_space: f64,
    pub rule_weight: f64,
    pub section_rule: f64,
    pub heading_numbers_in_margin: bool,
    pub number_size: f64,
    pub margin_size: f64,
    pub table: Table,
    pub code: Code,
    pub notes: Notes,
    pub cover: Cover,
    pub contents: Contents,
    pub blocks: BlockSpacing,
    pub quote: Quote,
    pub graphics: Graphics,
    pub colors: Colors,
    pub legacy: bool,
}

use Family::{Baskerville as B, Georgia as G, Helvetica as H, Palatino as P, Times as T};

const SIGNATURE: Style = Style {
    accents: None,
    diagram_radius: 0.,
    accent_levels: 0,
    metadata: None,
    muted_subtitle: false,
    quote_after: 0.0,
    body: B,
    secondary: B,
    two_columns: false,
    measures: Measures {
        top: 77.0,
        bottom: 76.0,
        sides: 77.0,
        size: 11.5,
        leading: 145.0,
        gap: 6.5,
        prose_width: 465.0,
        first_indent: 0.0,
    },
    headings: [
        heading(B, 28.0, 33.0, 25.0, 9.0, false, false),
        heading(B, 21.0, 26.0, 20.0, 7.0, false, false),
        heading(B, 16.0, 21.0, 16.0, 5.5, false, true),
        heading(B, 13.5, 18.0, 13.0, 4.0, true, false),
        heading(B, 12.0, 16.5, 11.0, 3.5, true, false),
        heading(B, 11.5, 16.0, 10.0, 3.0, true, true),
    ],
    list_indent: 16.0,
    list_gap: 2.0,
    rule_width: 44.0,
    rule_space: 25.0,
    rule_weight: 0.45,
    section_rule: 0.0,
    heading_numbers_in_margin: true,
    number_size: 9.0,
    margin_size: 9.0,
    table: Table {
        size: 10.6,
        leading: 1.35,
        x_pad: 8.5,
        y_pad: 4.0,
        top_rule: 0.6,
        row_rule: 0.30,
        head_rule: 0.5,
        shading: TableShading::None,
        numeric: true,
    },
    code: Code {
        size: 9.1,
        line: 13.4,
        x_pad: 9.0,
        y_pad: 5.5,
        rail: 0.5,
        inline_scale: 0.88,
        color_strength: 0.50,
    },
    notes: Notes {
        size: 9.1,
        line: 12.4,
        gap: 15.0,
        spacing: 2.5,
        rule_width: 77.0,
        hang: true,
    },
    cover: Cover {
        title: 39.0,
        subtitle: 19.0,
        details: 11.0,
        subtitle_gap: 13.0,
        details_gap: 27.0,
        centered: true,
        height_fraction: 0.34,
    },
    contents: Contents {
        label_size: 9.5,
        tracking: 1.12,
        size: 11.5,
        line: 16.5,
        indent: 14.0,
        gap: 2.0,
    },
    blocks: BlockSpacing {
        table: 12.0,
        code: 11.0,
        formula: 11.0,
        diagram: 6.0,
        alert: 10.0,
    },
    quote: Quote {
        indent: 19.0,
        gap: 2.0,
        rail: 0.45,
        italic: true,
        scale: 1.02,
        alert_tint: false,
        alert_radius: 0.0,
        alert_padding: 6.0,
        alert_strength: 0.69,
    },
    graphics: Graphics {
        caption_size: 9.3,
        caption_line: 13.0,
        caption_italic: true,
        diagram_size: 11.5,
        diagram_rule: 0.65,
        diagram_height: 0.78,
        flow_scale: 0.94,
        formula_scale: 1.17,
    },
    colors: Colors {
        body: [34, 31, 28],
        muted: [79, 73, 67],
        rule: [187, 178, 166],
        accent: [96, 73, 53],
        code: [246, 244, 241],
    },
    legacy: false,
};

const CONTEMPORARY: Style = Style {
    accents: Some(Accents {
        sage: [48, 115, 88],
        ochre: [199, 132, 32],
        clay: [180, 87, 57],
    }),
    diagram_radius: 4.,
    body: G,
    secondary: G,
    metadata: Some(Family::Arial),
    accent_levels: 1,
    muted_subtitle: true,
    quote_after: 6.0,
    measures: Measures {
        top: 71.0,
        bottom: 71.0,
        sides: 71.0,
        size: 11.0,
        leading: 150.0,
        gap: 7.5,
        prose_width: 472.0,
        first_indent: 0.0,
    },
    headings: [
        heading(G, 19.0, 25.0, 25.0, 9.0, true, false),
        heading(G, 14.0, 19.0, 19.0, 7.0, true, false),
        heading(G, 11.5, 16.5, 15.0, 5.0, true, false),
        heading(G, 11.0, 16.0, 13.0, 4.0, true, true),
        heading(G, 10.5, 15.0, 12.0, 4.0, true, false),
        heading(G, 10.5, 15.0, 11.0, 3.5, false, true),
    ],
    list_indent: 17.0,
    list_gap: 3.0,
    rule_width: 0.0,
    rule_space: 24.0,
    rule_weight: 0.5,
    heading_numbers_in_margin: false,
    number_size: 8.5,
    margin_size: 8.5,
    table: Table {
        size: 10.0,
        leading: 1.4,
        x_pad: 8.5,
        y_pad: 5.0,
        top_rule: 0.7,
        row_rule: 0.3,
        head_rule: 0.45,
        shading: TableShading::Alternating,
        numeric: true,
    },
    code: Code {
        size: 9.0,
        line: 13.5,
        x_pad: 10.0,
        y_pad: 7.0,
        rail: 0.6,
        inline_scale: 0.89,
        color_strength: 0.65,
    },
    notes: Notes {
        size: 9.0,
        line: 12.5,
        gap: 16.0,
        spacing: 3.0,
        rule_width: 84.0,
        hang: true,
    },
    cover: Cover {
        title: 28.0,
        subtitle: 13.0,
        details: 8.5,
        subtitle_gap: 10.0,
        details_gap: 23.0,
        centered: false,
        height_fraction: 0.34,
    },
    contents: Contents {
        label_size: 9.0,
        tracking: 0.85,
        size: 11.0,
        line: 16.0,
        indent: 15.0,
        gap: 2.5,
    },
    blocks: BlockSpacing {
        table: 17.0,
        code: 13.0,
        formula: 11.0,
        diagram: 10.0,
        alert: 15.0,
    },
    quote: Quote {
        indent: 20.0,
        gap: 6.0,
        rail: 1.0,
        italic: true,
        scale: 1.0,
        alert_tint: true,
        alert_radius: 4.0,
        alert_padding: 10.0,
        alert_strength: 0.82,
    },
    graphics: Graphics {
        caption_size: 9.0,
        caption_line: 12.5,
        caption_italic: false,
        diagram_size: 10.5,
        diagram_rule: 0.65,
        diagram_height: 0.78,
        flow_scale: 1.0,
        formula_scale: 1.15,
    },
    colors: Colors {
        body: [42, 42, 40],
        muted: [92, 90, 85],
        rule: [181, 182, 173],
        accent: [38, 77, 104],
        code: [244, 241, 235],
    },
    ..SIGNATURE
};

const CORPORATE: Style = Style {
    body: H,
    secondary: H,
    accent_levels: 6,
    measures: Measures {
        top: 64.0,
        bottom: 64.0,
        sides: 64.0,
        size: 11.0,
        leading: 149.0,
        gap: 8.0,
        prose_width: 484.0,
        first_indent: 0.0,
    },
    headings: [
        heading(H, 23.0, 29.0, 24.0, 10.0, false, false),
        heading(H, 15.5, 21.0, 21.0, 9.0, false, false),
        heading(H, 12.0, 16.5, 16.0, 5.0, true, false),
        heading(H, 11.0, 15.0, 12.0, 4.0, true, false),
        heading(H, 10.5, 14.2, 10.0, 3.5, true, true),
        heading(H, 10.5, 14.0, 9.0, 3.0, false, true),
    ],
    list_indent: 16.5,
    list_gap: 2.5,
    rule_width: 0.0,
    rule_space: 22.0,
    rule_weight: 0.55,
    section_rule: 0.4,
    heading_numbers_in_margin: false,
    number_size: 8.5,
    margin_size: 8.2,
    table: Table {
        size: 9.8,
        leading: 1.40,
        x_pad: 9.0,
        y_pad: 5.3,
        top_rule: 1.0,
        row_rule: 0.30,
        head_rule: 0.50,
        shading: TableShading::Header,
        numeric: true,
    },
    code: Code {
        size: 8.8,
        line: 13.0,
        x_pad: 8.0,
        y_pad: 5.0,
        rail: 0.5,
        inline_scale: 0.92,
        color_strength: 0.33,
    },
    notes: Notes {
        size: 8.5,
        line: 11.7,
        gap: 14.0,
        spacing: 2.5,
        rule_width: 86.0,
        hang: true,
    },
    cover: Cover {
        title: 31.0,
        subtitle: 15.0,
        details: 10.5,
        subtitle_gap: 12.0,
        details_gap: 25.0,
        centered: false,
        height_fraction: 0.35,
    },
    contents: Contents {
        label_size: 9.0,
        tracking: 0.85,
        size: 10.75,
        line: 15.5,
        indent: 15.0,
        gap: 1.7,
    },
    blocks: BlockSpacing {
        table: 14.0,
        code: 11.0,
        formula: 9.0,
        diagram: 8.0,
        alert: 12.0,
    },
    quote: Quote {
        indent: 17.0,
        gap: 2.0,
        rail: 0.55,
        italic: false,
        scale: 1.0,
        alert_tint: true,
        alert_radius: 2.0,
        alert_padding: 9.0,
        alert_strength: 0.87,
    },
    graphics: Graphics {
        caption_size: 8.7,
        caption_line: 12.0,
        caption_italic: false,
        diagram_size: 10.8,
        diagram_rule: 0.75,
        diagram_height: 0.78,
        flow_scale: 1.0,
        formula_scale: 1.17,
    },
    colors: Colors {
        body: [31, 36, 42],
        muted: [78, 92, 105],
        rule: [166, 184, 199],
        accent: [19, 53, 82],
        code: [229, 237, 244],
    },
    ..SIGNATURE
};

const EDITORIAL: Style = Style {
    secondary: H,
    two_columns: true,
    measures: Measures {
        top: 83.0,
        bottom: 78.0,
        sides: 80.0,
        size: 11.5,
        leading: 150.0,
        gap: 8.0,
        prose_width: 430.0,
        first_indent: 0.0,
    },
    headings: [
        heading(B, 37.0, 40.0, 31.0, 13.0, false, false),
        heading(B, 25.0, 30.0, 24.0, 8.0, false, true),
        heading(B, 17.5, 22.0, 20.0, 6.0, true, false),
        heading(H, 12.5, 17.0, 16.0, 4.5, true, false),
        heading(H, 11.25, 15.0, 13.0, 4.0, true, false),
        heading(H, 10.5, 14.0, 11.0, 3.5, false, true),
    ],
    list_indent: 16.0,
    list_gap: 3.0,
    rule_width: 62.0,
    rule_space: 34.0,
    rule_weight: 0.45,
    number_size: 8.8,
    margin_size: 8.3,
    table: Table {
        size: 9.6,
        leading: 1.38,
        x_pad: 7.0,
        y_pad: 5.1,
        top_rule: 0.55,
        row_rule: 0.25,
        head_rule: 0.4,
        shading: TableShading::None,
        numeric: true,
    },
    code: Code {
        size: 9.0,
        line: 14.0,
        x_pad: 11.0,
        y_pad: 6.0,
        rail: 0.4,
        inline_scale: 0.86,
        color_strength: 0.45,
    },
    notes: Notes {
        size: 9.0,
        line: 12.4,
        gap: 16.0,
        spacing: 3.0,
        rule_width: 63.0,
        hang: true,
    },
    cover: Cover {
        title: 47.0,
        subtitle: 23.0,
        details: 10.0,
        subtitle_gap: 15.0,
        details_gap: 30.0,
        centered: false,
        height_fraction: 0.36,
    },
    contents: Contents {
        label_size: 9.0,
        tracking: 1.35,
        size: 10.9,
        line: 15.0,
        indent: 13.0,
        gap: 1.3,
    },
    blocks: BlockSpacing {
        table: 11.0,
        code: 11.0,
        formula: 8.0,
        diagram: 6.0,
        alert: 11.0,
    },
    quote: Quote {
        indent: 26.0,
        gap: 5.0,
        rail: 0.7,
        italic: true,
        scale: 1.13,
        alert_tint: false,
        alert_radius: 0.0,
        alert_padding: 6.0,
        alert_strength: 0.72,
    },
    graphics: Graphics {
        caption_size: 8.5,
        caption_line: 12.0,
        caption_italic: false,
        diagram_size: 10.8,
        diagram_rule: 0.6,
        diagram_height: 0.76,
        flow_scale: 1.0,
        formula_scale: 1.18,
    },
    colors: Colors {
        body: [39, 32, 29],
        muted: [103, 86, 77],
        rule: [194, 174, 160],
        accent: [120, 83, 65],
        code: [247, 243, 240],
    },
    ..SIGNATURE
};

const LITERARY: Style = Style {
    body: P,
    secondary: P,
    measures: Measures {
        top: 86.0,
        bottom: 88.0,
        sides: 91.0,
        size: 12.0,
        leading: 154.0,
        gap: 1.0,
        prose_width: 414.0,
        first_indent: 16.0,
    },
    headings: [
        heading(P, 24.0, 30.0, 29.0, 12.0, false, false),
        heading(P, 18.0, 24.0, 23.0, 8.0, false, false),
        heading(P, 15.0, 20.0, 18.0, 6.0, false, true),
        heading(P, 13.0, 18.0, 15.0, 5.0, true, false),
        heading(P, 12.0, 17.0, 13.0, 4.0, true, false),
        heading(P, 12.0, 17.0, 11.0, 3.5, false, true),
    ],
    list_indent: 16.0,
    list_gap: 2.0,
    rule_width: 31.0,
    rule_space: 27.0,
    rule_weight: 0.45,
    number_size: 8.7,
    margin_size: 9.3,
    table: Table {
        size: 10.4,
        leading: 1.37,
        x_pad: 5.5,
        y_pad: 4.5,
        top_rule: 0.5,
        row_rule: 0.25,
        head_rule: 0.4,
        shading: TableShading::None,
        numeric: true,
    },
    code: Code {
        size: 8.9,
        line: 13.5,
        x_pad: 10.0,
        y_pad: 5.5,
        rail: 0.4,
        inline_scale: 0.87,
        color_strength: 0.28,
    },
    notes: Notes {
        size: 9.0,
        line: 12.7,
        gap: 16.0,
        spacing: 2.0,
        rule_width: 62.0,
        hang: true,
    },
    cover: Cover {
        title: 34.0,
        subtitle: 18.0,
        details: 11.0,
        subtitle_gap: 17.0,
        details_gap: 29.0,
        centered: true,
        height_fraction: 0.37,
    },
    contents: Contents {
        label_size: 9.5,
        tracking: 0.95,
        size: 10.8,
        line: 14.8,
        indent: 13.0,
        gap: 1.1,
    },
    blocks: BlockSpacing {
        table: 8.0,
        code: 8.0,
        formula: 5.0,
        diagram: 4.0,
        alert: 8.0,
    },
    quote: Quote {
        indent: 22.0,
        gap: 3.0,
        rail: 0.0,
        italic: false,
        scale: 0.97,
        alert_tint: false,
        alert_radius: 0.0,
        alert_padding: 5.0,
        alert_strength: 0.55,
    },
    graphics: Graphics {
        caption_size: 9.5,
        caption_line: 13.0,
        caption_italic: true,
        diagram_size: 11.1,
        diagram_rule: 0.6,
        diagram_height: 0.74,
        flow_scale: 0.94,
        formula_scale: 1.14,
    },
    colors: Colors {
        body: [39, 34, 30],
        muted: [98, 86, 77],
        rule: [193, 178, 164],
        accent: [101, 79, 64],
        code: [246, 243, 238],
    },
    ..SIGNATURE
};

const TECHNICAL: Style = Style {
    measures: Measures {
        top: 58.0,
        bottom: 58.0,
        sides: 54.0,
        size: 10.25,
        leading: 134.0,
        gap: 4.8,
        prose_width: 500.0,
        first_indent: 0.0,
    },
    headings: [
        heading(H, 22.0, 27.0, 18.0, 6.0, true, false),
        heading(H, 15.5, 19.2, 14.0, 4.5, true, false),
        heading(H, 12.5, 16.0, 11.0, 3.8, true, false),
        heading(H, 11.0, 14.0, 11.0, 3.5, true, false),
        heading(H, 10.25, 13.6, 9.0, 3.0, true, false),
        heading(H, 10.0, 13.5, 8.0, 2.5, true, true),
    ],
    list_indent: 15.0,
    list_gap: 1.7,
    rule_width: 0.0,
    rule_space: 19.0,
    rule_weight: 0.45,
    section_rule: 0.0,
    number_size: 8.4,
    margin_size: 8.0,
    table: Table {
        size: 9.3,
        leading: 1.29,
        x_pad: 5.0,
        y_pad: 2.8,
        top_rule: 0.55,
        row_rule: 0.35,
        head_rule: 0.5,
        shading: TableShading::Header,
        numeric: true,
    },
    code: Code {
        size: 9.25,
        line: 12.8,
        x_pad: 8.0,
        y_pad: 5.5,
        rail: 0.85,
        inline_scale: 0.94,
        color_strength: 0.90,
    },
    notes: Notes {
        size: 8.2,
        line: 11.2,
        gap: 13.0,
        spacing: 2.0,
        rule_width: 71.0,
        hang: true,
    },
    cover: Cover {
        title: 31.0,
        subtitle: 15.0,
        details: 10.0,
        subtitle_gap: 11.0,
        details_gap: 22.0,
        centered: false,
        height_fraction: 0.32,
    },
    contents: Contents {
        label_size: 8.8,
        tracking: 0.75,
        size: 10.25,
        line: 14.5,
        indent: 13.0,
        gap: 1.4,
    },
    blocks: BlockSpacing {
        table: 8.0,
        code: 8.0,
        formula: 6.0,
        diagram: 5.0,
        alert: 8.0,
    },
    quote: Quote {
        indent: 16.0,
        gap: 2.0,
        rail: 0.55,
        italic: false,
        scale: 1.0,
        alert_tint: true,
        alert_radius: 0.0,
        alert_padding: 7.0,
        alert_strength: 1.0,
    },
    graphics: Graphics {
        caption_size: 8.5,
        caption_line: 11.6,
        caption_italic: false,
        diagram_size: 11.0,
        diagram_rule: 0.8,
        diagram_height: 0.82,
        flow_scale: 0.91,
        formula_scale: 1.24,
    },
    colors: Colors {
        body: [32, 33, 34],
        muted: [80, 83, 85],
        rule: [172, 176, 179],
        accent: [58, 65, 71],
        code: [237, 239, 240],
    },
    body: H,
    secondary: H,
    heading_numbers_in_margin: false,
    ..SIGNATURE
};

const JOURNAL: Style = Style {
    body: T,
    secondary: T,
    measures: Measures {
        top: 71.0,
        bottom: 72.0,
        sides: 71.0,
        size: 11.0,
        leading: 140.0,
        gap: 3.5,
        prose_width: 454.0,
        first_indent: 12.0,
    },
    headings: [
        heading(T, 23.5, 28.0, 22.0, 8.0, true, false),
        heading(T, 16.0, 20.0, 17.0, 5.5, true, false),
        heading(T, 13.0, 17.0, 14.0, 4.5, true, false),
        heading(T, 11.75, 15.5, 12.0, 4.0, true, true),
        heading(T, 11.0, 14.5, 10.0, 3.5, true, false),
        heading(T, 11.0, 14.5, 8.5, 3.0, false, true),
    ],
    list_indent: 15.0,
    list_gap: 1.7,
    rule_width: 52.0,
    rule_space: 22.0,
    rule_weight: 0.45,
    heading_numbers_in_margin: false,
    number_size: 8.7,
    margin_size: 8.8,
    table: Table {
        size: 10.0,
        leading: 1.33,
        x_pad: 6.0,
        y_pad: 3.3,
        top_rule: 0.65,
        row_rule: 0.24,
        head_rule: 0.55,
        shading: TableShading::None,
        numeric: true,
    },
    code: Code {
        size: 8.7,
        line: 12.75,
        x_pad: 8.5,
        y_pad: 4.8,
        rail: 0.4,
        inline_scale: 0.87,
        color_strength: 0.0,
    },
    notes: Notes {
        size: 9.0,
        line: 11.75,
        gap: 14.5,
        spacing: 2.0,
        rule_width: 107.0,
        hang: true,
    },
    cover: Cover {
        title: 33.0,
        subtitle: 17.0,
        details: 10.5,
        subtitle_gap: 12.0,
        details_gap: 24.0,
        centered: true,
        height_fraction: 0.33,
    },
    contents: Contents {
        label_size: 9.1,
        tracking: 0.95,
        size: 11.0,
        line: 15.5,
        indent: 13.0,
        gap: 1.4,
    },
    blocks: BlockSpacing {
        table: 10.0,
        code: 9.0,
        formula: 5.0,
        diagram: 5.0,
        alert: 8.0,
    },
    quote: Quote {
        indent: 19.0,
        gap: 2.5,
        rail: 0.35,
        italic: false,
        scale: 0.96,
        alert_tint: false,
        alert_radius: 0.0,
        alert_padding: 5.0,
        alert_strength: 0.43,
    },
    graphics: Graphics {
        caption_size: 9.0,
        caption_line: 12.3,
        caption_italic: false,
        diagram_size: 11.3,
        diagram_rule: 0.65,
        diagram_height: 0.79,
        flow_scale: 1.0,
        formula_scale: 1.22,
    },
    colors: Colors {
        body: [28; 3],
        muted: [62; 3],
        rule: [170; 3],
        accent: [49; 3],
        code: [244; 3],
    },
    ..SIGNATURE
};

const fn legacy(
    body: Family,
    heading_family: Family,
    secondary: Family,
    scale: f64,
    gap: f64,
    bold: bool,
) -> Style {
    let mut headings = [
        heading(heading_family, 30.0, 36.0, 23.0, 6.0, bold, false),
        heading(heading_family, 24.0, 29.0, 18.0, 6.0, bold, false),
        heading(heading_family, 18.0, 23.0, 14.0, 6.0, false, true),
        heading(heading_family, 15.0, 20.0, 12.0, 6.0, true, false),
        heading(heading_family, 13.5, 18.0, 10.0, 6.0, true, false),
        heading(heading_family, 12.0, 17.0, 8.0, 6.0, true, true),
    ];
    let mut index = 0;
    while index < headings.len() {
        headings[index].size *= scale;
        headings[index].line *= scale;
        headings[index].before *= gap;
        index += 1;
    }
    Style {
        body,
        secondary,
        headings,
        legacy: true,
        // Old files with no saved measurements always used Classic's page geometry.
        measures: Measures {
            top: 79.0,
            bottom: 75.0,
            sides: 83.0,
            size: 13.0,
            leading: 150.0,
            gap: 11.0,
            prose_width: f64::INFINITY,
            first_indent: 0.0,
        },
        list_indent: 17.0,
        list_gap: 3.0,
        rule_width: 36.0,
        rule_space: 30.0,
        rule_weight: 0.55,
        table: Table {
            size: 10.2,
            leading: 1.33,
            x_pad: 6.0,
            y_pad: 4.0,
            top_rule: 0.65,
            row_rule: 0.45,
            head_rule: 0.45,
            shading: TableShading::None,
            numeric: false,
        },
        code: Code {
            size: 9.75,
            line: 15.0,
            x_pad: 9.0,
            y_pad: 6.0,
            rail: 0.6,
            inline_scale: 0.91,
            color_strength: 1.0,
        },
        notes: Notes {
            size: 9.0,
            line: 12.0,
            gap: 15.0,
            spacing: 3.0,
            rule_width: 95.0,
            hang: false,
        },
        cover: Cover {
            title: 40.0,
            subtitle: 22.0,
            details: 12.0,
            subtitle_gap: 14.0,
            details_gap: 29.0,
            centered: true,
            height_fraction: 1.0 / 3.0,
        },
        contents: Contents {
            label_size: 9.5,
            tracking: 1.25,
            size: 12.5,
            line: 18.0,
            indent: 15.0,
            gap: 2.0,
        },
        quote: Quote {
            indent: 18.0,
            gap: 3.0,
            rail: 0.7,
            italic: true,
            scale: 1.0,
            alert_tint: false,
            alert_radius: 0.0,
            alert_padding: 0.0,
            alert_strength: 0.0,
        },
        graphics: Graphics {
            caption_size: 9.5,
            caption_line: 13.0,
            caption_italic: false,
            diagram_size: 11.5,
            diagram_rule: 0.8,
            diagram_height: 0.78,
            flow_scale: 1.0,
            formula_scale: 1.18,
        },
        colors: Colors {
            body: [35, 32, 29],
            muted: [101, 94, 87],
            rule: [205, 198, 188],
            accent: [126, 102, 76],
            code: [246, 244, 240],
        },
        ..SIGNATURE
    }
}

const CLASSIC: Style = legacy(B, B, B, 1.0, 1.0, false);
const OLD_EDITORIAL: Style = legacy(B, H, B, 1.04, 1.10, true);
const MODERN: Style = legacy(H, H, H, 0.92, 0.83, true);
const HYBRID: Style = legacy(H, B, H, 0.98, 0.98, false);
const UNSTYLED: Style = legacy(B, B, H, 1.0, 1.0, false);

impl Style {
    pub fn for_document(id: Option<DocumentStyle>) -> &'static Self {
        use DocumentStyle::*;
        match id {
            Some(Contemporary) => &CONTEMPORARY,
            Some(Signature) => &SIGNATURE,
            Some(Corporate) => &CORPORATE,
            Some(Editorial) => &EDITORIAL,
            Some(Literary) => &LITERARY,
            Some(Technical) => &TECHNICAL,
            Some(Journal) => &JOURNAL,
            Some(Classic) => &CLASSIC,
            Some(LegacyEditorial) => &OLD_EDITORIAL,
            Some(Modern) => &MODERN,
            Some(Hybrid) => &HYBRID,
            None => &UNSTYLED,
        }
    }
}

impl Code {
    pub fn token_color(self, token: crate::syntax::Token, dark: bool) -> Option<[u8; 3]> {
        use crate::syntax::Token;
        let color = match (token, dark) {
            (Token::Keyword, false) => [89, 74, 117],
            (Token::String, false) => [65, 92, 73],
            (Token::Comment, false) => [71, 78, 86],
            (Token::Number, false) => [113, 77, 57],
            (Token::Keyword, true) => [205, 187, 227],
            (Token::String, true) => [177, 204, 181],
            (Token::Comment, true) => [187, 195, 203],
            (Token::Number, true) => [220, 189, 169],
            (Token::Plain, _) => return None,
        };
        let neutral = if dark { 212.0 } else { 58.0 };
        Some(color.map(|channel| {
            (neutral + (f64::from(channel) - neutral) * self.color_strength).round() as u8
        }))
    }
}
