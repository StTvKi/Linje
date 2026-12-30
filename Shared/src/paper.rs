mod blocks;
mod breaks;
mod diagram;
pub mod directory;
mod fine;
#[cfg(any(windows, test))]
mod font_engine;
mod formula;
mod inspection;
mod notes;
#[cfg(windows)]
#[path = "paper/windows_outline.rs"]
mod outline;
#[cfg(target_os = "macos")]
mod outline;
mod prose;
mod tables;

pub use notes::roman as endnote_number;
pub use outline::install as install_bookmarks;
pub use prose::PreviewLayout;

/// A heading in reading order. Page indices start at zero and coordinates
/// are measured in points from the upper left of the finished page.
pub struct Bookmark {
    pub title: String,
    pub level: usize,
    pub page: usize,
    pub x: f64,
    pub y: f64,
}

use ark_core::pagination::{Groups, Space};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    ops::Range,
    rc::Rc,
};
#[cfg(target_os = "macos")]
use std::{ffi::c_void, ptr::null};

#[cfg(target_os = "macos")]
use ::core_graphics::{
    color::CGColor,
    color_space::CGColorSpace,
    context::CGContext,
    geometry::{CGPoint, CGRect, CGSize},
    image::CGImage,
};
#[cfg(target_os = "macos")]
use core_foundation::{
    array::{CFArray, CFArrayRef},
    attributed_string::{CFAttributedStringSetAttributes, CFMutableAttributedString},
    base::{CFRange, CFRelease, CFRetain, CFType, TCFType},
    boolean::CFBoolean,
    data::CFData,
    dictionary::{CFDictionary, CFDictionaryContainsKey, CFDictionaryRef},
    number::CFNumber,
    string::{CFString, CFStringRef},
    url::{CFURL, CFURLCreateWithString, CFURLRef},
};
use eframe::egui::{Color32, ColorImage};
#[cfg(target_os = "macos")]
use foreign_types::ForeignType;
#[cfg(target_os = "macos")]
mod core_text;
#[cfg(target_os = "macos")]
mod quartz;
#[cfg(target_os = "macos")]
pub use quartz::QuartzTags;
#[cfg(target_os = "macos")]
use quartz::begin_pdf_alt;
#[cfg(target_os = "macos")]
use quartz::graphic_preview;
#[cfg(windows)]
mod drawing;
#[cfg(windows)]
mod shaping;
#[cfg(windows)]
use crate::assets::Bitmap as CGImage;
use crate::{
    assets::RemoteImages,
    document::{Document, FieldPosition, MarginFields, Settings},
    document_style::{Family, Style},
    markdown::{Block, BlockKind, ImageSource, Span},
};
#[cfg(windows)]
use drawing::Canvas;
#[cfg(windows)]
use drawing::graphic_preview;

enum PreviewGraphic {
    Diagram(diagram::Diagram),
    Formula(Rc<formula::Graphic>),
}

/// Notebook charts already have a scene and no Mermaid source.
pub(crate) fn diagram_preview(
    settings: &Settings,
    dark: bool,
    scene: std::sync::Arc<crate::mermaid::Scene>,
) -> Result<ColorImage, String> {
    let style = settings.style();
    let mut typesetter = Typesetter {
        style,
        ..Default::default()
    };
    let diagram = diagram::Diagram::prepare(
        scene,
        &mut typesetter,
        style.secondary.regular(),
        style.graphics.diagram_size,
    );
    graphic_preview(settings, dark, PreviewGraphic::Diagram(diagram))
}

pub fn editor_preview(
    settings: &Settings,
    dark: bool,
    kind: crate::markdown::Element,
    source: &str,
) -> Result<ColorImage, String> {
    use crate::locale::{pick as tr, tr_format};
    use crate::markdown::Element;
    if kind == Element::Diagram {
        let scene = crate::mermaid::cached(source)
            .map_err(|e| tr_format!("Line {} · {}", "Linje {} · {}", e.line + 1, e.message))?;
        return diagram_preview(settings, dark, scene);
    }
    let math = crate::math::editor_expression(source).ok_or(tr(
        "Check the brackets, commands and line breaks in this expression.",
        "Sjekk parenteser, kommandoer og linjeskift i uttrykket.",
    ))?;
    let style = settings.style();
    let mut typesetter = Typesetter {
        style,
        ..Default::default()
    };
    let display = kind == Element::DisplayMath;
    let graphic = Rc::new(formula::Graphic::prepare(
        &math,
        style.body.regular(),
        if display {
            18. * style.graphics.formula_scale
        } else {
            18.
        },
        &mut typesetter,
        display,
    ));
    graphic_preview(settings, dark, PreviewGraphic::Formula(graphic))
}
#[cfg(windows)]
use shaping::Run;
#[cfg(windows)]
pub use shaping::{PrintLine, print_fonts, print_lines};

#[derive(Clone, Copy)]
/// Page size and content bounds in points from the top-left corner.
pub struct Geometry {
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

impl Geometry {
    pub fn new(settings: &Settings) -> Self {
        let layout = &settings.layout;
        let defaults = settings.style().measures;
        let (mut width, mut height) = layout.paper.dimensions();
        if layout.landscape {
            std::mem::swap(&mut width, &mut height);
        }
        let margin = |value: Option<f64>, default: f64, dimension: f64, reference: f64| {
            let adaptive = default * (dimension / reference).clamp(0.77, 1.0);
            value.unwrap_or(adaptive).clamp(24.0, dimension * 0.32)
        };
        Self {
            width,
            height,
            left: margin(layout.left, defaults.sides, width, 595.276),
            right: width - margin(layout.right, defaults.sides, width, 595.276),
            top: margin(layout.top, defaults.top, height, 841.89),
            bottom: height - margin(layout.bottom, defaults.bottom, height, 841.89),
        }
    }

    fn content(self) -> f64 {
        self.right - self.left
    }

    #[cfg(target_os = "macos")]
    fn rect(self, x: f64, y: f64, w: f64, h: f64) -> CGRect {
        CGRect::new(&CGPoint::new(x, self.height - y - h), &CGSize::new(w, h))
    }
}

#[cfg(target_os = "macos")]
const RGBA: u32 = 1;
const COLUMN_GAP: f64 = 24.0;

impl Family {
    fn regular(self) -> Face {
        Face::Text {
            family: self,
            bold: false,
            italic: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Face {
    Text {
        family: Family,
        bold: bool,
        italic: bool,
    },
    Mono,
}

impl Face {
    fn with_emphasis(self, bold: bool, italic: bool) -> Self {
        match self {
            Self::Text {
                family,
                bold: base_bold,
                italic: base_italic,
            } => Self::Text {
                family,
                bold: base_bold || bold,
                italic: base_italic || italic,
            },
            Self::Mono => Self::Mono,
        }
    }

    fn font_names(self) -> [&'static str; 3] {
        match self {
            Self::Text {
                family,
                bold,
                italic,
            } => family.font_names(bold, italic),
            Self::Mono => Family::Menlo.font_names(false, false),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Ink {
    Body,
    Muted,
    Rule,
    Accent,
    Paper,
    Code,
    Alert(&'static str),
    AlertRail(&'static str),
    AlertFill(&'static str),
    TableHeader,
    TableBand,
    QuoteRail,
}

#[derive(Clone, Copy, PartialEq)]
enum Appearance {
    Preview,
    Dark,
    Print,
}

#[derive(Clone, Copy)]
struct Palette {
    style: &'static Style,
    appearance: Appearance,
}

impl Palette {
    fn preview(style: &'static Style, dark: bool) -> Self {
        Self {
            style,
            appearance: if dark {
                Appearance::Dark
            } else {
                Appearance::Preview
            },
        }
    }

    fn dark(self) -> bool {
        self.appearance == Appearance::Dark
    }

    fn tint(self, color: [u8; 3], weight: f64) -> [u8; 3] {
        let paper = self.rgb(Ink::Paper);
        std::array::from_fn(|i| {
            let color = f64::from(color[i]);
            let target = if self.dark() {
                0.66 * color + 0.34 * 255.
            } else {
                color
            };
            (f64::from(paper[i]) * (1. - weight) + target * weight).round() as u8
        })
    }

    fn rgb(self, ink: Ink) -> [u8; 3] {
        match ink {
            Ink::TableHeader | Ink::TableBand => {
                let color = self
                    .style
                    .accents
                    .map_or(self.style.colors.accent, |a| a.sage);
                return self.tint(
                    color,
                    if matches!(ink, Ink::TableHeader) {
                        0.23
                    } else {
                        0.09
                    },
                );
            }
            Ink::QuoteRail => {
                return self
                    .style
                    .accents
                    .map_or_else(|| self.rgb(Ink::Rule), |a| self.tint(a.clay, 0.85));
            }
            _ => {}
        }
        if let Ink::Alert(title) | Ink::AlertRail(title) | Ink::AlertFill(title) = ink {
            let color = match (title, self.dark()) {
                ("Tip", false) => [55, 105, 76],
                ("Important", false) => [98, 72, 131],
                ("Warning", false) => [137, 91, 30],
                ("Caution", false) => [149, 60, 55],
                (_, false) => [54, 94, 137],
                ("Tip", true) => [137, 193, 154],
                ("Important", true) => [191, 163, 219],
                ("Warning", true) => [220, 181, 118],
                ("Caution", true) => [226, 150, 142],
                (_, true) => [145, 182, 224],
            };
            let strength = self.style.quote.alert_strength;
            let (base, weight) = match ink {
                Ink::AlertFill(_) if self.style.accents.is_some() => (Ink::Paper, 0.15 * strength),
                Ink::AlertFill(_) => (Ink::Code, 0.045 * strength),
                Ink::AlertRail(_) => (Ink::Rule, 0.80 * strength),
                _ => (Ink::Accent, strength),
            };
            let base = self.rgb(base);
            return std::array::from_fn(|i| {
                (f64::from(base[i]) * (1.0 - weight) + f64::from(color[i]) * weight).round() as u8
            });
        }
        if self.dark() {
            let colors = self.style.colors;
            let tint = |rgb: [u8; 3], light: f64, strength: f64| {
                let mean = rgb.iter().map(|channel| f64::from(*channel)).sum::<f64>() / 3.0;
                rgb.map(|channel| (light + (f64::from(channel) - mean) * strength).round() as u8)
            };
            return match ink {
                Ink::Body => tint(colors.body, 230.0, 0.85),
                Ink::Muted => tint(colors.muted, 174.0, 0.95),
                Ink::Rule => tint(colors.rule, 103.0, 0.8),
                Ink::Accent => tint(colors.accent, 185.0, 0.65),
                Ink::Paper => tint(colors.body, 39.0, 0.75),
                Ink::Code => tint(colors.code, 49.0, 0.95),
                _ => unreachable!(),
            };
        }
        let colors = self.style.colors;
        match ink {
            Ink::Body => colors.body,
            Ink::Muted => colors.muted,
            Ink::Rule => colors.rule,
            Ink::Accent => colors.accent,
            Ink::Paper => [255; 3],
            Ink::Code => colors.code,
            _ => unreachable!(),
        }
    }

    #[cfg(target_os = "macos")]
    fn set(self, canvas: &CGContext, ink: Ink) {
        let [r, g, b] = self.rgb(ink).map(|v| f64::from(v) / 255.0);
        canvas.set_rgb_fill_color(r, g, b, 1.0);
    }
}

/// RGB on printed paper, independent of the application's light or dark theme.
pub fn print_color(style: &'static Style, ink: Ink) -> [u8; 3] {
    Palette {
        style,
        appearance: Appearance::Print,
    }
    .rgb(ink)
}

/// Number of paragraphs belonging to the callout starting at the first block.
pub fn alert_len(blocks: &[Block]) -> usize {
    let Some(first) = blocks.first() else {
        return 0;
    };
    1 + blocks[1..]
        .iter()
        .take_while(|block| {
            first.quote_id.is_some()
                && block.quote_id == first.quote_id
                && block.alert.is_none()
                && block.indent == first.indent
                && matches!(block.kind, BlockKind::Text)
                && !block.spans.iter().any(|span| span.image.is_some())
        })
        .count()
}

pub fn paragraph_indent(style: &Style, body_size: f64, preceding: &[Block], block: &Block) -> f64 {
    let prose = |block: &Block| {
        matches!(block.kind, BlockKind::Text)
            && block.indent == 0
            && !block.item
            && block.quote_depth == 0
            && !block.spans.iter().any(|span| span.image.is_some())
    };
    if style.measures.first_indent > 0.0
        && prose(block)
        && preceding
            .iter()
            .rev()
            .find(|block| !matches!(block.kind, BlockKind::Footnote(_)))
            .is_some_and(prose)
    {
        style.measures.first_indent * body_size / style.measures.size
    } else {
        0.0
    }
}

pub fn paper_color(settings: &Settings, dark: bool) -> Color32 {
    style_color(settings.style(), dark, Ink::Paper)
}
pub(crate) fn style_color(style: &'static Style, dark: bool, ink: Ink) -> Color32 {
    let [r, g, b] = Palette::preview(style, dark).rgb(ink);
    Color32::from_rgb(r, g, b)
}

#[cfg(target_os = "macos")]
mod bindings;
#[cfg(target_os = "macos")]
use bindings::*;
#[derive(Clone)]
struct Line {
    tracking: i16,
    tag: crate::pdf::TextTag,
    base_face: Face,
    base_size: f64,
    #[cfg(target_os = "macos")]
    logical_text: Option<Box<str>>,
    #[cfg(target_os = "macos")]
    utf16_len: usize,
    #[cfg(windows)]
    runs: Vec<Run>,
    #[cfg(windows)]
    logical_text: String,
    #[cfg(target_os = "macos")]
    native: TextObject,
    #[cfg(target_os = "macos")]
    dark_native: Option<TextObject>,
    width: f64,
    inset: f64,
    ascent: f64,
    descent: f64,
    decorations: Vec<Decoration>,
    formulas: Vec<formula::Placement>,
    #[cfg(target_os = "macos")]
    hyphen: Option<Rc<Line>>,
    source: Option<usize>,
}

impl Line {
    fn ends_with_hyphen(&self) -> bool {
        #[cfg(windows)]
        {
            false
        }
        #[cfg(target_os = "macos")]
        {
            self.hyphen.is_some()
        }
    }
    fn horizontal_ink(&self) -> (f64, f64) {
        #[cfg(target_os = "macos")]
        {
            // Core Text measures the shaped glyphs relative to the text origin.
            let bounds = unsafe { CTLineGetImageBounds(self.native.0, null()) };
            if bounds.origin.x.is_finite() && bounds.size.width > 0.0 {
                (bounds.origin.x, bounds.size.width)
            } else {
                (0.0, self.width)
            }
        }
        #[cfg(windows)]
        {
            let (left, right, _, _) = self.ink_bounds();
            (left, right - left)
        }
    }
}

fn line_height(height: f64, line: &Line) -> f64 {
    height.max(line.ascent + line.descent + 2.0)
}

#[derive(Clone)]
struct Decoration {
    left: f64,
    right: f64,
    strike: bool,
    underline: bool,
    highlight: bool,
    footnote: Option<usize>,
    link: Option<String>,
    link_label: Option<Box<str>>,
    book_target: Option<crate::markdown::BookTarget>,
    title: Option<String>,
}

impl Decoration {
    fn label(&self) -> &str {
        self.link_label
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(self.title.as_deref())
            .or(self.link.as_deref())
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Digits {
    #[default]
    Natural,
    Proportional,
    Tabular,
}

struct Typesetter {
    paragraphs: Option<Rc<std::cell::RefCell<prose::Paragraphs>>>,
    #[cfg(target_os = "macos")]
    fonts: HashMap<(Face, u32, Digits), CFType>,
    #[cfg(target_os = "macos")]
    font_names: HashMap<Face, &'static str>,
    style: &'static Style,
    digits: Digits,
    #[cfg(target_os = "macos")]
    empty_attributes: CFDictionary<CFString, CFType>,
    formulas: HashMap<(String, Face, u32, Digits, bool), Rc<formula::Graphic>>,
    #[cfg(target_os = "macos")]
    language: Option<CFString>,
    #[cfg(windows)]
    language: Option<harfrust::Language>,
    #[cfg(target_os = "macos")]
    hyphenation_locale: Option<CFType>,
    formula_height: Option<f64>,
}

impl Default for Typesetter {
    fn default() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            fonts: HashMap::new(),
            #[cfg(target_os = "macos")]
            font_names: HashMap::new(),
            paragraphs: None,
            formulas: HashMap::new(),
            style: Style::for_document(None),
            digits: Digits::Natural,
            #[cfg(target_os = "macos")]
            empty_attributes: CFDictionary::from_CFType_pairs(&[]),
            language: None,
            #[cfg(target_os = "macos")]
            hyphenation_locale: None,
            formula_height: None,
        }
    }
}

#[derive(Clone, Default)]
struct Prose {
    variant: Option<breaks::Variant>,
    fill: Option<fine::LineFill>,
    tracking: i16,
    keep_short: bool,
    column_edges: bool,
    break_line: Option<usize>,
}

// Reserve the same lines in heading lookahead and actual placement.
fn prose_start(count: usize, columns: bool) -> usize {
    let edge = if columns { 3 } else { 2 };
    if count < edge * 2 { count } else { edge }
}

fn letter_spacing(tracking: i16, size: f64) -> Option<f64> {
    (tracking != 0).then_some(f64::from(tracking) * size / 1000.)
}

#[derive(Default)]
struct LineLayout {
    wrap_width: Option<f64>,
    tracking: Option<f64>,
    #[cfg(target_os = "macos")]
    hyphenate: bool,
    display_math: bool,
    code: bool,
    first_indent: f64,
}

impl Typesetter {
    // Both native text backends and the page-width decision use the same
    // unscaled graphic. Scaling takes place only after choosing the flow.
    fn formula_graphic(
        &mut self,
        source: &str,
        expression: &crate::math::Expression,
        face: Face,
        size: f64,
        display: bool,
    ) -> Rc<formula::Graphic> {
        let key = (
            source.to_owned(),
            face,
            (size * 100.0).round() as u32,
            self.digits,
            display,
        );
        if let Some(graphic) = self.formulas.get(&key) {
            return graphic.clone();
        }
        let graphic = Rc::new(formula::Graphic::prepare(
            expression, face, size, self, display,
        ));
        if self.formulas.len() < 96 {
            self.formulas.insert(key, graphic.clone());
        }
        graphic
    }

    #[cfg(target_os = "macos")]
    fn for_language(language: Option<&str>) -> Self {
        let language = language.map(CFString::new);
        let locale = unsafe {
            let locale = language.as_ref().map_or_else(
                || CFLocaleCopyCurrent(),
                |identifier| CFLocaleCreate(null(), identifier.as_concrete_TypeRef()),
            );
            if locale.is_null() {
                None
            } else {
                let owned = CFType::wrap_under_create_rule(locale);
                (CFStringIsHyphenationAvailableForLocale(locale) != 0).then_some(owned)
            }
        };
        Self {
            language,
            hyphenation_locale: locale,
            ..Self::default()
        }
    }
    #[cfg(windows)]
    fn for_language(language: Option<&str>) -> Self {
        Self {
            language: language.and_then(|s| s.parse().ok()),
            ..Default::default()
        }
    }
    fn lines(&mut self, spans: &[Span], face: Face, size: f64, width: f64) -> Vec<Line> {
        self.layout_lines(spans, face, size, Some(width), None)
    }

    fn unwrapped(&mut self, text: &str, face: Face, size: f64) -> Option<Line> {
        self.layout_lines(&[plain(text)], face, size, None, None)
            .pop()
    }

    fn shape_prose(
        &mut self,
        spans: &[Span],
        face: Face,
        size: f64,
        width: f64,
        first_indent: f64,
        tracking: i16,
    ) -> Vec<Line> {
        self.layout(
            spans,
            face,
            size,
            LineLayout {
                wrap_width: Some(width),
                #[cfg(target_os = "macos")]
                hyphenate: true,
                first_indent,
                tracking: letter_spacing(tracking, size),
                ..Default::default()
            },
        )
    }

    fn code_lines(&mut self, spans: &[Span], width: f64) -> Vec<Line> {
        self.layout(
            spans,
            Face::Mono,
            self.style.code.size,
            LineLayout {
                wrap_width: Some(width),
                code: true,
                ..Default::default()
            },
        )
    }

    fn layout_lines(
        &mut self,
        spans: &[Span],
        face: Face,
        size: f64,
        wrap_width: Option<f64>,
        tracking: Option<f64>,
    ) -> Vec<Line> {
        self.layout(
            spans,
            face,
            size,
            LineLayout {
                wrap_width,
                tracking,
                ..Default::default()
            },
        )
    }

    fn single(&mut self, text: &str, face: Face, size: f64, width: f64) -> Option<Line> {
        self.lines(&[plain(text)], face, size, width)
            .into_iter()
            .next()
    }
}

fn plain(text: impl Into<String>) -> Span {
    Span {
        text: text.into(),
        ..Default::default()
    }
}

pub(crate) fn diagram_label_sizes<'a>(labels: impl Iterator<Item = &'a str>) -> Vec<(f64, f64)> {
    let mut typesetter = Typesetter::default();
    let face = Family::Helvetica.regular();
    labels
        .map(|label| {
            let width = typesetter
                .unwrapped(label, face, 11.5)
                .map_or(0.0, |line| line.width)
                .clamp(64.0, 164.0);
            let height = typesetter
                .lines(&[plain(label)], face, 11.5, width + 2.0)
                .iter()
                .map(|line| line_height(13.0, line))
                .sum::<f64>();
            (width + 24.0, (height + 18.0).max(36.0))
        })
        .collect()
}

pub(crate) fn diagram_axis_widths<'a>(labels: impl Iterator<Item = &'a str>) -> Vec<f64> {
    let mut typesetter = Typesetter::default();
    let faces = [
        Family::Helvetica,
        Family::Baskerville,
        Family::Palatino,
        Family::Times,
    ];
    labels
        .map(|label| {
            // All document styles draw date labels at 11.5 pt or less.
            faces
                .iter()
                .filter_map(|face| typesetter.unwrapped(label, face.regular(), 12.0))
                .map(|line| line.width)
                .fold(0.0, f64::max)
                + 4.0
        })
        .collect()
}

enum Mark {
    Text {
        x: f64,
        baseline: f64,
        line: Line,
        ink: Ink,
    },
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        ink: Ink,
        radii: [f64; 2],
    },
    Image {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        image: CGImage,
        alt: String,
    },
    Destination {
        heading: usize,
        x: f64,
        y: f64,
    },
    ChapterDestination {
        block: usize,
        y: f64,
    },
    NoteDestination {
        number: usize,
        x: f64,
        y: f64,
    },
    Diagram {
        x: f64,
        y: f64,
        scale: f64,
        diagram: diagram::Diagram,
    },
    Jump {
        heading: usize,
        y: f64,
        height: f64,
    },
}

// Sample the same circular corners for Quartz, Windows preview and PDF.
// The rail traces the two left corners back along a concentric inner edge.
fn alert_outline(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    [top, bottom]: [f64; 2],
    ink: Ink,
) -> Vec<(f64, f64)> {
    use std::f64::consts::FRAC_PI_2;
    let mut points = Vec::with_capacity(36);
    let mut arc = |cx: f64, cy: f64, radius: f64, start: f64, turn: f64| {
        if radius == 0. {
            points.push((cx, cy));
            return;
        }
        for step in 0..=8 {
            let angle = FRAC_PI_2 * (start + turn * f64::from(step) / 8.);
            points.push((cx + radius * angle.cos(), cy + radius * angle.sin()));
        }
    };
    arc(x + bottom, y + h - bottom, bottom, 1., 1.);
    arc(x + top, y + top, top, 2., 1.);
    if matches!(ink, Ink::AlertRail(_)) {
        arc(x + top.max(w), y + top, (top - w).max(0.), 3., -1.);
        arc(
            x + bottom.max(w),
            y + h - bottom,
            (bottom - w).max(0.),
            2.,
            -1.,
        );
    } else {
        arc(x + w - top, y + top, top, 3., 1.);
        arc(x + w - bottom, y + h - bottom, bottom, 0., 1.);
    }
    points
}

#[derive(Default)]
// Marks, optional imported sheet, explicit boundary, and measured vertical coverage.
struct Page(Vec<Mark>, Option<(usize, bool)>, bool, fine::Coverage);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarginIssue {
    Overlap(FieldPosition, FieldPosition),
    OutsideMargins(FieldPosition),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MarginWarning {
    pub issue: MarginIssue,
    pub page: usize,
}

#[derive(Default)]
pub struct MarginWarnings {
    pub header: Vec<MarginWarning>,
    pub footer: Vec<MarginWarning>,
}

/// Per-source fields in a book. Chapters are ordered by block index and
/// separated by page breaks. Page numbers still refer to the whole book.
pub struct ChapterMargins {
    /// Optional parent labels for the contents only, from outermost to innermost.
    /// These are not document headings and never enter the body or outline.
    pub contents_path: Vec<String>,
    pub metadata: crate::pdf::Metadata,
    pub start_block: usize,
    pub language: crate::locale::Language,
    pub header: MarginFields,
    pub footer: MarginFields,
    pub filename: String,
}

pub struct Paper {
    /// Paragraphs with automatic tracking in this finished layout.
    pub adjusted_paragraphs: usize,
    short_line_cost: f64,
    separation_cost: f64,
    notes: Rc<notes::Plan>,
    #[cfg(feature = "pdf-covers")]
    sheets: crate::cover::Sheets,
    #[cfg(feature = "pdf-covers")]
    pub(crate) covers: std::collections::BTreeMap<u32, std::io::Result<crate::cover::Cover>>,
    pub(crate) creator: crate::native::Product,
    metadata: crate::pdf::Metadata,
    style: &'static Style,
    geometry: Geometry,
    anchors: HashMap<String, usize>,
    destinations: HashMap<String, LinkDestination>,
    outline: Vec<Bookmark>,
    pages: Vec<Page>,
    generated_pages: GeneratedPages,
    source_positions: Vec<SourceAnchor>,
    title: String,
    pub warnings: MarginWarnings,
}

#[derive(Clone, Copy)]
pub struct LinkDestination {
    note: Option<usize>,
    pub page: usize,
    pub y: f64,
    pub source: Option<usize>,
}

pub enum PreviewLink {
    External { url: String, title: Option<String> },
    Internal(LinkDestination),
}

#[derive(Clone, Copy)]
pub struct PagePosition {
    /// Zero-based index in the composed document, including generated pages.
    pub page: usize,
    pub y: f64,
}

/// Character range between two visible lines, plus the reading point within it.
/// An exact click or a boundary without a following line uses a single offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReadingLine {
    pub start: usize,
    pub next: usize,
    pub fraction: f32,
}

impl ReadingLine {
    pub fn at(start: usize) -> Self {
        Self {
            start,
            next: start,
            fraction: 0.,
        }
    }

    pub fn between(start: usize, next: usize, fraction: f32) -> Self {
        Self {
            start,
            next,
            fraction: fraction.clamp(0., 1.),
        }
    }
}

struct SourceAnchor {
    /// Character offset in the original Markdown, excluding generated content.
    offset: usize,
    position: PagePosition,
    height: f32,
    right_column: bool,
    band_top: f64,
}

#[derive(Default)]
struct GeneratedPages {
    cover_count: usize,
    cover_number: u32,
    contents: Range<usize>,
    shared_contents_end: Option<f64>,
    // A generated title can span several pages. Repeated numbers share one PDF.
    titles: Vec<(Range<usize>, u32)>,
    // Count marks before adding page numbers or running fields. A mixed page
    // retains its ordinary margins, including the last page of a long list.
    placed_contents: std::collections::BTreeMap<usize, usize>,
    regions: Vec<(usize, Range<f64>)>,
}

impl GeneratedPages {
    fn contains(&self, page: usize, y: f64) -> bool {
        if page < self.cover_count
            || self.titles.iter().any(|(pages, _)| pages.contains(&page))
            || self
                .regions
                .iter()
                .any(|(p, region)| *p == page && region.contains(&y))
        {
            return true;
        }
        if !self.contents.contains(&page) {
            return false;
        }
        page + 1 < self.contents.end || self.shared_contents_end.is_none_or(|end| y < end)
    }
}

pub fn today() -> String {
    crate::locale::dates().display(&crate::native::local_date())
}

impl Paper {
    pub fn compose(
        document: &Document,
        blocks: &[Block],
        date: &str,
        remote_images: Option<&dyn RemoteImages>,
        language: Option<&str>,
    ) -> Self {
        let settings = document.output_settings();
        Self::compose_settings(
            document,
            &settings,
            blocks,
            date,
            remote_images,
            language,
            &[],
            None,
        )
    }

    pub fn pdf(&self) -> std::io::Result<Vec<u8>> {
        self.pdf_with(crate::pdf::Profile::Standard)
    }

    pub fn pdf_with(&self, profile: crate::pdf::Profile) -> std::io::Result<Vec<u8>> {
        Ok(self.prepare_pdf(profile)?.bytes)
    }

    pub fn prepare_pdf(&self, profile: crate::pdf::Profile) -> std::io::Result<crate::pdf::Output> {
        self.check_notes()?;
        self.metadata.finish(
            self.render_pdf()?,
            profile,
            self.creator,
            &self.title,
            self.page_count(),
            self.dimensions(),
        )
    }

    pub fn studio_output(&mut self) {
        self.creator = crate::native::Product::Studio;
    }

    pub fn compose_with_chapters(
        document: &Document,
        blocks: &[Block],
        date: &str,
        remote_images: Option<&dyn RemoteImages>,
        language: Option<&str>,
        chapters: &[ChapterMargins],
    ) -> Self {
        // Binder has already resolved the current project and reviewed chapter values.
        Self::compose_settings(
            document,
            &document.settings,
            blocks,
            date,
            remote_images,
            language,
            chapters,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn compose_settings(
        document: &Document,
        settings: &Settings,
        blocks: &[Block],
        date: &str,
        remote_images: Option<&dyn RemoteImages>,
        language: Option<&str>,
        chapters: &[ChapterMargins],
        paragraphs: Option<&Rc<std::cell::RefCell<prose::Paragraphs>>>,
    ) -> Self {
        let paper = crate::platform::pool(|| {
            let title = document.title();
            // Measure, place and balance against the same pixels. The next
            // composition checks each file's full revision again.
            let local_images = Rc::default();
            // Publishing has no preview cache. Reuse the same bounded line
            // cache for any trial and discard it when this composition ends.
            let transient = Rc::default();
            let paragraphs = paragraphs.or((settings.style().two_columns
                || !settings.layout.disable_fine_tuning
                || settings.layout.balance() > 0)
                .then_some(&transient));
            fine::select_fill(settings, |settings, gaps| {
                let render = |refine| {
                    notes::paginate(blocks, &settings.notes, chapters, |blocks, notes| {
                        let composer = || {
                            let mut composer = Composer::new(settings, remote_images, language);
                            composer.gaps = gaps;
                            composer.columns.refine &= refine;
                            composer.alert_language = document.callout_language(language);
                            composer.chapters = chapters;
                            composer.typesetter.paragraphs = paragraphs.cloned();
                            composer.notes = Rc::clone(&notes);
                            composer.local_images = Rc::clone(&local_images);
                            composer
                        };
                        fine::compose(composer, blocks, &title, date)
                    })
                };
                let result = render(true);
                // Never buy a tidier column break with another printed page.
                // Compare complete layouts, including page-local note numbering.
                if result.page_count() > 1 && settings.style().two_columns {
                    let compact = render(false);
                    if compact.page_count() < result.page_count() {
                        return compact;
                    }
                }
                result
            })
        });
        let mut paper = paper;
        paper.metadata.language = match document.callout_language(language) {
            crate::locale::Language::Bokmal => "nb",
            crate::locale::Language::English => "en",
        }
        .into();
        #[cfg(feature = "pdf-covers")]
        for n in std::iter::once(paper.generated_pages.cover_number)
            .chain(paper.generated_pages.titles.iter().map(|(_, n)| *n))
        {
            if let Some(link) = document.settings.title(n).imported() {
                paper.covers.entry(n).or_insert_with(|| {
                    crate::cover::Cover::load(document, link)
                        .map_err(|e| crate::cover::problem(link, e))
                });
            }
        }
        paper
    }

    #[cfg(feature = "pdf-covers")]
    pub fn cover_error(&self) -> Option<&std::io::Error> {
        self.covers.values().find_map(|c| c.as_ref().err())
    }

    #[cfg(feature = "pdf-covers")]
    pub fn cover_error_number(&self) -> Option<u32> {
        self.covers
            .iter()
            .find_map(|(&n, cover)| cover.is_err().then_some(n))
    }

    #[cfg(feature = "pdf-covers")]
    pub fn check_cover(&self) -> std::io::Result<()> {
        for cover in self.covers.values() {
            cover
                .as_ref()
                .map_err(|e| std::io::Error::other(e.to_string()))?
                .check()?;
        }
        Ok(())
    }

    /// Linje Solve uses the shared calculation grids with notebook-specific vertical spacing.
    pub fn notebook(document: &Document, blocks: &[Block], date: &str) -> Self {
        crate::platform::pool(|| {
            let mut composer = Composer::new(&document.settings, None, None);
            composer.notebook = true;
            let mut paper = composer.compose(blocks, &document.title(), date).0;
            paper.creator = crate::native::Product::Tall;
            paper
        })
    }

    #[cfg(feature = "pdf-covers")]
    pub fn install_sheets(&mut self, sheets: crate::cover::Sheets) -> std::io::Result<()> {
        let ids: Vec<_> = self.pages.iter().filter_map(|p| p.1.map(|s| s.0)).collect();
        if !ids.into_iter().eq(0..sheets.0.len()) {
            return Err(std::io::Error::other(
                "A placed page is missing or out of order.",
            ));
        }
        self.sheets = sheets;
        Ok(())
    }
    #[cfg(feature = "pdf-covers")]
    fn sheet(&self, index: usize) -> Option<(&crate::cover::Page, f64, f64, f64)> {
        let (id, fit) = self.pages.get(index)?.1?;
        let g = self.geometry;
        let (x, y, scale) = if fit {
            let scale = (g.content() / g.width).min((g.bottom - g.top) / g.height);
            (
                g.left + (g.content() - g.width * scale) / 2.,
                (g.top + g.bottom - g.height * scale) / 2.,
                scale,
            )
        } else {
            (0., 0., 1.)
        };
        Some((self.sheets.0.get(id)?, x, y, scale))
    }

    pub fn dimensions(&self) -> (f64, f64) {
        (self.geometry.width, self.geometry.height)
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Compare page starts in the same Markdown source. Inserting a page
    /// renumbers later pages but does not move their breaks in the text.
    pub fn changed_page_breaks(&self, previous: &Self) -> usize {
        fn starts(paper: &Paper) -> HashSet<usize> {
            let mut page = 0;
            let mut starts = HashSet::new();
            for anchor in &paper.source_positions {
                if anchor.position.page != page {
                    page = anchor.position.page;
                    starts.insert(anchor.offset);
                }
            }
            starts
        }
        let old = starts(previous);
        let new = starts(self);
        let moved = old.len().max(new.len()) - old.intersection(&new).count();
        // Generated pages may have no source position.
        moved.max(self.page_count().abs_diff(previous.page_count()))
    }

    /// First page with a different start of a right column. A full-width
    /// figure or heading can separate several column pairs on one page.
    pub fn first_changed_column_break(&self, previous: &Self) -> Option<usize> {
        fn starts(paper: &Paper) -> impl Iterator<Item = (usize, usize)> + '_ {
            let mut previous_band = None;
            paper.source_positions.iter().filter_map(move |anchor| {
                let band = (anchor.position.page, anchor.band_top);
                let start = anchor.right_column && previous_band != Some(band);
                previous_band = anchor.right_column.then_some(band);
                start.then_some((anchor.position.page, anchor.offset))
            })
        }
        let mut old = starts(previous);
        let mut new = starts(self);
        loop {
            match (old.next(), new.next()) {
                (Some(a), Some(b)) if a == b => continue,
                (Some(a), Some(b)) => return Some(a.0.min(b.0) + 1),
                (Some(a), None) | (None, Some(a)) => return Some(a.0 + 1),
                (None, None) => return None,
            }
        }
    }

    /// The first different line start in two previews of the same source.
    /// Source positions are ordered and exclude running headers and footers.
    pub fn first_rewrapped_page(&self, previous: &Self) -> Option<usize> {
        let mut old = previous.source_positions.iter();
        let mut new = self.source_positions.iter();
        loop {
            match (old.next(), new.next()) {
                (Some(a), Some(b)) if a.offset == b.offset => continue,
                (Some(a), Some(b)) => return Some(a.position.page.min(b.position.page) + 1),
                (Some(a), None) | (None, Some(a)) => return Some(a.position.page + 1),
                (None, None) => return None,
            }
        }
    }

    pub(crate) fn contents_page(&self) -> Option<usize> {
        self.generated_pages
            .contents
            .clone()
            .next()
            .or_else(|| self.generated_pages.placed_contents.keys().next().copied())
    }

    pub(crate) fn title_page_index(&self, number: u32) -> usize {
        if number == self.generated_pages.cover_number && self.generated_pages.cover_count > 0 {
            return 0;
        }
        self.generated_pages
            .titles
            .iter()
            .find(|(_, n)| *n == number)
            .map_or(0, |(pages, _)| pages.start)
    }

    #[cfg(feature = "pdf-covers")]
    fn cover_at(&self, index: usize) -> Option<&std::io::Result<crate::cover::Cover>> {
        let number = if index == 0 && self.generated_pages.cover_count > 0 {
            self.generated_pages.cover_number
        } else {
            self.generated_pages
                .titles
                .iter()
                .find(|(pages, _)| pages.contains(&index))?
                .1
        };
        self.covers.get(&number)
    }

    pub fn remap_sources(&mut self, map: impl Fn(usize) -> usize) {
        for anchor in &mut self.source_positions {
            anchor.offset = map(anchor.offset);
        }
        for dest in self.destinations.values_mut() {
            dest.source = dest.source.map(&map);
        }
        // Scroll to the first rendered line of a notebook row.
        self.source_positions.dedup_by_key(|anchor| anchor.offset);
    }

    /// Visible number and first reference page for a note in a standalone document.
    /// Reuse the pagination pass, including chapter and page numbering restarts.
    pub fn note_position(&self, definition: usize) -> Option<(&str, usize)> {
        let &(_, key) = self.notes.sources.get(&definition)?;
        let entry = self.notes.entries.get(&key)?;
        let page = self
            .destinations
            .get(&format!("linje-reference-{key}"))?
            .page;
        Some((&entry.label, page))
    }

    pub fn position_for_source(&self, cursor: usize) -> Option<PagePosition> {
        self.source_band(cursor).map(|(position, _)| position)
    }

    /// Page position and height of the line or object containing the source offset.
    pub fn source_band(&self, cursor: usize) -> Option<(PagePosition, f32)> {
        if let Some((_, &(end, key))) = self.notes.sources.range(..=cursor).next_back()
            && cursor < end
            && let Some(dest) = self.destinations.get(&format!("linje-footnote-{key}"))
        {
            return Some((
                PagePosition {
                    page: dest.page,
                    y: dest.y,
                },
                self.style.notes.line as f32,
            ));
        }
        let index = self
            .source_positions
            .partition_point(|anchor| anchor.offset <= cursor);
        self.source_positions
            .get(index.saturating_sub(1))
            .map(|anchor| (anchor.position, anchor.height))
    }

    pub fn source_at(&self, page: usize, x: f64, y: f64) -> Option<usize> {
        self.reading_line_at(page, x, y).map(|line| line.start)
    }

    pub(crate) fn reading_line_at(&self, page: usize, x: f64, y: f64) -> Option<ReadingLine> {
        if page >= self.pages.len() || self.generated_pages.contains(page, y) {
            return None;
        }
        let start = self
            .source_positions
            .partition_point(|anchor| anchor.position.page < page);
        let end = start
            + self.source_positions[start..].partition_point(|anchor| anchor.position.page == page);
        let page = &self.source_positions[start..end];
        let band_end = page.partition_point(|anchor| anchor.band_top <= y);
        let band_top = page
            .get(band_end.saturating_sub(1))
            .map(|anchor| anchor.band_top);
        let page_band = &page[..band_end.max(usize::from(!page.is_empty()))];
        let band =
            &page_band[page_band.partition_point(|anchor| Some(anchor.band_top) < band_top)..];
        let split = band.partition_point(|anchor| !anchor.right_column);
        let prefer_right = x > (self.geometry.left + self.geometry.right) / 2.0;
        let column = if !prefer_right || split == band.len() {
            &band[..split]
        } else {
            &band[split..]
        };
        let index = column.partition_point(|anchor| anchor.position.y <= y);
        // Interpolate only inside a single column. A page gap, a column
        // change or generated front matter has no intermediate source line.
        if index > 0
            && let Some(next) = column.get(index)
        {
            let previous = &column[index - 1];
            let fraction = (y - previous.position.y) / (next.position.y - previous.position.y);
            return Some(ReadingLine::between(
                previous.offset,
                next.offset,
                fraction as f32,
            ));
        }
        column
            .get(index.saturating_sub(1))
            .or_else(|| band.first())
            .or_else(|| page.first())
            .or_else(|| {
                start
                    .checked_sub(1)
                    .and_then(|i| self.source_positions.get(i))
            })
            .map(|anchor| ReadingLine::at(anchor.offset))
    }

    pub fn preview_link(&self, page: usize, x: f64, y: f64) -> Option<PreviewLink> {
        // A superscript i may be only a pixel wide at fit zoom. Prefer any
        // exact link hit, then the nearest note marker on the same line.
        let mut nearby = None;
        let mut distance = 3.5;
        for mark in &self.pages.get(page)?.0 {
            match mark {
                Mark::Jump {
                    heading,
                    y: top,
                    height,
                } if (self.geometry.left..self.geometry.right).contains(&x)
                    && (*top..*top + height).contains(&y) =>
                {
                    return self
                        .destinations
                        .get(&format!("heading-{heading}"))
                        .copied()
                        .map(PreviewLink::Internal);
                }
                Mark::Text {
                    x: start,
                    baseline,
                    line,
                    ..
                } if (*baseline - line.ascent..*baseline + line.descent).contains(&y) => {
                    for decoration in &line.decorations {
                        let Some(link) = decoration.link.as_deref() else {
                            continue;
                        };
                        let dx = (start + decoration.left - x).max(x - start - decoration.right);
                        if dx > 0. {
                            if dx < distance
                                && (decoration.footnote.is_some()
                                    || link.starts_with("#linje-reference-"))
                                && let Some(name) = self.destination(decoration)
                                && let Some(&dest) = self.destinations.get(&name)
                            {
                                nearby = Some(PreviewLink::Internal(dest));
                                distance = dx;
                            }
                            continue;
                        }
                        if let Some(name) = self.destination(decoration) {
                            return self
                                .destinations
                                .get(&name)
                                .copied()
                                .map(PreviewLink::Internal);
                        }
                        if external_link(link) {
                            return Some(PreviewLink::External {
                                url: link.to_owned(),
                                title: decoration.title.clone(),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        nearby
    }

    pub(crate) fn note_preview(&self, destination: &LinkDestination) -> Option<&str> {
        self.notes
            .entries
            .get(&destination.note?)
            .map(|note| note.preview.as_str())
    }

    fn destination(&self, decoration: &Decoration) -> Option<String> {
        use crate::markdown::BookTarget;
        let name = match decoration.book_target {
            Some(BookTarget::Heading(index)) => format!("heading-{index}"),
            Some(BookTarget::Chapter(block)) => format!("chapter-{block}"),
            None => return self.pdf_destination(decoration.link.as_deref()?, decoration.footnote),
        };
        self.destinations.contains_key(&name).then_some(name)
    }

    fn pdf_destination(&self, link: &str, footnote: Option<usize>) -> Option<String> {
        if let Some(number) = footnote {
            return Some(format!("linje-footnote-{number}"));
        }
        let fragment = link.strip_prefix('#')?.to_lowercase();
        if fragment.starts_with("linje-reference-") && self.destinations.contains_key(&fragment) {
            return Some(fragment);
        }
        self.anchors
            .get(&fragment)
            .map(|heading| format!("heading-{heading}"))
    }
}

pub fn alert_title(language: crate::locale::Language, title: &'static str) -> &'static str {
    if language != crate::locale::Language::Bokmal {
        return title;
    }
    match title {
        "Note" => "Merknad",
        "Tip" => "Tips",
        "Important" => "Viktig",
        "Warning" => "Advarsel",
        "Caution" => "Forsiktig",
        _ => title,
    }
}

pub fn external_link(link: &str) -> bool {
    link.split_once(':').is_some_and(|(scheme, _)| {
        ["http", "https", "mailto"]
            .iter()
            .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
    })
}

/// Use the same duplicate suffixes for a single file and each chapter of a book.
pub fn heading_anchors(texts: impl IntoIterator<Item = impl AsRef<str>>) -> HashMap<String, usize> {
    let mut anchors = HashMap::new();
    let mut next_suffix = HashMap::<String, usize>::new();
    for (index, text) in texts.into_iter().enumerate() {
        let base = heading_anchor(text.as_ref());
        let mut anchor = base.clone();
        let suffix = next_suffix.entry(base.clone()).or_insert(0);
        while anchors.contains_key(&anchor) {
            *suffix += 1;
            anchor = format!("{base}-{suffix}");
        }
        anchors.insert(anchor, index);
    }
    anchors
}

fn heading_anchor(text: &str) -> String {
    #[cfg(target_os = "macos")]
    let normalized = objc2_foundation::NSString::from_str(text)
        .precomposedStringWithCanonicalMapping()
        .to_string();
    #[cfg(windows)]
    use unicode_normalization::UnicodeNormalization;
    #[cfg(windows)]
    let normalized: String = text.nfc().collect();
    let mut anchor = String::new();
    for ch in normalized.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_whitespace() {
            anchor.push('-');
        } else if ch.is_alphanumeric() || matches!(ch, '-' | '_' | '\u{0300}'..='\u{036f}') {
            anchor.push(ch);
        }
    }
    if anchor.is_empty() {
        "section".into()
    } else {
        anchor
    }
}

struct PendingNote {
    number: usize,
    lines: VecDeque<Line>,
    inset: f64,
    start: bool,
}

struct HeadingLines {
    lines: Vec<Line>,
    label: Option<Line>,
    label_offset: f64,
    gutter: f64,
}

struct Heading {
    omit_from_contents: bool,
    block: usize,
    source: Option<usize>,
    level: usize,
    number: String,
    text: String,
    page_number: usize,
}

#[derive(Default)]
struct Columns {
    // Optional Editorial rules only apply when the page supports two columns.
    refine: bool,
    // The next block resumes column flow after a spanning heading.
    resume_after_heading: bool,
    width: Option<f64>,
    top: Option<f64>,
    left_end: Option<f64>,
    band_top: Option<f64>,
    column_notes: bool,
    shared_notes: bool,
    balance_limit: Option<(usize, f64)>,
}

struct ColumnEnd {
    page: usize,
    top: f64,
    left: f64,
    right: f64,
    line: f64,
}

impl ColumnEnd {
    fn difference(&self) -> f64 {
        (self.left - self.right).abs()
    }

    fn limit(&self, refine: bool) -> Option<(usize, f64)> {
        let threshold = if refine { 2. } else { 3. };
        (self.left + self.right >= 5.0 * self.line
            && self.left - self.right >= threshold * self.line)
            .then_some((
                self.page,
                // A previous balanced band can move this one upwards.
                (if refine { 0. } else { self.top }) + (self.left + self.right + self.line) / 2.0,
            ))
    }
}

struct AlertLine<'a> {
    line: Line,
    height: f64,
    source: Option<usize>,
    marker: Option<&'a str>,
    ink: Ink,
}

struct PreparedList {
    suffix_len: usize,
    lines: Vec<Vec<Line>>,
    width: f64,
    heights: Vec<f64>,
    has_notes: bool,
}

type LocalImages = std::cell::RefCell<HashMap<std::path::PathBuf, Option<CGImage>>>;

struct Composer<'a> {
    tuning: Rc<fine::Plan>,
    gaps: fine::GapScale,
    expanded_paragraphs: usize,
    shortfall: Option<f64>,
    table_index: usize,
    prepared_list: Option<PreparedList>,
    geometry: Geometry,
    style: &'static Style,
    columns: Columns,
    body_size: f64,
    body_line: f64,
    paragraph_gap: f64,
    quote_rails: Vec<f64>,
    code_width: Option<f64>,
    pages: Vec<Page>,
    source_positions: Vec<SourceAnchor>,
    block_start: Option<usize>,
    typesetter: Typesetter,
    settings: &'a Settings,
    chapters: &'a [ChapterMargins],
    alert_language: crate::locale::Language,
    chapter_pages: Vec<(usize, f64, &'a ChapterMargins)>,
    remote_images: Option<&'a dyn RemoteImages>,
    local_images: Rc<LocalImages>,
    notebook: bool,
    // Header identity is local to the immutable block slice of this layout pass.
    calculation_grids: HashMap<*const Block, Rc<tables::TableMeasure>>,
    prepared_table: Option<tables::PreparedTable<'a>>,
    table_comfort: Option<(&'a [Block], f64)>,
    notes: Rc<notes::Plan>,
    note_insets: [f64; 2],
    note_definitions: HashMap<usize, &'a [Span]>,
    note_seen: HashSet<usize>,
    note_pending: VecDeque<PendingNote>,
    note_lines: Vec<(Option<usize>, Line, f64, f64)>,
    note_height: f64,
    heading_face: Face,
    body_face: Face,
    secondary_body_face: Face,
    metadata_face: Face,
    y: f64,
    contents_positions: Vec<(usize, usize, f64, usize)>,
}

impl<'a> Composer<'a> {
    fn new(
        settings: &'a Settings,
        remote_images: Option<&'a dyn RemoteImages>,
        language: Option<&str>,
    ) -> Self {
        let style = settings.style();
        let geometry = Geometry::new(settings);
        let (body_size, body_line, paragraph_gap) = settings.body_metrics();
        let column_width = (geometry.content() - COLUMN_GAP) / 2.0;
        let two_columns = style.two_columns && column_width >= 120.0_f64.max(body_size * 10.0);
        let columns = Columns {
            width: two_columns.then_some(column_width),
            refine: two_columns,
            ..Columns::default()
        };
        let mut typesetter = Typesetter::for_language(language);
        typesetter.style = style;
        typesetter.digits = Digits::Proportional;
        typesetter.formula_height = Some((geometry.bottom - geometry.top) * 0.70);
        Self {
            tuning: Rc::default(),
            gaps: fine::GapScale::NORMAL,
            expanded_paragraphs: 0,
            shortfall: None,
            geometry,
            style,
            columns,
            body_size,
            body_line,
            paragraph_gap,
            quote_rails: Vec::new(),
            code_width: None,
            pages: vec![Page::default()],
            source_positions: Vec::new(),
            block_start: None,
            typesetter,
            settings,
            chapters: &[],
            alert_language: crate::locale::Language::current(),
            chapter_pages: Vec::new(),
            remote_images,
            local_images: Rc::default(),
            notebook: false,
            calculation_grids: HashMap::new(),
            table_index: 0,
            prepared_list: None,
            prepared_table: None,
            table_comfort: None,
            notes: Rc::default(),
            note_insets: [0.; 2],
            note_definitions: HashMap::new(),
            note_seen: HashSet::new(),
            note_pending: VecDeque::new(),
            note_lines: Vec::new(),
            note_height: 0.0,
            heading_face: style.headings[0].family.regular(),
            body_face: style.body.regular(),
            secondary_body_face: style.secondary.regular(),
            metadata_face: style.metadata.unwrap_or(style.secondary).regular(),
            y: geometry.top,
            contents_positions: Vec::new(),
        }
    }

    fn compose(
        self,
        blocks: &'a [Block],
        filename: &str,
        date: &str,
    ) -> (Paper, Vec<ColumnEnd>, fine::Trace) {
        self.layout(blocks, filename, date, &[], &[])
            .expect("the initial layout has no balance constraints")
    }

    fn balanced(
        make: impl Fn() -> Self,
        blocks: &'a [Block],
        title: &str,
        date: &str,
    ) -> (Paper, Vec<ColumnEnd>, fine::Trace) {
        let composer = make();
        let refine = composer.columns.refine;
        let (paper, original, trace) = composer.compose(blocks, title, date);
        let mut limits: Vec<_> = original.iter().map(|end| end.limit(refine)).collect();
        let balance = |limits: &[_]| {
            let (candidate, columns, trace) =
                make().layout(blocks, title, date, limits, &original)?;
            (candidate.page_count() <= paper.page_count()
                && columns.len() == original.len()
                && original.iter().zip(&columns).any(|(old, new)| {
                    new.right > 0.0 && new.difference() < old.difference() - 0.01
                }))
            .then_some((candidate, columns, trace))
        };
        // If earlier bands regress, try just the final band.
        if limits.iter().any(Option::is_some) {
            let first = balance(&limits);
            // A discrete heading or an intact paragraph can push the actual
            // break well above the midpoint. Try the next legal break too.
            // Adjust all affected bands together, never once per paragraph.
            if refine {
                let observed = first.as_ref().map_or(&original, |trial| &trial.1);
                let mut alternative = limits.clone();
                for ((limit, band), old) in alternative.iter_mut().zip(observed).zip(&original) {
                    if band.page < old.page {
                        // Earlier columns brought this band back a page. Its former
                        // limit now refers to a different physical page.
                        *limit = band.limit(true);
                        continue;
                    }
                    if let Some((_, y)) = limit
                        && band.difference() > band.line * 1.5
                    {
                        let shift = (band.difference() * 0.5).clamp(band.line, band.line * 3.);
                        *y += if first.is_none() || band.left < band.right {
                            shift
                        } else {
                            -shift
                        };
                    }
                }
                if alternative != limits
                    && let Some(candidate) = balance(&alternative)
                    && first.as_ref().is_none_or(|(prior, bands, _)| {
                        candidate.0.page_count() <= prior.page_count()
                            && candidate
                                .1
                                .iter()
                                .zip(bands)
                                .all(|(new, old)| new.difference() <= old.difference() + 0.01)
                    })
                {
                    return candidate;
                }
            }
            if let Some(result) = first {
                return result;
            }
            if let Some((Some(_), earlier)) = limits.split_last_mut()
                && earlier.iter().any(Option::is_some)
            {
                earlier.fill(None);
                if let Some(balanced) = balance(&limits) {
                    return balanced;
                }
            }
        }
        (paper, original, trace)
    }

    fn front_matter(
        &mut self,
        blocks: &'a [Block],
        filename: &str,
    ) -> (String, Vec<Heading>, GeneratedPages) {
        self.measure_note_labels();
        self.note_definitions
            .extend(blocks.iter().filter_map(|block| match block.kind {
                BlockKind::Footnote(number)
                    if self.notes.entries.get(&number).is_none_or(|entry| {
                        entry.placement == crate::document::NotePlacement::Page
                    }) =>
                {
                    Some((number, block.spans.as_slice()))
                }
                _ => None,
            }));
        let placement = crate::markdown::FrontPlacement::new(blocks, self.settings);
        let cover_number = placement
            .leading_title
            .unwrap_or(crate::document::TitlePage::FRONT);
        let cover = self.settings.title(cover_number);
        let title = self.settings.automatic_title(filename).into();
        let mut headings = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            if let Some((level, text)) = block.heading() {
                let number = if self.settings.numbered_headings {
                    block.heading_number.clone().unwrap_or_default()
                } else {
                    String::new()
                };
                headings.push(Heading {
                    omit_from_contents: block.omit_from_contents,
                    block: index,
                    source: block.source_start,
                    level,
                    number,
                    text,
                    page_number: 0,
                });
            }
        }
        let cover_pages = if placement.leading_title.is_some() || cover.enabled {
            if placement.leading_title.is_some() {
                self.record_source(blocks[0].source_start, self.geometry.top, self.body_line);
                self.render_placed_title(cover, filename);
            } else if cover.pdf.is_none() {
                self.title_page(cover);
            }
            let cover_pages = self.pages.len();
            if blocks.len() > usize::from(placement.leading_title.is_some()) {
                self.start_page();
            }
            cover_pages
        } else {
            0
        };
        let contents_pages = if placement.automatic_contents {
            self.contents(&headings, 0..blocks.len(), None)
        } else {
            0..0
        };
        let generated_pages = GeneratedPages {
            cover_count: cover_pages,
            cover_number,
            shared_contents_end: (!contents_pages.is_empty() && !self.settings.contents_own_page)
                .then_some(self.y),
            contents: contents_pages,
            ..Default::default()
        };
        (title, headings, generated_pages)
    }

    fn forced_chapter(&self, block: &Block) -> bool {
        !self.notebook
            && self.settings.layout.heading1_break == crate::document::Heading1Break::Always
            && block.is_chapter_heading()
    }

    fn break_before_heading(&self, block: &Block) -> bool {
        use crate::document::Heading1Break;
        let mode = self.settings.layout.heading1_break;
        if self.notebook
            || mode == Heading1Break::Automatic
            || !block.is_chapter_heading()
            || self.pages.last().is_none_or(|page| page.0.is_empty())
        {
            return false;
        }
        if mode == Heading1Break::Always {
            return true;
        }
        // Measure the physical page, not the current column or its temporary
        // balancing limit. A full-width band above both columns counts once.
        let top = self.geometry.top;
        let bottom = self.geometry.bottom;
        let used = if let Some(start) = self.columns.top {
            let (left, right) = match self.columns.left_end {
                Some(end) => (end, self.y),
                None => (self.y, start),
            };
            (left.min(bottom) + right.min(bottom)) * 0.5 - top
        } else {
            self.y - top
        };
        used >= 0.75 * (bottom - top)
    }

    // Start a full-width band before its heading chain and caption.
    fn wide_band_end(&mut self, blocks: &'a [Block], index: usize) -> Option<usize> {
        let mut wide = index;
        while blocks.get(wide).is_some_and(|b| {
            matches!(b.kind, BlockKind::Heading(_))
                && b.indent == 0
                && b.quote_depth == 0
                && (wide == index || !self.forced_chapter(b))
        }) {
            wide += 1;
        }
        let caption = blocks.get(wide).filter(|b| {
            matches!(b.kind, BlockKind::Text)
                && b.indent == 0
                && b.quote_depth == 0
                && b.spans.iter().all(|span| span.image.is_none())
        });
        wide += usize::from(caption.is_some());
        if self.would_span(&blocks[wide..])
            && caption.is_none_or(|b| {
                let width = self.reading_width(self.geometry.content());
                self.typesetter
                    .prose_lines(
                        &b.spans,
                        self.body_face,
                        self.body_size,
                        width,
                        0.0,
                        self.tracking(&blocks[..wide - 1], b),
                    )
                    .len()
                    <= 3
            })
        {
            Some(if matches!(blocks[wide].kind, BlockKind::TableRow { .. }) {
                tables::end(blocks, wide)
            } else {
                wide + 1
            })
        } else if self.columns.refine
            && let Some(width) = self.columns.width
            && wide == index + 2
            && caption.is_some()
            && let BlockKind::Heading(level @ 1..=2) = blocks[index].kind
            && blocks[index].marker.is_none()
            && !blocks[index + 1].item
        {
            let block = &blocks[index];
            let metrics = self.heading_metrics(block, level);
            let narrow = self.heading_lines(block, metrics, width).lines;
            let crowded = narrow.len() >= 4
                || narrow.len() == 3 && (level == 1 || narrow[2].width < 0.4 * width);
            (crowded
                && self
                    .heading_lines(block, metrics, self.geometry.content())
                    .lines
                    .len()
                    < narrow.len())
            .then_some(index + 1)
        } else {
            None
        }
    }

    fn layout(
        mut self,
        blocks: &'a [Block],
        filename: &str,
        date: &str,
        limits: &[Option<(usize, f64)>],
        original: &[ColumnEnd],
    ) -> Option<(Paper, Vec<ColumnEnd>, fine::Trace)> {
        let mut trace = fine::Trace::default();
        self.align_tables(blocks);
        let mut endings = Vec::new();
        // Once a band regresses, no subsequent content can repair it.
        // Abandon this candidate before shaping the rest of the document.
        let mut record = |new: ColumnEnd| {
            if let Some(old) = original.get(endings.len())
                && (new.page > old.page
                    || (new.page == old.page && new.difference() > old.difference() + 0.01)
                    || new.right > 0.0 && new.left <= 0.0)
            {
                return None;
            }
            endings.push(new);
            Some(())
        };
        let mut limits = limits.iter().copied();
        self.columns.balance_limit = limits.next().flatten();
        let (title, mut headings, mut generated_pages) = self.front_matter(blocks, filename);
        // The opening headline and any preceding front matter share one
        // full-width band. Start the columns only after the headline.
        let mut wide_end = blocks
            .iter()
            .position(|block| {
                !matches!(
                    block.kind,
                    BlockKind::Footnote(_)
                        | BlockKind::PageBreak
                        | BlockKind::Title(_)
                        | BlockKind::Contents { .. }
                )
            })
            .filter(|&index| {
                let block = &blocks[index];
                self.columns.width.is_some()
                    && matches!(block.kind, BlockKind::Heading(1))
                    && block.quote_depth == 0
                    && block.marker.is_none()
            })
            .map(|index| index + 1);
        if wide_end.is_none() {
            self.begin_columns();
        }
        let mut flow = blocks::BlockFlow::default();
        for (index, block) in blocks.iter().enumerate() {
            if index < flow.group_end
                || (index == 0
                    && generated_pages.cover_count > 0
                    && block.title_number() == Some(generated_pages.cover_number))
            {
                continue;
            }
            if wide_end.is_some_and(|end| index >= end) {
                self.end_wide_band();
                wide_end = None;
            }
            if generated_pages
                .titles
                .last()
                .is_some_and(|(range, _)| range.end == self.pages.len())
                && (!matches!(block.kind, BlockKind::PageBreak | BlockKind::Footnote(_))
                    || self.notes.ends_at(index))
            {
                self.start_page();
            }
            self.endnotes(blocks, index);
            // Apply the boundary after the preceding chapter's notes and before
            // capturing chapter links, margins or automatic spacing proposals.
            if self.break_before_heading(block) {
                self.start_section();
                flow.lead = 0.;
            }
            // Optional page turns may move ordinary content forward. They
            // never override a reserved opening or manufacture a blank page.
            if self.tuning.turn_before(block)
                && flow.lead == 0.
                && self.y > self.flow_top()
                && self.pages.last().is_some_and(|p| !p.0.is_empty())
            {
                self.advance_flow();
            }
            // Resolve chapter boundaries again on every balancing pass. Leading
            // breaks and note definitions do not own a page.
            if !matches!(block.kind, BlockKind::PageBreak | BlockKind::Footnote(_)) {
                while let Some((chapter, rest)) = self.chapters.split_first()
                    && chapter.start_block <= index
                {
                    self.alert_language = chapter.language;
                    self.chapter_pages
                        .push((self.pages.len() - 1, self.y, chapter));
                    self.chapters = rest;
                }
            }
            if matches!(block.kind, BlockKind::Contents { .. } | BlockKind::Title(_)) {
                let scope = if matches!(block.kind, BlockKind::Contents { local: true, .. }) {
                    let from = self
                        .chapter_pages
                        .last()
                        .map_or(0, |(_, _, c)| c.start_block);
                    let to = self
                        .chapters
                        .first()
                        .map_or(blocks.len(), |c| c.start_block);
                    crate::markdown::contents_scope(blocks, index, from..to)
                } else {
                    0..blocks.len()
                };
                if self.columns.top.is_some() {
                    record(self.column_end())?;
                    self.columns.balance_limit = limits.next().flatten();
                    self.start_wide_band();
                }
                self.placed_page(block, &headings, scope, &mut generated_pages, filename);
                if wide_end.is_none() {
                    self.end_wide_band();
                }
                flow.lead = 0.0;
                continue;
            }
            if self.columns.top.is_some()
                && let Some(end) = self.wide_band_end(blocks, index)
            {
                record(self.column_end())?;
                self.columns.balance_limit = limits.next().flatten();
                self.start_wide_band();
                wide_end = Some(end);
            }
            let before = (!self.notebook
                && (!self.settings.layout.disable_fine_tuning || self.columns.width.is_none()))
            .then(|| fine::Start::capture(&self));
            self.shortfall = None;
            self.columns.resume_after_heading = self.columns.refine
                && wide_end == Some(index + 1)
                && matches!(block.kind, BlockKind::Heading(_));
            self.layout_block(blocks, index, &mut headings, &mut flow);
            if let Some(before) = before {
                trace.record(&self, before, index, block);
            }
        }
        if wide_end.is_some() && self.notes.ends_at(blocks.len()) {
            self.end_wide_band();
        }
        if self.notes.ends_at(blocks.len())
            && generated_pages
                .titles
                .last()
                .is_some_and(|(pages, _)| pages.end == self.pages.len())
        {
            self.start_page();
        }
        self.endnotes(blocks, blocks.len());
        self.finish_notes();
        while !self.note_pending.is_empty() {
            if self.columns.shared_notes {
                self.start_page();
            } else {
                self.advance_flow();
            }
            self.finish_notes();
        }
        if self.columns.top.is_some() {
            record(self.column_end())?;
        }
        // A trailing break followed only by an empty contents marker has no page.
        if self.pages.len() > 1
            && self
                .pages
                .last()
                .is_some_and(|p| p.0.is_empty() && p.1.is_none())
            && !generated_pages
                .titles
                .last()
                .is_some_and(|(pages, _)| pages.end == self.pages.len())
            && blocks
                .iter()
                .any(|b| matches!(b.kind, BlockKind::Contents { .. } | BlockKind::Title(_)))
        {
            self.pages.pop();
        }
        Some((
            self.finish_document(title, &headings, generated_pages, filename, date),
            endings,
            trace,
        ))
    }

    fn column_end(&self) -> ColumnEnd {
        let top = self.flow_top();
        ColumnEnd {
            page: self.pages.len() - 1,
            top,
            left: self.columns.left_end.unwrap_or(self.y) - top,
            right: self.columns.left_end.map_or(0.0, |_| self.y - top),
            line: self.body_line,
        }
    }

    fn inset(&self, block: &Block) -> f64 {
        (block.indent.min(12) as f64 * self.style.list_indent
            + block.quote_depth.min(7) as f64 * self.style.quote.indent)
            .min(self.flow_width() * 0.57)
    }

    fn would_span(&mut self, blocks: &'a [Block]) -> bool {
        let (Some(block), Some(width)) = (blocks.first(), self.columns.width) else {
            return false;
        };
        if block.quote_depth != 0 || block.indent != 0 {
            return false;
        }
        match block.kind {
            BlockKind::Math => self.math_needs_width(block, width),
            BlockKind::TableRow { header: true, .. } => {
                self.notebook
                    || block.calculation_table
                    || self.table_needs_width(&blocks[..tables::end(blocks, 0)], width)
            }
            BlockKind::Code => {
                if let Some(scene) = block.diagram() {
                    return scene.width * (8.8 / self.style.graphics.diagram_size) > width;
                }
                let code = self.style.code;
                let capacity = ((width - 2.0 * code.x_pad) / (code.size * 0.602)).max(1.0) as usize;
                let mut long_lines = 0;
                block
                    .spans
                    .iter()
                    .flat_map(|span| span.text.lines())
                    .any(|line| {
                        let length = line.chars().count();
                        long_lines += usize::from(length > capacity + 2);
                        long_lines >= 2
                            || length > capacity + capacity / 2
                            || line
                                .split(|ch: char| ch != '_' && !ch.is_alphanumeric())
                                .any(|token| token.chars().count() > capacity - capacity / 5)
                    })
            }
            _ => false,
        }
    }

    fn measurement_width(&mut self, blocks: &'a [Block], indent: f64) -> f64 {
        let width = if self.columns.top.is_some() && self.would_span(blocks) {
            self.geometry.content()
        } else {
            self.flow_width()
        };
        width - indent
    }

    fn start_wide_band(&mut self) {
        // A single open note area can continue below the spanning block.
        // Keep the old break once notes have separate column positions.
        let separate = self.columns.left_end.is_some()
            && !self.columns.shared_notes
            && (self.columns.column_notes || self.note_height > 0.0);
        if separate {
            self.finish_notes();
        }
        self.y = self.y.max(self.columns.left_end.unwrap_or(self.y));
        self.columns.top = None;
        self.columns.left_end = None;
        self.columns.band_top = Some(self.y);
        if separate {
            self.start_page();
        }
    }

    fn end_wide_band(&mut self) {
        // Keep later references below the earlier notes, under the same rule.
        self.columns.shared_notes = self.note_height > 0.0 || !self.note_pending.is_empty();
        self.begin_columns();
    }

    fn wider_area(&self, x: f64, width: f64, indent: f64) -> (f64, f64) {
        use crate::document::DocumentStyle::{Corporate, Literary, Signature};
        if indent > 0.0
            || !matches!(
                self.settings.document_style,
                Some(Corporate | Literary | Signature)
            )
        {
            return (x, width);
        }
        let layout = &self.settings.layout;
        let limit = if self.settings.document_style == Some(Literary) {
            60.0
        } else {
            55.0
        };
        let left = if layout.left.is_none() {
            (self.geometry.left - limit).max(0.0)
        } else {
            0.0
        };
        let right = if layout.right.is_none() {
            (self.geometry.width - self.geometry.right - limit).max(0.0)
        } else {
            0.0
        };
        (x - left, width + left + right)
    }

    fn diagram_area(&self, x: f64, width: f64, diagram_width: f64, indent: f64) -> (f64, f64) {
        use crate::document::DocumentStyle::Literary;
        if self.settings.document_style == Some(Literary) && diagram_width > width {
            self.wider_area(x, width, indent)
        } else {
            (x, width)
        }
    }

    fn reading_width(&self, width: f64) -> f64 {
        width.min(self.style.measures.prose_width)
    }

    fn prose_metrics(&self, block: &Block) -> (Face, f64, f64, f64) {
        let quote = self.style.quote;
        let quoted = block.quote_depth > 0 && block.alert.is_none();
        let scale = if quoted { quote.scale } else { 1.0 };
        (
            self.body_face.with_emphasis(false, quoted && quote.italic),
            self.body_size * scale,
            self.body_line * scale * self.tuning.leading_scale(block),
            if block.quote_depth > 0 {
                quote.gap
            } else {
                0.0
            },
        )
    }

    fn alert_line(&self) -> f64 {
        self.body_line.max(12.0)
    }

    fn alert_lines<'b>(
        &mut self,
        blocks: &'b [Block],
        title: &'static str,
        width: f64,
    ) -> Vec<AlertLine<'b>> {
        let mut rows = Vec::new();
        if let Some(line) = self.typesetter.unwrapped(
            alert_title(self.alert_language, title),
            self.heading_face.with_emphasis(true, false),
            self.style.table.size,
        ) {
            rows.push(AlertLine {
                height: line_height(self.alert_line(), &line) + 2.0,
                line,
                source: blocks[0].source_start,
                marker: None,
                ink: Ink::Alert(title),
            });
        }
        for block in blocks {
            let indent = if block.marker.is_some() {
                self.style.list_indent
            } else {
                0.0
            };
            let lines = self.typesetter.prose_lines(
                &block.spans,
                self.body_face,
                self.body_size,
                (width - indent).max(1.0),
                0.0,
                0,
            );
            if let Some(row) = rows.last_mut()
                && block.alert.is_none()
            {
                row.height += self.body_line * 0.22;
            }
            for (i, mut line) in lines.into_iter().enumerate() {
                line.inset += indent;
                rows.push(AlertLine {
                    height: line_height(self.body_line, &line),
                    line,
                    source: block.source_start.filter(|_| i == 0),
                    marker: block.marker.as_deref().filter(|_| i == 0),
                    ink: Ink::Body,
                });
            }
        }
        rows
    }

    fn alert_notes(rows: &[AlertLine<'_>]) -> Vec<usize> {
        rows.iter()
            .flat_map(|row| &row.line.decorations)
            .filter_map(|mark| mark.footnote)
            .collect()
    }

    fn alert_opening(&mut self, rows: &[AlertLine<'_>]) -> f64 {
        let padding = 2.0 * self.style.quote.alert_padding;
        let height = padding + rows.iter().map(|row| row.height).sum::<f64>();
        let opening = if height <= (self.geometry.bottom - self.geometry.top) * 0.34 {
            rows
        } else {
            &rows[..rows.len().min(3)]
        };
        // The heading and the box must agree on both the rows and their notes.
        padding
            + opening.iter().map(|row| row.height).sum::<f64>()
            + self.new_notes_height(&Self::alert_notes(opening), self.note_height)
    }

    fn alert_block(
        &mut self,
        blocks: &[Block],
        title: &'static str,
        x: f64,
        width: f64,
        before: f64,
    ) {
        let quote = self.style.quote;
        let inset = quote.alert_padding + 2.5;
        let rows = self.alert_lines(
            blocks,
            title,
            (self.reading_width(width) - 2.0 * inset).max(1.0),
        );
        let opening = self.alert_opening(&rows);
        self.space_before(before, opening);
        let left = x - inset;
        let band_width = width + inset;
        let padding = 2.0 * quote.alert_padding;
        let mut remaining = rows.as_slice();
        while !remaining.is_empty() {
            let first = remaining.len() == rows.len();
            let minimum = if first { 2 } else { 1 };
            self.room(
                padding
                    + remaining
                        .iter()
                        .take(minimum)
                        .map(|row| row.height)
                        .sum::<f64>(),
            );
            let available = self.body_bottom() - self.y;
            let mut height = padding;
            let mut count = 0;
            for row in remaining {
                if count > 0 && height + row.height > available {
                    break;
                }
                height += row.height;
                count += 1;
            }
            // Keep the label with its first line and avoid a single closing line.
            let opening_count = minimum.min(count);
            while count > opening_count
                && (height
                    + self.new_notes_height(
                        &Self::alert_notes(&remaining[..count]),
                        self.note_height,
                    )
                    > available
                    || count + 1 == remaining.len() && count > opening_count + 1)
            {
                count -= 1;
                height -= remaining[count].height;
            }
            self.reserve_notes(Self::alert_notes(&remaining[..count]), height);
            // Leave the cut edges square when a callout continues in a new column or page.
            let radius = quote.alert_radius.min(height / 2.).min(band_width / 2.);
            let radii = [
                if first { radius } else { 0. },
                if count == remaining.len() { radius } else { 0. },
            ];
            let y = self.y;
            let band = |w, ink| Mark::Rect {
                x: left,
                y,
                w,
                h: height,
                ink,
                radii,
            };
            if quote.alert_tint {
                self.mark(band(band_width, Ink::AlertFill(title)));
            }
            self.mark(band(quote.rail.max(0.8), Ink::AlertRail(title)));
            self.y += quote.alert_padding;
            for row in &remaining[..count] {
                self.record_source(row.source, self.y, row.height);
                if let Some(marker) = row.marker
                    && let Some(label) = self.typesetter.unwrapped(marker, self.body_face, 10.0)
                {
                    self.line(x, self.y, row.height, label, Ink::Muted);
                }
                self.line(
                    x + row.line.inset,
                    self.y,
                    row.height,
                    row.line.clone(),
                    row.ink,
                );
                self.y += row.height;
            }
            self.y += quote.alert_padding;
            remaining = &remaining[count..];
            if !remaining.is_empty() {
                self.advance_flow();
            }
        }
        self.y += self.style.blocks.alert;
    }

    fn preceding_gap(&self, blocks: &[Block]) -> f64 {
        match blocks
            .iter()
            .rev()
            .find(|block| !matches!(block.kind, BlockKind::Footnote(_)))
        {
            Some(
                block @ Block {
                    kind: BlockKind::Heading(level),
                    ..
                },
            ) => self.heading_metrics(block, *level).after,
            Some(block) if matches!(block.kind, BlockKind::Text) => {
                self.prose_gap(block).max(self.block_gap(block))
            }
            Some(block) => self.block_gap(block),
            None => 0.0,
        }
    }

    fn block_gap(&self, block: &Block) -> f64 {
        let spacing = self.style.blocks;
        match block.kind {
            BlockKind::Text if block.alert.is_some() => spacing.alert,
            BlockKind::TableRow { .. } => spacing.table,
            BlockKind::Code if block.diagram().is_some() => spacing.diagram,
            BlockKind::Code => spacing.code,
            BlockKind::Math => spacing.formula,
            _ => 0.0,
        }
    }

    fn image(&self, span: &Span) -> Option<CGImage> {
        match &span.image {
            Some(ImageSource::Local(path)) => {
                if let Some(image) = self.local_images.borrow().get(path) {
                    return image.clone();
                }
                let image = crate::assets::local_image(path);
                self.local_images
                    .borrow_mut()
                    .insert(path.clone(), image.clone());
                image
            }
            Some(ImageSource::Remote(url)) => {
                self.remote_images.and_then(|images| images.image(url))
            }
            _ => None,
        }
    }

    fn image_layout(
        &mut self,
        block: &Block,
        span: &Span,
        image: &CGImage,
        width: f64,
        explicit_caption: bool,
    ) -> (f64, f64, Vec<Line>, f64) {
        let (w, h) = span.image_size(
            image.width() as f64,
            image.height() as f64,
            width,
            self.geometry.bottom - self.geometry.top,
        );
        let scale = self.tuning.image_scale(block);
        let (w, h) = (w * scale, h * scale);
        let pad = 5. * self.tuning.figure_gap(block);
        if explicit_caption {
            // The paragraph supplies the visible caption. The image mark
            // retains the original alternative text for PDF accessibility.
            return (w, h, Vec::new(), h + pad);
        }
        let caption = span.title.as_deref().unwrap_or(&span.text).trim();
        let graphics = self.style.graphics;
        let face = self
            .secondary_body_face
            .with_emphasis(false, graphics.caption_italic);
        let mut lines = self.typesetter.lines(
            &[plain(caption)],
            face,
            graphics.caption_size,
            self.reading_width(width),
        );
        // The Figure already supplies the description. Keep the visible
        // fallback searchable without announcing it a second time.
        if caption == span.text.trim() {
            for line in &mut lines {
                line.tag.role = crate::pdf::TextRole::Artifact;
            }
        }
        let caption_height = self.text_opening(
            &lines,
            graphics.caption_line,
            if lines.len() <= 3 { 3 } else { 2 },
        );
        (w, h, lines, h + pad + caption_height)
    }

    fn diagram_scale(&self, diagram: &diagram::Diagram, width: f64) -> f64 {
        let available =
            (self.geometry.bottom - self.geometry.top) * self.style.graphics.diagram_height;
        let max_scale = if diagram.kind == crate::mermaid::Kind::Flow {
            self.style.graphics.flow_scale
        } else {
            1.0
        };
        (width / diagram.width)
            .min(available / diagram.height)
            .min(max_scale)
    }

    fn math_needs_width(&mut self, block: &Block, width: f64) -> bool {
        // A display formula may shrink modestly in a column. A wider band
        // only helps if the page height isn't already the limiting factor.
        const MIN_SCALE: f64 = 0.80;
        let size = self.body_size * self.style.graphics.formula_scale;
        block.spans.iter().any(|span| {
            let Some(expression) = &span.math else {
                return false;
            };
            let face = self.body_face.with_emphasis(span.bold, span.italic);
            let graphic = self
                .typesetter
                .formula_graphic(&span.text, expression, face, size, true);
            graphic.width * MIN_SCALE.min(graphic.scale(None, self.typesetter.formula_height))
                > width
        })
    }

    fn math_area(&mut self, block: &Block, x: f64, width: f64, indent: f64) -> (f64, f64) {
        let wider = self.wider_area(x, width, indent);
        if wider.1 > width && self.math_needs_width(block, width) {
            wider
        } else {
            (x, width)
        }
    }

    fn math_lines(&mut self, block: &Block, width: f64) -> Vec<Line> {
        if block.spans.iter().any(|span| span.math.is_some()) {
            self.typesetter.layout(
                &block.spans,
                self.body_face,
                self.body_size * self.style.graphics.formula_scale,
                LineLayout {
                    wrap_width: Some(width),
                    display_math: true,
                    ..Default::default()
                },
            )
        } else {
            self.typesetter
                .lines(&block.spans, Face::Mono, self.body_size * 0.9, width)
        }
    }

    fn text_opening(&self, lines: &[Line], height: f64, count: usize) -> f64 {
        let opening = &lines[..count.min(lines.len())];
        let height = opening
            .iter()
            .map(|line| line_height(height, line))
            .sum::<f64>();
        let note = opening
            .iter()
            .flat_map(|line| &line.decorations)
            .filter_map(|decoration| decoration.footnote)
            .any(|number| {
                self.note_definitions.contains_key(&number) && !self.note_seen.contains(&number)
            });
        height
            + if note && self.note_lines.is_empty() {
                self.style.notes.gap + self.style.notes.line
            } else {
                0.0
            }
    }

    // Lookahead must include wrapped definitions before committing the
    // heading or introduction. Individual lines can still defer long notes.
    fn measured_opening(&mut self, lines: &[Line], height: f64, count: usize) -> f64 {
        let opening = &lines[..count.min(lines.len())];
        let notes: Vec<_> = opening
            .iter()
            .flat_map(|line| &line.decorations)
            .filter_map(|decoration| decoration.footnote)
            .collect();
        opening
            .iter()
            .map(|line| line_height(height, line))
            .sum::<f64>()
            + self.new_notes_height(&notes, self.note_height)
    }

    fn prose_gap(&self, block: &Block) -> f64 {
        if block.definition_term {
            self.paragraph_gap * 0.5
        } else if block.item {
            self.style.list_gap
        } else if block.quote_depth > 0 {
            self.paragraph_gap + self.style.quote_after
        } else if block.tracking.is_some_and(|t| t.value.is_none()) {
            self.paragraph_gap * self.gaps.paragraph * self.tuning.gap_scale(block)
        } else {
            self.paragraph_gap
        }
    }

    fn heading_metrics(&self, block: &Block, level: usize) -> crate::document_style::Heading {
        let mut metrics = self.style.headings[level - 1];
        if self.columns.refine && self.columns.top.is_some() && matches!(level, 2 | 3) {
            // Keep the type hierarchy but shorten the pause inside a narrow column.
            metrics.before *= 0.85;
        }
        let scale = if block.tracking.is_some_and(|t| t.value.is_none()) {
            self.gaps.heading * self.tuning.gap_scale(block)
        } else {
            1.
        };
        metrics.before *= scale;
        metrics.after *= scale;
        metrics
    }

    fn tracking(&self, previous: &[Block], block: &Block) -> i16 {
        if let Some(value) = block.tracking.and_then(|t| t.value) {
            return value;
        }
        if let Some(t) = self.tuning.tracking(block) {
            return t;
        }
        let spacing = self.settings.layout.body_spacing();
        if spacing != 0 && block.is_body_text(previous) {
            spacing
        } else {
            0
        }
    }

    fn column_edges(&self, block: &Block) -> bool {
        self.columns.refine
            && self.settings.layout.balance() < 2
            && self.columns.top.is_some()
            && !block.item
            && block.quote_depth == 0
            && block.alert.is_none()
            && !block.definition
            && !block.definition_term
            && block
                .spans
                .iter()
                .all(|s| s.image.is_none() && s.footnote.is_none() && s.math.is_none())
    }

    fn prose_opening(&mut self, preceding: &[Block], block: &Block) -> (f64, usize) {
        self.measure_prose_opening(preceding, block, None)
    }

    fn measure_prose_opening(
        &mut self,
        preceding: &[Block],
        block: &Block,
        after_lead: Option<Space>,
    ) -> (f64, usize) {
        let width = self.flow_width() - self.inset(block);
        if let Some((span, image)) = block
            .spans
            .first()
            .and_then(|span| self.image(span).map(|image| (span, image)))
        {
            let explicit = Block::has_figure_text(block, None);
            let mut height = self.image_layout(block, span, &image, width, explicit).3;
            if explicit {
                let (face, size, line, gap) = self.prose_metrics(block);
                let lines = self.typesetter.prose_lines(
                    &block.spans[1..],
                    face,
                    size,
                    self.reading_width(width),
                    0.0,
                    0,
                );
                height +=
                    gap + self.measured_opening(&lines, line, if lines.len() <= 3 { 3 } else { 2 });
            }
            return (height, 1);
        }
        let (face, size, line, quote_gap) = self.prose_metrics(block);
        let width = self.reading_width(width);
        let indent =
            paragraph_indent(self.style, self.body_size, preceding, block).min(width * 0.15);
        let lines = self
            .tuning
            .variant(block)
            .and_then(|v| v.at(width))
            .unwrap_or_else(|| {
                self.typesetter.prose_lines(
                    &block.spans,
                    face,
                    size,
                    width,
                    indent,
                    self.tracking(preceding, block),
                )
            });
        let before = quote_gap;
        let alert = if block.alert.is_some() {
            self.alert_line() + 3.0
        } else {
            0.0
        };
        // At maximum cohesion, keep a heading with its whole first
        // paragraph when it is short enough to move as a single unit.
        let mut count = prose_start(lines.len(), self.column_edges(block));
        if let Some(space) = after_lead
            && self.settings.layout.balance() == -2
            && block.tracking.is_some()
            && lines.len() <= 12
            && lines.len() > count
            && block
                .spans
                .iter()
                .all(|s| s.footnote.is_none() && s.math.is_none() && s.image.is_none())
        {
            let whole = self.measured_opening(&lines, line, lines.len());
            if whole <= 0.25 * space.page && whole + before + alert <= space.capacity {
                count = lines.len();
            }
        }
        (
            before + alert + self.measured_opening(&lines, line, count),
            lines.len(),
        )
    }

    fn symbol_paragraph(block: &Block) -> bool {
        block.quote_depth == 0
            && !block.item
            && matches!(block.kind, BlockKind::Text)
            && block
                .spans
                .iter()
                .all(|span| span.image.is_none() && span.math.is_none())
            && block
                .spans
                .iter()
                .flat_map(|span| span.text.chars())
                .all(|ch| !ch.is_alphanumeric())
            && block
                .spans
                .iter()
                .any(|span| span.text.chars().any(|ch| !ch.is_whitespace()))
    }

    fn compact_text_group(&mut self, blocks: &'a [Block], index: usize) -> Option<f64> {
        let block = &blocks[index];
        let next = blocks.get(index + 1)?;
        let follows = |other: &Block| {
            if block.task.is_some() {
                other.task.is_some()
                    && block.indent == other.indent
                    && block.quote_depth == other.quote_depth
            } else if block.quote_id.is_some() {
                block.quote_id == other.quote_id
                    && block.indent == other.indent
                    && matches!(other.kind, BlockKind::Text)
                    && other.alert.is_none()
                    && other.spans.iter().all(|span| span.image.is_none())
            } else {
                Self::symbol_paragraph(other)
            }
        };
        let start =
            if block.task.is_some() || block.quote_id.is_some() || Self::symbol_paragraph(block) {
                if index > 0 && follows(&blocks[index - 1]) {
                    return None;
                }
                index
            } else if Self::symbol_paragraph(next)
                && block
                    .spans
                    .last()
                    .is_some_and(|span| span.text.trim_end().ends_with(':'))
            {
                index + 1
            } else {
                return None;
            };
        if !follows(next) {
            return None;
        }
        let count = blocks[start..]
            .iter()
            .take(13)
            .take_while(|next| follows(next))
            .count();
        if !(2..13).contains(&count) {
            return None;
        }
        let end = start + count;
        let mut height = 0.0;
        for i in index..end {
            let (opening, lines) = self.prose_opening(&blocks[..i], &blocks[i]);
            if lines > 3 {
                return None;
            }
            height += opening + self.prose_gap(&blocks[i]);
        }
        if block.task.is_some() && matches!(blocks.get(end).map(|b| &b.kind), Some(BlockKind::Rule))
        {
            height += self.style.rule_space;
        }
        // Keep short checklists and quotes intact. Larger groups can flow
        // earlier when filling the page is more important.
        let limit = match self.settings.layout.balance() {
            -2 => 0.64,
            2 => 0.08,
            step => 0.32 - 0.06 * f64::from(step),
        };
        (height <= (self.geometry.bottom - self.geometry.top) * limit).then_some(height)
    }

    fn closing_section(&mut self, blocks: &'a [Block], space: Space) -> Option<f64> {
        let end = blocks.iter().take(17).position(|block| {
            matches!(block.kind, BlockKind::PageBreak) || self.forced_chapter(block)
        })?;
        let body = &blocks[..end];
        if !body.iter().any(|block| block.task.is_some()) {
            return None;
        }
        let mut sum = 0.0;
        let mut index = 0;
        while index < end {
            let block = &body[index];
            sum += match block.kind {
                BlockKind::Heading(level @ 3..=6) => {
                    let metrics = self.heading_metrics(block, level);
                    let width = self.flow_width() - self.inset(block);
                    let lines = self.heading_lines(block, metrics, width).lines;
                    metrics.before
                        + lines
                            .iter()
                            .map(|line| line_height(metrics.line, line))
                            .sum::<f64>()
                        + metrics.after
                }
                BlockKind::Text if block.spans.iter().all(|span| span.image.is_none()) => {
                    if let Some(title) = block.alert {
                        let count = alert_len(&body[index..]);
                        let width = self.reading_width(self.flow_width() - self.inset(block));
                        let inset = self.style.quote.alert_padding + 2.5;
                        let rows = self.alert_lines(
                            &body[index..index + count],
                            title,
                            (width - 2.0 * inset).max(1.0),
                        );
                        index += count - 1;
                        self.style.blocks.alert * 2.0 + self.alert_opening(&rows)
                    } else {
                        let (height, lines) = self.prose_opening(&body[..index], block);
                        if lines > 3 {
                            return None;
                        }
                        height + self.prose_gap(block)
                    }
                }
                BlockKind::Rule => self.style.rule_space,
                _ => return None,
            };
            index += 1;
        }
        // Score the body after reserving the same heading on either page.
        // A forced break already ends the checklist, so prefer keeping a
        // compact section together unless that would leave a large gap.
        let gap = space.available.max(0.0) / space.page;
        (sum <= space.capacity && gap.powi(2) + (sum / space.page).powi(2) < 0.5).then_some(sum)
    }

    fn list_item(block: &Block) -> bool {
        block.item
            && matches!(block.kind, BlockKind::Text)
            && block.alert.is_none()
            && block.spans.iter().all(|s| s.image.is_none())
    }

    fn group_space(&self, preceding: f64, before: f64) -> Space {
        let page = self.geometry.bottom - self.geometry.top;
        Space {
            groups: match self.settings.layout.balance() {
                1 => Groups::Fuller,
                2 => Groups::Fullest,
                _ => Groups::Standard,
            },
            weights: self
                .settings
                .style_id()
                .pagination(self.settings.layout.balance()),
            page,
            capacity: page - preceding - if preceding > 0.0 { before } else { 0.0 },
            available: self.body_bottom()
                - self.y
                - if self.y > self.flow_top() {
                    before
                } else {
                    0.0
                },
        }
    }

    // All lookahead slices end at the document end. Retain the measurements
    // across headings, the caption and the items themselves, even for long lists.
    fn list_opening(&mut self, blocks: &'a [Block], space: Space) -> f64 {
        let width = self.flow_width();
        let first = &blocks[0];
        let prior = self.prepared_list.as_ref().and_then(|list| {
            let index = list.suffix_len.checked_sub(blocks.len())?;
            (list.width == width && index < list.heights.len()).then_some(index)
        });
        if prior.is_none() {
            let items = blocks
                .iter()
                .take_while(|b| Self::list_item(b) && b.quote_depth == first.quote_depth);
            let mut heights = Vec::new();
            let mut shaped = Vec::new();
            let mut seen = HashSet::new();
            let mut note_height = 0.0;
            for item in items {
                let (face, size, line, before) = self.prose_metrics(item);
                let measure = self.reading_width(width - self.inset(item));
                let lines = self.typesetter.prose_lines(
                    &item.spans,
                    face,
                    size,
                    measure,
                    0.0,
                    self.tracking(&[], item),
                );
                let notes: Vec<_> = item
                    .spans
                    .iter()
                    .filter_map(|s| s.footnote)
                    .filter(|n| seen.insert(*n))
                    .collect();
                let extra = self.new_notes_height(&notes, note_height);
                note_height += extra;
                heights.push(
                    before
                        + lines.iter().map(|l| line_height(line, l)).sum::<f64>()
                        + extra
                        + self.prose_gap(item),
                );
                shaped.push(lines);
            }
            // A trailing gap never has to fit at the foot of a page.
            if let Some(last) = heights.last_mut() {
                *last -= self.style.list_gap;
            }
            self.prepared_list = Some(PreparedList {
                suffix_len: blocks.len(),
                lines: shaped,
                width,
                heights,
                has_notes: !seen.is_empty(),
            });
        }
        let list = self.prepared_list.as_ref().unwrap();
        let prior = prior.unwrap_or(0);
        let remaining = &list.heights[prior..];
        let at_top = self.y == self.flow_top() && space.capacity == space.page;
        let capacity = if prior == 0 && !list.has_notes && space.prefers_split(remaining) {
            space.available
        } else {
            space.capacity
        };
        let mut keep =
            space
                .groups
                .keep_height(remaining, if at_top { 0 } else { prior }, capacity);
        if remaining.len() >= 2 && (blocks[1].indent > first.indent || blocks[1].marker.is_none()) {
            let pair = remaining[0] + remaining[1];
            if pair <= capacity {
                keep = keep.max(pair);
            }
        }
        if keep > 0.0 {
            keep
        } else {
            let (_, _, line, before) = self.prose_metrics(first);
            let lines = &list.lines[prior];
            before + self.text_opening(lines, line, if lines.len() <= 3 { 3 } else { 2 })
        }
    }

    // Compare complete short sections at the end, using the actual heading
    // metrics and paragraph gaps. Never pull content across a forced break.
    fn final_sections(&mut self, blocks: &'a [Block], space: Space, heading: f64) -> Option<f64> {
        if self.columns.top.is_some()
            || space.available <= heading
            || space.available >= space.page / 3.0
            || blocks.len() > 18
        {
            return None;
        }
        let mut first = None;
        let mut total = heading;
        let mut gap = 0.0;
        let mut has_body = false;
        for (i, block) in blocks.iter().enumerate().skip(1) {
            if block.item
                || block.quote_depth != 0
                || block.indent != 0
                || block.alert.is_some()
                || block.definition
                || block.definition_term
                || block
                    .spans
                    .iter()
                    .any(|s| s.image.is_some() || s.footnote.is_some())
            {
                return None;
            }
            match block.kind {
                BlockKind::Heading(_) if self.forced_chapter(block) => return None,
                BlockKind::Heading(_) if has_body => {
                    first.get_or_insert(total - gap);
                    total += self.opening_height(&blocks[i..=i], space, gap);
                    gap = 0.0;
                    has_body = false;
                }
                BlockKind::Text => {
                    let (height, lines) = self.prose_opening(&blocks[..i], block);
                    if lines > 3 {
                        return None;
                    }
                    gap = self.prose_gap(block);
                    total += height + gap;
                    has_body = true;
                }
                BlockKind::Rule if has_body => {
                    // A separator travels with the following section.
                    first.get_or_insert(total - gap);
                    total += self.style.rule_space;
                    gap = self.style.rule_space;
                }
                BlockKind::Footnote(_) => continue,
                _ => return None,
            }
            if total - gap > space.capacity {
                return None;
            }
        }
        let total = total - gap;
        (has_body && self.ending_space(space).move_ending(first?, total, true)).then_some(total)
    }

    fn ending_space(&self, mut space: Space) -> Space {
        let base = self.settings.style_id().pagination(0);
        space.weights = space.weights.at_document_end(base);
        space
    }

    // Only inspect a bounded suffix of ordinary, short paragraphs. Avoid
    // remeasuring long prose or interfering with columns, notes and lead-ins.
    fn ending_height(&mut self, blocks: &'a [Block], index: usize, space: Space) -> Option<f64> {
        if space.capacity != space.page
            || space.available >= space.page / 3.0
            || self.columns.top.is_some()
        {
            return None;
        }
        // A section can end in a single stray line too. Footnote definitions
        // consume no body space here, their references already reserved it.
        let tail = &blocks[index..];
        let end = tail
            .iter()
            .take(9)
            .position(|b| {
                matches!(
                    b.kind,
                    BlockKind::Heading(_) | BlockKind::PageBreak | BlockKind::Footnote(_)
                )
            })
            .unwrap_or(tail.len());
        let tail = &tail[..end];
        if !(2..=8).contains(&tail.len())
            || tail.iter().any(|b| {
                !matches!(b.kind, BlockKind::Text)
                    || b.item
                    || b.quote_depth > 0
                    || b.alert.is_some()
                    || b.definition
                    || b.definition_term
                    || b.spans
                        .iter()
                        .any(|s| s.image.is_some() || s.footnote.is_some())
            })
        {
            return None;
        }
        let mut first = 0.0;
        let mut total = 0.0;
        for (i, block) in tail.iter().enumerate() {
            let (height, lines) = self.prose_opening(&blocks[..index + i], block);
            if lines > 3 {
                return None;
            }
            if i == 0 {
                first = height + self.prose_gap(block);
            } else {
                total += self.prose_gap(&tail[i - 1]);
            }
            total += height;
        }
        let last = index + end == blocks.len();
        let space = if last && self.settings.layout.balance() > 0 {
            // A trailing gap need not fit below the last line on a page.
            // Count only the portion of it that fits when scoring this break.
            first = first.min(space.available.max(first - self.prose_gap(&tail[0])));
            self.ending_space(space)
        } else {
            space
        };
        space.move_ending(first, total, last).then_some(total)
    }

    fn text_group_height(
        &mut self,
        blocks: &'a [Block],
        index: usize,
        space: Space,
    ) -> Option<f64> {
        let block = &blocks[index];
        if Self::list_item(block) {
            return Some(self.list_opening(&blocks[index..], space));
        }
        if block.spans.len() > 1 && Block::has_figure_text(block, None) {
            return Some(self.prose_opening(&blocks[..index], block).0);
        }
        if let Some(next) = blocks.get(index + 1)
            && Block::image_caption(block, next)
            && let Some(image) = self.image(&block.spans[0])
        {
            let width = self.flow_width() - self.inset(block);
            let explicit = Block::has_figure_text(block, Some(next));
            let (_, _, lines, height) =
                self.image_layout(block, &block.spans[0], &image, width, explicit);
            let (caption, count) = self.prose_opening(&blocks[..=index], next);
            let combined = height
                + if explicit {
                    0.0
                } else {
                    6.0 * self.tuning.figure_gap(block)
                }
                + caption;
            if lines.len() <= 3 && (explicit || count <= 2) && combined <= space.capacity {
                return Some(combined);
            }
        }
        if index > 0
            && Block::image_caption(&blocks[index - 1], block)
            && (Block::has_figure_text(&blocks[index - 1], Some(block))
                || self.prose_opening(&blocks[..index], block).1 <= 2)
        {
            return None;
        }
        if let Some(keep) = self
            .compact_text_group(blocks, index)
            .or_else(|| self.ending_height(blocks, index, space))
        {
            return Some(keep);
        }
        let next = blocks.get(index + 1)?;
        let definition = block.definition_term && next.definition;
        let intro = !block.item
            && !block.definition
            && !block.definition_term
            && block.alert.is_none()
            && !block.spans.iter().any(|span| span.image.is_some())
            && block.quote_depth == next.quote_depth;
        let colon = intro
            && block
                .spans
                .iter()
                .rev()
                .map(|span| span.text.trim_end())
                .find(|text| !text.is_empty())
                .is_some_and(|text| text.ends_with(':'));
        let label = intro
            && block
                .spans
                .iter()
                .all(|s| s.bold || s.text.trim().is_empty())
            && block
                .spans
                .iter()
                .map(|s| s.text.chars().count())
                .sum::<usize>()
                <= 90;
        // A heading can introduce a group with two short paragraphs. Look
        // through the second one before placing the first at the page foot.
        let leads_group = (label || colon || space.capacity < space.page)
            && !next.item
            && blocks.get(index + 2).is_some_and(|b| {
                Self::list_item(b) || matches!(b.kind, BlockKind::TableRow { header: true, .. })
            });
        // The column balancer owns the two-column path. Apply the same
        // editorial relationships locally while it measures each opening.
        let column_pair =
            self.columns.width.is_some() && intro && fine::connection(block, next) >= 65;
        let related = match next.kind {
            BlockKind::Text => {
                column_pair
                    || next.item
                    || colon
                    || label
                    || leads_group
                    || next.spans.first().is_some_and(|s| s.image.is_some())
            }
            BlockKind::Math | BlockKind::TableRow { header: true, .. } => true,
            BlockKind::Code => colon || label || column_pair,
            _ => false,
        };
        if !(definition || intro && related) {
            return None;
        }
        let (height, lines) = self.prose_opening(&blocks[..index], block);
        if !(1..=3).contains(&lines) {
            return None;
        }
        let gap = self.prose_gap(block);
        let before = height + gap;
        let opening = if Self::list_item(next) {
            self.list_opening(&blocks[index + 1..], space.after(before))
        } else if matches!(next.kind, BlockKind::Text) && next.alert.is_none() {
            if leads_group {
                self.text_group_height(blocks, index + 1, space.after(before))
                    .unwrap_or_else(|| self.prose_opening(&blocks[..index + 1], next).0)
            } else {
                self.prose_opening(&blocks[..index + 1], next).0
            }
        } else {
            self.opening_height(&blocks[index + 1..], space.after(before), gap)
        };
        let total = before + opening;
        if column_pair && !label && !colon && !next.item && total > space.page * 0.3 {
            return None;
        }
        (total <= self.geometry.bottom - self.geometry.top).then_some(total)
    }

    fn opening_height(&mut self, blocks: &'a [Block], space: Space, mut previous_gap: f64) -> f64 {
        let mut total = 0.0;
        for (index, block) in blocks.iter().enumerate() {
            let indent = self.inset(block);
            let width = self.measurement_width(&blocks[index..], indent);
            let gap = (self.block_gap(block) - previous_gap).max(0.0);
            let opening = match block.kind {
                BlockKind::Footnote(_) => continue,
                BlockKind::PageBreak | BlockKind::Contents { .. } | BlockKind::Title(_) => break,
                BlockKind::Heading(_) if self.forced_chapter(block) => break,
                BlockKind::Heading(level) => {
                    let metrics = self.heading_metrics(block, level);
                    let lines = self.heading_lines(block, metrics, width).lines;
                    total += (metrics.before - previous_gap).max(0.0)
                        + self.measured_opening(&lines, metrics.line, lines.len())
                        + metrics.after;
                    previous_gap = metrics.after;
                    if total > self.geometry.bottom - self.geometry.top {
                        break;
                    }
                    continue;
                }
                BlockKind::Rule => {
                    total += self.style.rule_space;
                    continue;
                }
                BlockKind::Text
                    if block.alert.is_some()
                        && !block.spans.iter().any(|span| span.image.is_some()) =>
                {
                    let next = &blocks[index..index + alert_len(&blocks[index..])];
                    let inset = self.style.quote.alert_padding + 2.5;
                    let rows = self.alert_lines(
                        next,
                        block.alert.unwrap(),
                        (self.reading_width(width) - 2.0 * inset).max(1.0),
                    );
                    self.alert_opening(&rows)
                }
                BlockKind::Text => {
                    let remaining = space.after(total + gap);
                    self.text_group_height(blocks, index, remaining)
                        .unwrap_or_else(|| {
                            self.measure_prose_opening(&blocks[..index], block, Some(remaining))
                                .0
                        })
                }
                BlockKind::Math => {
                    let (_, width) =
                        self.math_area(block, self.geometry.left + indent, width, indent);
                    let lines = self.math_lines(block, width);
                    self.text_opening(&lines, self.body_line, lines.len())
                }
                BlockKind::Code => {
                    if let Some(scene) = block.diagram() {
                        let (_, width) = self.diagram_area(
                            self.geometry.left + indent,
                            width,
                            scene.width,
                            indent,
                        );
                        let diagram = diagram::Diagram::prepare(
                            scene.clone(),
                            &mut self.typesetter,
                            self.secondary_body_face,
                            self.style.graphics.diagram_size,
                        );
                        diagram.height * self.diagram_scale(&diagram, width)
                    } else {
                        let code = self.style.code;
                        let lines = self
                            .typesetter
                            .code_lines(&block.spans, width - 2.0 * code.x_pad);
                        self.code_opening(&lines, block.language.is_some())
                    }
                }
                BlockKind::TableRow { .. } => {
                    let rows = &blocks[index..tables::end(blocks, index)];
                    let (_, width) =
                        self.table_area(rows, self.geometry.left + indent, width, indent);
                    self.table_opening_height(rows, width, space.after(total + gap))
                }
            };
            return total + gap + opening;
        }
        total
    }

    fn placed_page(
        &mut self,
        block: &Block,
        headings: &[Heading],
        scope: Range<usize>,
        generated: &mut GeneratedPages,
        filename: &str,
    ) {
        self.block_start = None;
        self.quote_rails.clear();
        if let BlockKind::Title(part) = &block.kind {
            if !self.pages.last().unwrap().0.is_empty() || self.note_height > 0.0 {
                self.start_page();
            }
            while self.note_height > 0.0 {
                self.start_page();
            }
            let start = self.pages.len() - 1;
            self.record_source(block.source_start, self.geometry.top, self.body_line);
            let cover = self.settings.title(*part);
            self.render_placed_title(cover, filename);
            generated.titles.push((start..self.pages.len(), *part));
            return;
        }
        let before = self.pages.len() - 1;
        let marks = self.pages[before].0.len();
        let top = self.y;
        let pages = self.contents(headings, scope, Some(block));
        for page in pages {
            let first = page == before;
            let start = if first { top } else { self.geometry.top };
            let end = if page + 1 == self.pages.len() {
                self.y
            } else {
                self.geometry.bottom
            };
            generated.regions.push((page, start..end));
            *generated.placed_contents.entry(page).or_default() +=
                self.pages[page].0.len() - if first { marks } else { 0 };
        }
    }

    fn render_placed_title(&mut self, cover: &crate::document::TitlePage, filename: &str) {
        if cover.imported().is_none() {
            if cover.title.trim().is_empty()
                && cover.subtitle.trim().is_empty()
                && cover.details.trim().is_empty()
            {
                self.title_page(&crate::document::TitlePage {
                    title: filename.into(),
                    ..Default::default()
                });
            } else {
                self.title_page(cover);
            }
        }
    }

    fn title_page(&mut self, cover: &crate::document::TitlePage) {
        let design = self.style.cover;
        let bold = self.style.headings[0].bold;
        let mut rows: Vec<(Option<Line>, f64, Ink)> = Vec::new();
        for (level, text, face, size, height, gap, ink) in [
            (
                1,
                &cover.title,
                self.heading_face.with_emphasis(bold, false),
                design.title,
                design.title + 7.0,
                0.0,
                if self.style.accent_levels > 0 {
                    Ink::Accent
                } else {
                    Ink::Body
                },
            ),
            (
                0,
                &cover.subtitle,
                self.body_face,
                design.subtitle,
                design.subtitle + 6.0,
                design.subtitle_gap,
                if self.style.muted_subtitle {
                    Ink::Muted
                } else {
                    Ink::Body
                },
            ),
            (
                0,
                &cover.details,
                self.metadata_face,
                design.details,
                design.details + 7.0,
                design.details_gap,
                Ink::Muted,
            ),
        ] {
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            if !rows.is_empty() {
                rows.push((None, gap, ink));
            }
            for paragraph in text.lines() {
                if paragraph.trim().is_empty() {
                    rows.push((None, height, ink));
                } else {
                    for (i, mut line) in self
                        .typesetter
                        .lines(&[plain(paragraph)], face, size, self.geometry.content())
                        .into_iter()
                        .enumerate()
                    {
                        line.tag = crate::pdf::TextTag::new(level, i > 0);
                        line.tag.member = crate::pdf::Member::FrontMatter;
                        let height = line_height(height, &line);
                        rows.push((Some(line), height, ink));
                    }
                }
            }
        }
        let height: f64 = rows.iter().map(|(_, height, _)| height).sum();
        self.y =
            (self.geometry.height * design.height_fraction - height / 2.0).max(self.geometry.top);
        if self.style.section_rule > 0.0 && !rows.is_empty() && self.y >= self.geometry.top + 16.0 {
            self.pages.last_mut().unwrap().header_rule(
                self.geometry,
                self.y - 16.0,
                self.style.section_rule,
            );
        }
        for (line, height, ink) in rows {
            if let Some(line) = line {
                self.room(height);
                let (offset, width) = line.horizontal_ink();
                let x = if design.centered {
                    (self.geometry.left + self.geometry.right - width) / 2.0 - offset
                } else {
                    self.geometry.left
                };
                self.line(x, self.y, height, line, ink);
            }
            self.y += height;
        }
    }

    fn mark(&mut self, mut mark: Mark) {
        // Blocks keep local x coordinates when they continue in the next column.
        if self.columns.left_end.is_some() {
            match &mut mark {
                Mark::Text { x, .. }
                | Mark::Rect { x, .. }
                | Mark::Image { x, .. }
                | Mark::Diagram { x, .. }
                | Mark::Destination { x, .. }
                | Mark::NoteDestination { x, .. } => *x += self.flow_width() + COLUMN_GAP,
                Mark::Jump { .. } | Mark::ChapterDestination { .. } => {}
            }
        }
        let page = self.pages.last_mut().unwrap();
        page.3.mark(
            &mark,
            &self.columns,
            self.geometry.top,
            self.body_line + self.paragraph_gap.max(self.body_line),
        );
        page.0.push(mark);
    }

    fn begin_columns(&mut self) {
        if self.columns.width.is_some() {
            self.columns.top = Some(self.y);
            self.columns.band_top = Some(self.y);
        }
    }

    fn flow_top(&self) -> f64 {
        self.columns.band_top.unwrap_or(self.geometry.top)
    }

    fn flow_width(&self) -> f64 {
        if self.columns.top.is_some() {
            self.columns.width.unwrap()
        } else {
            self.geometry.content()
        }
    }

    fn flow_index(&self) -> (usize, bool) {
        (self.pages.len(), self.columns.left_end.is_some())
    }

    fn advance_flow(&mut self) {
        self.advance_flow_for(0.0);
    }

    fn advance_flow_for(&mut self, opening: f64) {
        if let Some(top) = self.columns.top
            && self.columns.left_end.is_none()
        {
            if !self.columns.shared_notes {
                self.columns.column_notes = self.note_height > 0.0;
                self.finish_notes();
            }
            self.columns.left_end = Some(self.y);
            self.y = top;
            if !self.columns.shared_notes {
                self.fill_notes(opening);
            }
        } else {
            self.start_page_for(opening);
        }
    }

    fn start_section(&mut self) {
        self.pages.last_mut().unwrap().2 = true;
        self.start_page();
    }

    fn start_page(&mut self) {
        self.start_page_for(0.0);
    }

    fn start_page_for(&mut self, opening: f64) {
        self.finish_notes();
        self.pages.push(Page::default());
        self.y = self.geometry.top;
        self.columns.top = self.columns.top.map(|_| self.y);
        self.columns.left_end = None;
        self.columns.band_top = self.columns.top;
        self.columns.column_notes = false;
        // A continuation retains the width at which its lines were shaped.
        self.columns.shared_notes = !self.note_pending.is_empty()
            && (self.columns.shared_notes
                || self.columns.width.is_some() && self.columns.top.is_none());
        self.fill_notes(opening);
    }

    fn body_bottom(&self) -> f64 {
        let bottom = self.note_top();
        if self.columns.top.is_some()
            && self.columns.left_end.is_none()
            && let Some((page, limit)) = self.columns.balance_limit
            && page == self.pages.len() - 1
        {
            let top = if self.columns.refine {
                self.flow_top()
            } else {
                0.
            };
            return bottom.min(top + limit);
        }
        bottom
    }

    fn note_top(&self) -> f64 {
        self.geometry.bottom - self.note_height
    }

    fn space_before(&mut self, gap: f64, opening: f64) {
        let transition =
            self.columns.refine && self.columns.width.is_some() && self.columns.top.is_none();
        let before = if self.y > self.flow_top() || transition && self.y > self.geometry.top {
            gap
        } else {
            0.0
        };
        if !self.room(before + opening) {
            self.y += before;
        }
    }

    fn room(&mut self, height: f64) -> bool {
        let mut moved = false;
        while self.y + height > self.body_bottom() {
            if self.y > self.flow_top() {
                let missing = self.y + height - self.body_bottom();
                self.shortfall.get_or_insert(missing);
                self.advance_flow_for(height);
            } else if self.body_bottom() < self.note_top() && self.y + height <= self.note_top() {
                // An intact group at the top outranks optional column balancing.
                self.columns.balance_limit = None;
                break;
            } else if (self.flow_top() > self.geometry.top
                || self.columns.shared_notes && self.note_height > 0.0)
                && self.y + height > self.note_top()
            {
                // A tall block cannot fit below a title or above full-width notes.
                self.start_page_for(height);
            } else if self.note_height > 0.0 && self.y + height > self.note_top() {
                self.advance_flow_for(height);
            } else {
                break;
            }
            moved = true;
        }
        moved
    }

    fn reserve_notes(&mut self, notes: impl IntoIterator<Item = usize>, main_height: f64) {
        for number in notes {
            if !self.note_seen.insert(number) {
                continue;
            }
            let Some(spans) = self.note_definitions.get(&number) else {
                continue;
            };
            let lines = self.layout_note(number, spans);
            // An earlier continuation may have filled its allowance, but a
            // new reference still owns the first line of its own note.
            let mut earlier = std::mem::take(&mut self.note_pending);
            self.note_pending.push_back(PendingNote {
                number,
                lines: lines.into(),
                inset: self.note_inset(number),
                start: true,
            });
            self.fill_notes(main_height);
            earlier.append(&mut self.note_pending);
            self.note_pending = earlier;
        }
    }

    fn layout_note(&mut self, number: usize, spans: &[Span]) -> Vec<Line> {
        let notes = self.note_style();
        let mut entry = Vec::new();
        if !notes.hang {
            entry.push(Span {
                link: Some(format!("#linje-reference-{number}")),
                ..plain(self.note_label(number))
            });
            entry.push(plain("  "));
        }
        entry.extend_from_slice(spans);
        // Empty definitions remain a navigable destination while typing.
        if entry.iter().all(|s| s.text.is_empty()) {
            entry.push(plain(" "));
        }
        let inset = self.note_inset(number);
        let normal_limit = self
            .typesetter
            .formula_height
            .replace(((self.geometry.bottom - self.geometry.top) * 0.34 - 24.0).max(8.0));
        let lines = self.typesetter.lines(
            &entry,
            self.body_face,
            notes.size,
            self.reading_width(self.flow_width()) - inset,
        );
        self.typesetter.formula_height = normal_limit;
        lines
    }

    fn new_notes_height(&mut self, numbers: &[usize], existing: f64) -> f64 {
        let limit = (self.geometry.bottom - self.geometry.top) * 0.34;
        let mut height = existing;
        let mut seen = HashSet::new();
        for &number in numbers {
            if self.note_seen.contains(&number) || !seen.insert(number) {
                continue;
            }
            let Some(spans) = self.note_definitions.get(&number) else {
                continue;
            };
            let lines = self.layout_note(number, spans);
            for (index, line) in lines.iter().enumerate() {
                let gap = if height == 0.0 {
                    self.style.notes.gap
                } else if index == 0 {
                    self.style.notes.spacing
                } else {
                    0.0
                };
                let next = height + gap + line_height(self.style.notes.line, line);
                if index > 0 && next > limit
                    || index >= 2
                        && index + 2 == lines.len()
                        && next + line_height(self.style.notes.line, &lines[index + 1]) > limit
                {
                    break;
                }
                height = next;
            }
        }
        height - existing
    }

    fn fill_notes(&mut self, main_height: f64) {
        let mut body = self.y + main_height;
        if self.columns.shared_notes
            && let Some(left) = self.columns.left_end
        {
            body = body.max(left);
        }
        let limit =
            ((self.geometry.bottom - self.geometry.top) * 0.34).min(self.geometry.bottom - body);
        let at_start = body == self.flow_top();
        let flow_height = self.geometry.bottom - self.flow_top();
        while let Some(note) = self.note_pending.front_mut() {
            let Some(line) = note.lines.front() else {
                self.note_pending.pop_front();
                continue;
            };
            let notes = self.style.notes;
            let height = line_height(notes.line, line);
            let gap = if self.note_lines.is_empty() {
                notes.gap
            } else if note.start {
                notes.spacing
            } else {
                0.0
            };
            let next = self.note_height + gap + height;
            // Keep the last pair together only if the current fragment is
            // already substantial. Even a one-line note area must make progress.
            if note.lines.len() == 2
                && !note.start
                && self.note_lines.len() >= 2
                && self
                    .note_lines
                    .last()
                    .is_some_and(|(number, ..)| number.is_none())
                && next + line_height(notes.line, &note.lines[1]) > limit
            {
                break;
            }
            if next > limit
                && !(note.start && next <= self.geometry.bottom - body)
                && !(at_start && self.note_lines.is_empty() && gap + height <= flow_height)
            {
                break;
            }
            let line = note.lines.pop_front().unwrap();
            let number = std::mem::take(&mut note.start).then_some(note.number);
            self.note_lines.push((number, line, gap, note.inset));
            self.note_height = next;
        }
    }

    fn finish_notes(&mut self) {
        if self.note_lines.is_empty() {
            return;
        }
        self.pages
            .last_mut()
            .unwrap()
            .3
            .footnotes(&self.columns, self.note_height);
        // Shared notes always start at the left margin, even if the final
        // reference was in the right column.
        let column = self.columns.left_end;
        if self.columns.shared_notes {
            self.columns.left_end = None;
        }
        let mut y = self.note_top();
        self.note_rule(y);
        for (number, line, gap, inset) in std::mem::take(&mut self.note_lines) {
            y += gap;
            y += self.place_note_line(number, line, y, inset);
        }
        self.note_height = 0.0;
        self.columns.left_end = column;
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, ink: Ink) {
        self.mark(Mark::Rect {
            x,
            y,
            w,
            h,
            ink,
            radii: [0.; 2],
        });
    }

    fn line(&mut self, x: f64, y: f64, height: f64, line: Line, ink: Ink) {
        self.record_source(line.source, y, height);
        let baseline = y + (height + line.ascent - line.descent) / 2.0;
        self.mark(Mark::Text {
            x,
            baseline,
            line,
            ink,
        });
    }

    fn record_source(&mut self, source: Option<usize>, y: f64, height: f64) {
        let page = self.pages.len() - 1;
        let right_column = self.columns.left_end.is_some();
        if let Some(mut source) = source {
            let last = self.source_positions.last();
            if let Some(start) = self.block_start.take()
                && last.is_none_or(|anchor| start > anchor.offset)
            {
                source = start;
            }
            let band_top = self.flow_top();
            if last.is_some_and(|anchor| {
                source <= anchor.offset
                    || (page == anchor.position.page
                        && band_top == anchor.band_top
                        && right_column == anchor.right_column
                        && y <= anchor.position.y)
            }) {
                return;
            }
            self.source_positions.push(SourceAnchor {
                offset: source,
                position: PagePosition { page, y },
                height: height as f32,
                right_column,
                band_top,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text_block(
        &mut self,
        spans: &[Span],
        face: Face,
        size: f64,
        height: f64,
        before: f64,
        after: f64,
        x: f64,
        width: f64,
        ink: Ink,
        marker: Option<&str>,
        first_indent: f64,
        prose: Prose,
    ) {
        let mut lines = prose
            .variant
            .as_ref()
            .and_then(|v| v.at(width))
            .unwrap_or_else(|| {
                self.typesetter.prose_lines(
                    spans,
                    face,
                    size,
                    width,
                    first_indent.min(width * 0.15),
                    prose.tracking,
                )
            });
        if lines.is_empty() {
            return;
        }
        if let Some(fill) = prose.fill
            && self.typesetter.fill_lines(spans, &mut lines, prose.tracking, fill)
            // Paragraph-wide tracking already counts this block once.
            && prose.tracking == self.settings.layout.body_spacing()
        {
            self.expanded_paragraphs += 1;
        }
        let mut opening_height =
            self.measured_opening(&lines, height, prose_start(lines.len(), prose.column_edges));
        let mut edge = if prose.column_edges { 3 } else { 2 };
        if prose.keep_short && lines.len() >= 4 {
            // A stronger preference for intact paragraphs also protects more
            // lines at either end when a long paragraph has to break.
            let (limit, preferred, fraction) = if self.settings.layout.balance() == -1 {
                (6, 3, 0.35)
            } else {
                (20, 4, 0.60)
            };
            let max_keep = (self.geometry.bottom - self.geometry.top) * fraction;
            if lines.len() <= limit {
                let whole = self.measured_opening(&lines, height, lines.len());
                if whole <= max_keep {
                    opening_height = whole;
                }
            } else {
                let start = self.measured_opening(&lines, height, preferred);
                let end =
                    self.measured_opening(&lines[lines.len() - preferred..], height, preferred);
                if start.max(end) <= max_keep {
                    opening_height = start;
                    edge = preferred;
                }
            }
        }
        if !self.room(before + opening_height) {
            self.y += before;
        }
        self.flow_lines(lines, height, x, ink, marker, edge, prose.break_line);
        self.y += after;
    }

    fn text_lines(
        &mut self,
        lines: Vec<Line>,
        height: f64,
        x: f64,
        ink: Ink,
        marker: Option<&str>,
    ) {
        self.flow_lines(lines, height, x, ink, marker, 2, None);
    }

    #[allow(clippy::too_many_arguments)]
    fn flow_lines(
        &mut self,
        lines: Vec<Line>,
        height: f64,
        x: f64,
        ink: Ink,
        marker: Option<&str>,
        edge: usize,
        break_line: Option<usize>,
    ) {
        let count = lines.len();
        let flow = self.flow_index();
        let mut lines = lines.into_iter();
        let mut first = true;
        while let Some(mut line) = lines.next() {
            if let Some(at) = break_line
                && at >= edge
                && at + edge <= count
                && count - lines.len() - 1 == at
                && self.flow_index() == flow
            {
                self.advance_flow();
            }
            line.tag.continued |= !first;
            let current = line_height(height, &line);
            let next = lines.as_slice().first();
            let keep_next = lines.len() == 1
                || line.ends_with_hyphen()
                || self.code_width.is_some()
                    && line.inset == 0.0
                    && next.is_some_and(|next| next.inset > 0.0);
            // Only ordinary paragraphs without notes use a larger edge.
            let main_height = if edge > 2 && lines.len() + 1 == edge {
                current
                    + lines
                        .as_slice()
                        .iter()
                        .map(|l| line_height(height, l))
                        .sum::<f64>()
            } else {
                current
                    + next
                        .filter(|_| keep_next)
                        .map_or(0.0, |line| line_height(height, line))
            };
            let notes: Vec<_> = line.decorations.iter().filter_map(|d| d.footnote).collect();
            // Reserve the real cost even when an earlier note already paid
            // for the separator. Keep a closing pair and its references together.
            let extra = if !notes.is_empty()
                || keep_next
                    && next.is_some_and(|line| {
                        line.decorations.iter().any(|mark| mark.footnote.is_some())
                    }) {
                let mut numbers = notes.clone();
                if keep_next && let Some(next) = next {
                    numbers.extend(next.decorations.iter().filter_map(|d| d.footnote));
                }
                self.new_notes_height(&numbers, self.note_height)
            } else {
                0.0
            };
            self.room(main_height + extra);
            // A wrapped note on the first line must not consume the space
            // already promised to the rest of the paragraph opening.
            let protected = if first && !notes.is_empty() {
                let count = if lines.len() == 2 { 2 } else { 1 };
                current
                    + lines
                        .as_slice()
                        .iter()
                        .take(count)
                        .map(|l| line_height(height, l))
                        .sum::<f64>()
            } else {
                main_height
            };
            self.reserve_notes(notes, protected);
            if let Some(width) = self.code_width {
                self.rect(x - self.style.code.x_pad, self.y, width, current, Ink::Code);
                self.rect(
                    x - self.style.code.x_pad,
                    self.y,
                    self.style.code.rail,
                    current,
                    Ink::Rule,
                );
            }
            for rail in self.quote_rails.clone() {
                self.rect(rail, self.y, self.style.quote.rail, current, Ink::QuoteRail);
            }
            if first
                && let Some(marker) = marker
                && let Some(mut label) = self.typesetter.single(marker, self.body_face, 10.0, 100.0)
            {
                if let crate::pdf::Member::Body(depth) = line.tag.member {
                    label.tag.member = crate::pdf::Member::Label(depth);
                }
                self.line(
                    x - label.width - 7.0,
                    self.y + 0.75,
                    current,
                    label,
                    Ink::Muted,
                );
            }
            self.line(x + line.inset, self.y, current, line, ink);
            self.y += current;
            first = false;
        }
    }

    fn code_opening(&self, lines: &[Line], label: bool) -> f64 {
        let code = self.style.code;
        let padding = 2.0 * code.y_pad + if label { code.line } else { 0.0 };
        if lines.len() <= 12 {
            let whole = padding + self.text_opening(lines, code.line, lines.len());
            let threshold = 0.36;
            if whole <= (self.geometry.bottom - self.geometry.top) * threshold {
                return whole;
            }
        }
        padding + self.text_opening(lines, code.line, 4)
    }

    fn code_block(&mut self, block: &Block, x: f64, width: f64, before: f64) {
        let code = self.style.code;
        let lines = self
            .typesetter
            .code_lines(&block.spans, width - 2.0 * code.x_pad);
        let mut label = block.language.as_deref().and_then(|language| {
            self.typesetter.single(
                language,
                self.secondary_body_face,
                8.0,
                width - 2.0 * code.x_pad,
            )
        });
        self.space_before(before, self.code_opening(&lines, label.is_some()));
        let mut remaining = lines.into_iter();
        let mut marker = block.marker.as_deref();
        self.code_width = Some(width);
        loop {
            let lines = remaining.as_slice();
            let label_height = label
                .as_ref()
                .map_or(0.0, |line| line_height(code.line, line));
            let available = self.body_bottom() - self.y - 2.0 * code.y_pad - label_height;
            let mut used = 0.0;
            let mut count = lines
                .iter()
                .take_while(|line| {
                    used += line_height(code.line, line);
                    used <= available
                })
                .count();
            if count < lines.len() {
                // Leave a readable closing group and prefer a nearby blank line or a full source line.
                let limit = if lines.len() > count + 8 {
                    count
                } else if lines.len() >= 9 {
                    let tail = lines
                        .iter()
                        .enumerate()
                        .rev()
                        .filter(|(_, line)| line.width > 0.1)
                        .nth(4)
                        .map_or(lines.len() - 5, |(index, _)| index);
                    count.min(tail)
                } else {
                    count.min(lines.len().saturating_sub(2))
                };
                if limit >= 4 {
                    count = (limit.saturating_sub(4).max(4)..=limit)
                        .rev()
                        .find(|&at| lines[at].inset == 0.0 && lines[at - 1].width < 0.1)
                        .or_else(|| {
                            (limit.saturating_sub(2).max(4)..=limit)
                                .rev()
                                .find(|&at| lines[at].inset == 0.0)
                        })
                        .unwrap_or(limit);
                }
                count = count.max(1);
            }
            self.code_padding(x, width, code.y_pad);
            if let Some(label) = label.take() {
                self.text_lines(
                    vec![label],
                    code.line,
                    x + code.x_pad,
                    Ink::Muted,
                    marker.take(),
                );
            }
            let band = remaining.by_ref().take(count).collect();
            self.text_lines(band, code.line, x + code.x_pad, Ink::Body, marker.take());
            let padding = (self.body_bottom() - self.y).clamp(0.0, code.y_pad);
            self.code_padding(x, width, padding);
            if remaining.len() == 0 {
                break;
            }
            self.advance_flow();
        }
        self.code_width = None;
        self.y += self.block_gap(block);
    }

    fn code_padding(&mut self, x: f64, width: f64, padding: f64) {
        self.rect(x, self.y, width, padding, Ink::Code);
        self.rect(x, self.y, self.style.code.rail, padding, Ink::Rule);
        self.y += padding;
    }

    // Pagination and placement must wrap a heading at the same width.
    fn heading_lines(
        &mut self,
        block: &Block,
        metrics: crate::document_style::Heading,
        width: f64,
    ) -> HeadingLines {
        let face = metrics
            .family
            .regular()
            .with_emphasis(metrics.bold, metrics.italic);
        let mut spans = std::borrow::Cow::Borrowed(block.spans.as_slice());
        let width = self.reading_width(width);
        let mut label = None;
        let mut label_offset = 0.;
        let mut gutter = 0.;
        if self.settings.numbered_headings
            && let Some(number) = &block.heading_number
        {
            if block.marker.is_none()
                && let Some((line, offset, space)) =
                    self.heading_label(number, face, metrics.size, width)
            {
                label = Some(line);
                label_offset = offset;
                gutter = space;
            } else {
                // A long number or a list marker needs to flow with the text.
                spans.to_mut().insert(0, plain(format!("{number}  ")));
            }
        }
        let tracking = letter_spacing(
            block
                .tracking
                .and_then(|t| t.value)
                .unwrap_or_else(|| self.settings.layout.heading_spacing()),
            metrics.size,
        );
        let available = width - gutter;
        let mut wrap = |w| {
            self.typesetter
                .layout_lines(&spans, face, metrics.size, Some(w), tracking)
        };
        let mut lines = wrap(available);
        // Avoid a single short word below a full line. Preserve font size,
        // tracking, source positions and the original number of lines.
        if self.columns.refine && lines.len() == 2 && lines[1].width < available * 0.4 {
            for fraction in [0.65, 0.8] {
                let trial = wrap(available * fraction);
                if trial.len() == 2
                    && !trial[0].ends_with_hyphen()
                    && (trial[0].width - trial[1].width).abs()
                        < (lines[0].width - lines[1].width).abs()
                {
                    lines = trial;
                }
            }
        }
        HeadingLines {
            lines,
            label,
            label_offset,
            gutter,
        }
    }

    fn heading_label(
        &mut self,
        number: &str,
        face: Face,
        size: f64,
        width: f64,
    ) -> Option<(Line, f64, f64)> {
        let digits = self.typesetter.digits;
        // In the text column the number is part of the heading. Margin
        // styles use a quieter label, including in narrow editorial columns.
        self.typesetter.digits = Digits::Tabular;
        let size = if self.style.heading_numbers_in_margin {
            (size * 0.75).max(self.style.number_size)
        } else {
            size
        };
        let number_line = self.typesetter.unwrapped(number, face, size);
        self.typesetter.digits = digits;
        let label = number_line?;
        if self.columns.top.is_none()
            && self.style.heading_numbers_in_margin
            && label.width <= self.geometry.left - 28.0
        {
            let offset = -label.width - 12.0;
            return Some((label, offset, 0.0));
        }
        let gutter = (label.width + 9.0).max(self.style.list_indent * 2.0);
        if gutter <= width * 0.35 {
            let offset = gutter - 9.0 - label.width;
            return Some((label, offset, gutter));
        }

        None
    }

    fn contents(
        &mut self,
        headings: &[Heading],
        scope: Range<usize>,
        marker: Option<&Block>,
    ) -> Range<usize> {
        // Keep the original indices for links and final page numbers, even
        // when intermediate headings are absent from the contents.
        let (depth, label) = crate::markdown::contents_options(marker, self.settings);
        let visible = headings.iter().enumerate().filter(|(_, h)| {
            !h.omit_from_contents && scope.contains(&h.block) && depth.includes(h.level)
        });
        let Some(base) = visible.clone().map(|(_, h)| h.level).min() else {
            return 0..0;
        };
        let contents = self.style.contents;
        let face = self.heading_face;
        let mut title = self.typesetter.layout_lines(
            &[plain(label)],
            face,
            contents.label_size,
            Some(self.geometry.content()),
            Some(contents.tracking),
        );
        for (index, line) in title.iter_mut().enumerate() {
            line.tag = crate::pdf::TextTag::new(1, index > 0);
            line.tag.member = crate::pdf::Member::FrontMatter;
        }
        let title_height: f64 = title.iter().map(|line| line_height(17.0, line)).sum();
        self.room(title_height + 7.0 + contents.line);
        let first_page = self.pages.len() - 1;
        if let Some(marker) = marker {
            self.record_source(marker.source_start, self.y, title_height);
        }
        self.text_lines(title, 17.0, self.geometry.left, Ink::Accent, None);
        self.y += 7.0;
        let digits = std::mem::replace(&mut self.typesetter.digits, Digits::Tabular);
        let numbers: Vec<_> = visible
            .clone()
            .map(|(_, heading)| {
                self.typesetter.unwrapped(
                    &heading.number,
                    self.secondary_body_face,
                    self.style.number_size,
                )
            })
            .collect();
        let number_width = numbers
            .iter()
            .flatten()
            .map(|line| line.width)
            .fold(0.0, f64::max);
        self.typesetter.digits = digits;
        let in_margin = self.style.heading_numbers_in_margin
            && number_width + 12.0 <= self.geometry.left - 10.0;
        let gutter = if in_margin || number_width == 0.0 {
            0.0
        } else {
            number_width + 8.0
        };
        let mut chapters = self.chapters.iter().peekable();
        let mut path: &[String] = &[];
        let mut prior: &[String] = &[];
        let entries: Vec<_> = visible
            .zip(numbers)
            .map(|((heading_index, heading), label)| {
                while let Some(chapter) = chapters.next_if(|c| c.start_block <= heading.block) {
                    path = &chapter.contents_path;
                }
                let indent = |level: usize| {
                    (level as f64 * contents.indent).min(self.geometry.content() * 0.30)
                };
                // Keep new parent labels with their first included entry. Each
                // label uses that entry's destination without consuming a number.
                let common = prior.iter().zip(path).take_while(|(a, b)| a == b).count();
                let mut parents = Vec::new();
                for (level, text) in path.iter().enumerate().skip(common) {
                    let offset = indent(level);
                    let mut span = plain(text.clone());
                    span.bold = true;
                    for line in self.typesetter.lines(
                        &[span],
                        self.body_face,
                        contents.size,
                        self.geometry.content() - offset,
                    ) {
                        parents.push((self.geometry.left + offset, line));
                    }
                }
                prior = path;
                let inset = indent(heading.level - base + path.len());
                let x = self.geometry.left + inset;
                let width = self.geometry.content() - inset - 38.0;
                let (label, gutter, text) = if gutter <= width * 0.4 {
                    (label, gutter, heading.text.clone())
                } else {
                    (None, 0.0, format!("{}  {}", heading.number, heading.text))
                };
                let lines = self.typesetter.lines(
                    &[plain(text)],
                    self.body_face,
                    contents.size,
                    width - gutter,
                );
                let height: f64 = lines
                    .iter()
                    .chain(parents.iter().map(|(_, line)| line))
                    .map(|line| line_height(contents.line, line))
                    .sum();
                (x, gutter, label, lines, height, heading_index, parents)
            })
            .collect();
        let row_total = entries.iter().map(|entry| entry.4).sum::<f64>();
        let available = self.body_bottom() - self.y;
        let page_height = self.geometry.bottom - self.geometry.top;
        let gaps = entries.len().saturating_sub(1);
        let needed_gap = (available - row_total) / gaps.max(1) as f64;
        let gap = if needed_gap >= contents.gap - contents.gap.min(1.2) * 0.65 {
            contents.gap.min(needed_gap)
        } else {
            contents.gap
        };

        // Measure each page, then rebalance short tails using whole entries.
        let heights: Vec<_> = entries.iter().map(|entry| entry.4 + gap).collect();
        let mut ranges = Vec::<(Range<usize>, f64)>::new();
        let mut start = 0;
        let mut used = 0.0;
        for (index, &height) in heights.iter().enumerate() {
            let room = if start == 0 { available } else { page_height };
            if index > start && used + height > room + gap + 0.001 {
                ranges.push((start..index, used));
                start = index;
                used = 0.0;
            }
            used += height;
        }
        ranges.push((start..entries.len(), used));
        for index in (1..ranges.len()).rev() {
            let (earlier, later) = ranges.split_at_mut(index);
            let (previous, before) = earlier.last_mut().unwrap();
            let (current, after) = &mut later[0];
            if *after * 1.5 >= *before {
                continue;
            }
            while previous.len() > 1 {
                let moved = heights[current.start - 1];
                if *after + moved > page_height + gap || *after + moved > *before {
                    break;
                }
                previous.end -= 1;
                current.start -= 1;
                *before -= moved;
                *after += moved;
            }
        }
        let mut entries = entries.into_iter().enumerate();
        for (part, (range, _)) in ranges.into_iter().enumerate() {
            if part > 0 && self.y > self.geometry.top {
                self.start_page();
            }
            let end = range.end;
            for (index, (x, gutter, label, lines, _, heading, parents)) in
                entries.by_ref().take(range.len())
            {
                for (left, line) in parents {
                    let height = line_height(contents.line, &line);
                    self.room(height);
                    self.mark(Mark::Jump {
                        heading,
                        y: self.y,
                        height,
                    });
                    self.line(left, self.y, height, line, Ink::Body);
                    self.y += height;
                }
                for (row, line) in lines.into_iter().enumerate() {
                    let height = line_height(contents.line, &line);
                    self.room(height);
                    let baseline = self.y + (height + line.ascent - line.descent) / 2.0;
                    if row == 0
                        && let Some(label) = &label
                    {
                        let right = if in_margin {
                            x - 12.0
                        } else {
                            x + gutter - 8.0
                        };
                        self.mark(Mark::Text {
                            x: right - label.width,
                            baseline,
                            line: label.clone(),
                            ink: Ink::Accent,
                        });
                    }
                    self.mark(Mark::Jump {
                        heading,
                        y: self.y,
                        height,
                    });
                    self.line(x + gutter, self.y, height, line, Ink::Body);
                    if row == 0 {
                        self.contents_positions.push((
                            self.pages.len() - 1,
                            self.pages.last().unwrap().0.len(),
                            baseline,
                            heading,
                        ));
                    }
                    self.y += height;
                }
                if index + 1 < end {
                    self.y += gap;
                }
            }
        }
        let pages = first_page..self.pages.len();
        if marker.is_none() && self.settings.contents_own_page {
            self.start_page();
        } else {
            self.y += 22.0;
        }
        pages
    }

    fn finish_document(
        mut self,
        title: String,
        headings: &[Heading],
        generated_pages: GeneratedPages,
        filename: &str,
        date: &str,
    ) -> Paper {
        let contents_only: std::collections::HashSet<_> = generated_pages
            .placed_contents
            .iter()
            .filter_map(|(&page, &count)| (self.pages[page].0.len() == count).then_some(page))
            .collect();
        let digits = std::mem::replace(&mut self.typesetter.digits, Digits::Tabular);
        for (page, position, baseline, heading) in self.contents_positions.into_iter().rev() {
            let number = headings[heading].page_number.to_string();
            if let Some(line) = self.typesetter.single(
                &number,
                self.secondary_body_face,
                self.style.number_size,
                38.0,
            ) {
                let x = self.geometry.right - line.width;
                self.pages[page].0.insert(
                    position,
                    Mark::Text {
                        x,
                        baseline,
                        line,
                        ink: Ink::Muted,
                    },
                );
            }
        }
        self.typesetter.digits = digits;
        let mut warnings = MarginWarnings::default();
        let page_count = self.pages.len().to_string();
        let mut chapters = self.chapter_pages.into_iter().peekable();
        let metadata = self.settings.pdf_metadata.for_output(&title);
        let mut margins = (
            &self.settings.header,
            &self.settings.footer,
            filename,
            &metadata,
        );
        for (index, page) in self.pages.iter_mut().enumerate() {
            while let Some((_, y, chapter)) = chapters.next_if(|(start, _, _)| *start <= index) {
                // Add after layout so a destination never creates a page by itself.
                page.0.push(Mark::ChapterDestination {
                    block: chapter.start_block,
                    y,
                });
                margins = (
                    &chapter.header,
                    &chapter.footer,
                    chapter.filename.as_str(),
                    &chapter.metadata,
                );
            }
            if matches!(page.1, Some((_, false))) {
                continue;
            }
            let (header, footer, filename, page_metadata) = margins;
            let number = index + 1;
            let page_value = number.to_string();
            for (is_header, fields, baseline, warnings) in [
                (
                    true,
                    header,
                    (self.geometry.top - 35.0).max(13.0),
                    &mut warnings.header,
                ),
                (
                    false,
                    footer,
                    (self.geometry.bottom + 39.0).min(self.geometry.height - 12.0),
                    &mut warnings.footer,
                ),
            ] {
                if (index < generated_pages.cover_count
                    && (self
                        .settings
                        .title(generated_pages.cover_number)
                        .imported()
                        .is_some()
                        || !fields.show_on_title_page))
                    || generated_pages.titles.iter().any(|(pages, number)| {
                        pages.contains(&index)
                            && (!fields.show_on_title_page
                                || self.settings.title(*number).imported().is_some())
                    })
                    || ((generated_pages.contents.contains(&index)
                        || contents_only.contains(&index))
                        && !fields.show_on_contents)
                {
                    continue;
                }
                let evaluated = fields.evaluate_with(
                    date,
                    &page_value,
                    &page_count,
                    filename,
                    Some(page_metadata),
                );
                if is_header
                    && self.style.section_rule > 0.0
                    && evaluated.iter().any(|field| !field.trim().is_empty())
                {
                    page.header_rule(self.geometry, baseline + 6.0, self.style.section_rule);
                }
                page.margin_row(
                    self.geometry,
                    &mut self.typesetter,
                    evaluated,
                    self.metadata_face,
                    baseline,
                    |issue| {
                        if !warnings.iter().any(|warning| warning.issue == issue) {
                            warnings.push(MarginWarning {
                                issue,
                                page: number,
                            });
                        }
                    },
                );
            }
        }
        let anchors = heading_anchors(headings.iter().map(|h| h.text.as_str()));
        let mut destinations = HashMap::new();
        let mut outline = Vec::new();
        for (page, marks) in self.pages.iter().enumerate() {
            for mark in &marks.0 {
                match mark {
                    Mark::Destination { heading, x, y } => {
                        let item = &headings[*heading];
                        destinations.insert(
                            format!("heading-{heading}"),
                            LinkDestination {
                                page,
                                y: *y,
                                source: item.source,
                                note: None,
                            },
                        );
                        outline.push(Bookmark {
                            title: if item.number.is_empty() {
                                item.text.clone()
                            } else {
                                format!("{}  {}", item.number, item.text)
                            },
                            level: item.level,
                            page,
                            x: *x,
                            y: *y,
                        });
                    }
                    Mark::Text { baseline, line, .. } => {
                        for key in line.decorations.iter().filter_map(|d| d.footnote) {
                            destinations
                                .entry(format!("linje-reference-{key}"))
                                .or_insert_with(|| LinkDestination {
                                    page,
                                    y: baseline - line.ascent,
                                    source: self
                                        .notes
                                        .entries
                                        .get(&key)
                                        .and_then(|n| n.reference)
                                        .or(line.source),
                                    note: None,
                                });
                        }
                    }
                    Mark::ChapterDestination { block, y } => {
                        destinations.insert(
                            format!("chapter-{block}"),
                            LinkDestination {
                                page,
                                y: *y,
                                source: None,
                                note: None,
                            },
                        );
                    }
                    Mark::NoteDestination { number, y, .. } => {
                        destinations.insert(
                            format!("linje-footnote-{number}"),
                            LinkDestination {
                                page,
                                y: *y,
                                source: self.notes.entries.get(number).and_then(|n| n.definition),
                                note: Some(*number),
                            },
                        );
                    }
                    _ => {}
                }
            }
        }
        Paper {
            adjusted_paragraphs: self.expanded_paragraphs,
            short_line_cost: 0.,
            separation_cost: 0.,
            notes: self.notes,
            #[cfg(feature = "pdf-covers")]
            sheets: Default::default(),
            #[cfg(feature = "pdf-covers")]
            covers: Default::default(),
            creator: crate::native::Product::Linje,
            metadata,
            style: self.style,
            geometry: self.geometry,
            anchors,
            destinations,
            outline,
            pages: self.pages,
            generated_pages,
            source_positions: self.source_positions,
            title,
            warnings,
        }
    }
}

impl Page {
    fn header_rule(&mut self, geometry: Geometry, y: f64, weight: f64) {
        self.0.push(Mark::Rect {
            x: geometry.left,
            y,
            w: geometry.content(),
            h: weight,
            radii: [0.; 2],
            ink: Ink::Rule,
        });
        self.0.push(Mark::Rect {
            x: geometry.left,
            y,
            w: 32.0,
            h: 1.8,
            radii: [0.; 2],
            ink: Ink::Accent,
        });
    }

    fn margin_row(
        &mut self,
        geometry: Geometry,
        typesetter: &mut Typesetter,
        fields: [String; 3],
        face: Face,
        baseline: f64,
        mut report: impl FnMut(MarginIssue),
    ) {
        let mut intervals: Vec<(FieldPosition, f64, f64)> = Vec::new();
        let size = typesetter.style.margin_size;
        for (position, value) in FieldPosition::ALL.into_iter().zip(fields) {
            if value.trim().is_empty() {
                continue;
            }
            let value = value
                .replace("\r\n", " ")
                .replace(['\r', '\n', '\u{2028}', '\u{2029}'], " ");
            let Some(mut line) = typesetter.unwrapped(&value, face, size) else {
                continue;
            };
            let (offset, width) = line.horizontal_ink();
            let left = match position {
                FieldPosition::Left => geometry.left,
                FieldPosition::Center => (geometry.left + geometry.right - width) / 2.0,
                FieldPosition::Right => geometry.right - width,
            };
            let right = left + width;
            let tolerance = 1e-6;
            if left < geometry.left - tolerance || right > geometry.right + tolerance {
                report(MarginIssue::OutsideMargins(position));
            }
            for &(other, other_left, other_right) in &intervals {
                if right.min(other_right) - left.max(other_left) > tolerance {
                    report(MarginIssue::Overlap(other, position));
                }
            }
            intervals.push((position, left, right));
            line.tag.role = crate::pdf::TextRole::Artifact;
            self.0.push(Mark::Text {
                x: left - offset,
                baseline,
                line,
                ink: Ink::Muted,
            });
        }
    }
}

#[cfg(test)]
mod diagnostics;

#[cfg(test)]
mod tests;
