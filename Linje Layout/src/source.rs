//! Linje Layout document model and property resolution.
mod decoration;
mod vector;
pub use vector::{Artwork, Segment};
mod shape;
pub use shape::{SHAPES, Shape};
pub mod structure;
pub mod values;
pub use decoration::{BorderStyle, Decoration, Insets, Side};
pub mod fonts;
use fonts::Family;
mod row;
use row::GroupSpec;
mod layers;
pub use layers::{ANCHORS, Layer};

pub const MM: f64 = 72.0 / 25.4;
mod page;
pub use page::{ORIENTATIONS, PAPERS, Page};
pub type Color = [u8; 3];
pub const BODY: Color = [31, 36, 42];
pub const NAVY: Color = [19, 53, 82];
pub const WHITE: Color = [255; 3];

pub const COLORS: &[(&str, Color)] = &[
    ("navy", NAVY),
    ("black", [0; 3]),
    ("white", WHITE),
    ("charcoal", BODY),
    ("slate", [78, 92, 105]),
    ("mist", [229, 237, 244]),
    ("blue", [38, 98, 155]),
    ("teal", [12, 103, 103]),
    ("mint", [211, 238, 228]),
    ("sand", [248, 237, 214]),
    ("gold", [243, 186, 76]),
    ("coral", [250, 152, 117]),
];

fn color(value: &str) -> Result<Color, String> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    if let Some((_, rgb)) = COLORS.iter().find(|(name, _)| *name == value) {
        Ok(*rgb)
    } else if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let value = hex;
        Ok(std::array::from_fn(|i| {
            u8::from_str_radix(&value[i * 2..i * 2 + 2], 16).unwrap()
        }))
    } else {
        Err(ark_desktop::tr_format!(
            "Unknown color '{value}'. Try navy, mist or six hex digits.",
            "Ukjent farge «{value}». Prøv navy, mist eller seks heksadesimale sifre."
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    pub fn overlaps(self, other: Self) -> bool {
        self.x < other.x + other.w - 0.001
            && other.x < self.x + self.w - 0.001
            && self.y < other.y + other.h - 0.001
            && other.y < self.y + self.h - 0.001
    }
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub image: ImageOptions,
    pub line: usize,
    pub rect: Rect,
    pub auto_height: bool,
    pub layer: Option<Layer>,
    pub opacity: f64,
    pub fill: Option<Color>,
    pub line_style: Option<BorderStyle>,
    pub cell_background: Option<(Rect, Color)>,
    pub ink: Option<Color>,
    pub columns: usize,
    pub gap: f64,
    pub pad: f64,
    pub sizes: TypeSizes,
    pub body: Family,
    pub headings: Family,
    pub headings_follow_body: bool,
    pub art: Artwork,
    pub shape: Shape,
    pub rotation: f64,
    pub text_rotation: f64,
    pub vertical: bool,
    pub radius: f64,
    pub decoration: Decoration,
    pub align: f64,
    pub valign: f64,
    pub text: String,
}
impl Frame {
    pub fn corner_radius(&self) -> f64 {
        let r = self.shape_rect();
        self.radius.min(r.w.min(r.h) * 0.5)
    }
    pub fn insets(&self) -> Insets {
        let mut inset = self.safe_insets();
        inset.top += self.image.reserve;
        if self.text_rotation != 0. {
            let area = self.rect.inset(&inset);
            let label = area.fit_rotation(self.text_rotation);
            let dx = (area.w - label.w) * 0.5;
            let dy = (area.h - label.h) * 0.5;
            inset.left += dx;
            inset.right += dx;
            inset.top += dy;
            inset.bottom += dy;
        }
        inset
    }
    pub fn column_width(&self) -> f64 {
        let inset = self.insets();
        (self.rect.w - inset.left - inset.right - self.gap * (self.columns - 1) as f64)
            / self.columns as f64
    }
    pub fn dark_background(&self) -> bool {
        let background = self.fill.or_else(|| self.cell_background.map(|(_, c)| c));
        let [r, g, b] = background.unwrap_or(WHITE).map(f64::from);
        0.299 * r + 0.587 * g + 0.114 * b < 145.
    }
    pub fn text_color(&self, heading: bool) -> Color {
        if let Some(c) = self.ink {
            return c;
        }
        if self.dark_background() {
            WHITE
        } else if heading {
            NAVY
        } else {
            BODY
        }
    }
}

#[derive(Debug)]
pub struct Issue {
    pub line: usize,
    pub message: String,
}
impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} · {}",
            ark_desktop::locale::pick("Line", "Linje"),
            self.line,
            self.message
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Style,
    Defaults,
    Row,
    EndRow,
    Layers,
    EndLayers,
    Box,
    EndBox,
    Legacy,
    Property,
    Fenced,
    Markdown,
}

/// The editor and parser agree on where property lists and Markdown end.
pub fn lines(text: &str) -> impl Iterator<Item = (Kind, &str)> {
    structure::scan(text).map(|l| (l.kind, l.raw))
}

pub const PROPERTIES: &[&str] = &[
    "anchor",
    "offset",
    "opacity",
    "mode",
    "paper",
    "orientation",
    "pdf title",
    "pdf author",
    "pdf organization",
    "pdf subject",
    "pdf keywords",
    "pdf copyright",
    "pdf number",
    "pdf revision",
    "pdf language",
    "image",
    "image alt",
    "image decorative",
    "image height",
    "fill",
    "line style",
    "fit",
    "ink",
    "path",
    "gradient",
    "repeat",
    "shape",
    "rotation",
    "text rotation",
    "text direction",
    "radius",
    "pad",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "body",
    "headings",
    "align",
    "valign",
    "width",
    "height",
    "size",
    "at",
    "x",
    "y",
    "margin",
    "space",
    "columns",
    "gap",
    "widths",
    "weight",
    "border",
    "border width",
    "border style",
    "accent",
    "accent width",
    "accent side",
];

pub const TYPE_KEYS: [&str; 7] = ["font", "h1", "h2", "h3", "h4", "h5", "h6"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeSizes {
    pub body: f64,
    pub headings: [Option<f64>; 6],
}

impl Default for TypeSizes {
    fn default() -> Self {
        Self {
            body: 11.,
            headings: [None; 6],
        }
    }
}

impl TypeSizes {
    pub fn set(&mut self, level: usize, value: &str) -> Result<(), String> {
        if level != 0 && value.eq_ignore_ascii_case("auto") {
            self.headings[level - 1] = None;
            return Ok(());
        }
        let size = number(value)
            .ok()
            .filter(|n| (5.0..=120.).contains(n))
            .ok_or_else(|| {
                ark_desktop::tr_format!(
                    "Set {} between 5 and 120 points{}.",
                    "Velg mellom 5 og 120 punkter for {}{}.",
                    TYPE_KEYS[level],
                    if level == 0 {
                        ""
                    } else {
                        ark_desktop::locale::pick(" or use auto", " eller bruk auto")
                    }
                )
            })?;
        if level == 0 {
            self.body = size;
        } else {
            self.headings[level - 1] = Some(size);
        }
        Ok(())
    }
}

fn number(v: &str) -> Result<f64, String> {
    let v = v.trim();
    v.replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|x| (0.0..=1000.).contains(x))
        .ok_or_else(|| {
            ark_desktop::tr_format!(
                "Expected a nonnegative number, found '{v}'.",
                "Forventet et tall fra null og oppover, fant «{v}»."
            )
        })
}

pub fn measurements(v: &str) -> Result<(&str, &str), String> {
    // A space after the separating comma disambiguates decimal commas.
    let mut splits = v
        .match_indices(',')
        .filter(|(i, _)| v[*i + 1..].starts_with(char::is_whitespace));
    let index = if v.trim_start().starts_with(',') {
        v.find(',')
    } else if v.trim_end().ends_with(',') {
        v.rfind(',')
    } else if v.matches(',').count() == 1 {
        v.find(',')
    } else {
        let first = splits.next();
        first.filter(|_| splits.next().is_none()).map(|(i, _)| i)
    }
    .ok_or(ark_desktop::locale::pick(
        "Use two numbers separated by a comma, such as 16, 26.",
        "Skriv to tall med komma mellom, for eksempel 16, 26.",
    ))?;
    let (a, b) = (&v[..index], &v[index + 1..]);
    if [a, b]
        .iter()
        .any(|n| n.trim().starts_with(',') || n.trim().ends_with(','))
    {
        return Err(ark_desktop::locale::pick(
            "Use one comma between the two measurements.",
            "Bruk ett komma mellom målene.",
        )
        .into());
    }
    Ok((a, b))
}

fn pair(v: &str) -> Result<(f64, f64), String> {
    let (a, b) = measurements(v)?;
    Ok((number(a)? * MM, number(b)? * MM))
}

fn size(v: &str) -> Result<(Option<f64>, Option<f64>), String> {
    let (w, h) = measurements(v)?;
    if w.trim().is_empty() && h.trim().is_empty() {
        return Err(ark_desktop::locale::pick(
            "Give a width or height, or use size: auto, auto.",
            "Angi bredde eller høyde, eller bruk size: auto, auto.",
        )
        .into());
    }
    let dimension = |s: &str| {
        if s.trim().is_empty() {
            Ok(None)
        } else {
            length(s.trim())
        }
    };
    Ok((dimension(w)?, dimension(h)?))
}

#[derive(Clone, Debug, Default)]
pub struct ImageOptions {
    pub file: Option<(usize, String)>,
    /// None leaves a legacy image undecided. Only an explicit decorative
    /// choice maps to the empty PDF alternative.
    pub alt: Option<String>,
    pub height: Option<f64>,
    pub cover: bool,
    pub reserve: f64,
}

#[derive(Clone, Debug)]
struct Options {
    image: ImageOptions,
    margin: f64,
    space: f64,
    x: Option<f64>,
    y: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
    fill: Option<Color>,
    opacity: f64,
    fill_set: bool,
    line_style: Option<BorderStyle>,
    ink: Option<Color>,
    pad: Option<f64>,
    columns: usize,
    gap: f64,
    sizes: TypeSizes,
    body: Family,
    headings: Option<Family>,
    art: Artwork,
    shape: Shape,
    rotation: f64,
    text_rotation: Option<f64>,
    vertical: bool,
    radius: f64,
    decoration: Decoration,
    align: Option<f64>,
    valign: Option<f64>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            image: ImageOptions::default(),
            margin: 18. * MM,
            space: 6. * MM,
            x: None,
            y: None,
            width: None,
            height: None,
            fill: None,
            opacity: 1.,
            fill_set: false,
            line_style: None,
            ink: None,
            pad: None,
            columns: 1,
            gap: 6. * MM,
            sizes: TypeSizes::default(),
            body: fonts::HELVETICA,
            headings: None,
            art: Artwork::default(),
            shape: Shape::Rectangle,
            rotation: 0.,
            text_rotation: Some(0.),
            vertical: false,
            radius: 0.,
            decoration: Decoration::default(),
            align: None,
            valign: None,
        }
    }
}
fn length(value: &str) -> Result<Option<f64>, String> {
    if value == "auto" {
        return Ok(None);
    }
    let n = number(value)? * MM;
    if n <= 0. {
        return Err(ark_desktop::locale::pick(
            "Use a positive length or auto.",
            "Bruk en positiv lengde eller auto.",
        )
        .into());
    }
    Ok(Some(n))
}
impl Options {
    fn set(&mut self, key: &str, v: &str, global: bool) -> Result<(), String> {
        if v.is_empty() {
            return Err(ark_desktop::tr_format!(
                "Add a value for '{key}'.",
                "Angi en verdi for «{key}»."
            ));
        }
        if let Some(level) = TYPE_KEYS.iter().position(|k| *k == key) {
            return self.sizes.set(level, v);
        }
        match key {
            "paper" | "orientation" => {
                return Err(ark_desktop::tr_format!(
                    "Set '{key}' in Defaults at the start of the document.",
                    "Angi «{key}» i Defaults i starten av dokumentet."
                ));
            }
            "at" | "x" | "y" if global => {
                return Err(ark_desktop::locale::pick(
                    "Set position on a Box, Row or Layers. Use margin in Defaults.",
                    "Angi plassering på Box, Row eller Layers. Bruk margin i Defaults.",
                )
                .into());
            }
            "at" => {
                let (x, y) = pair(v)?;
                self.x = Some(x);
                self.y = Some(y);
            }
            "size" => {
                (self.width, self.height) = size(v)?;
            }
            "x" => self.x = Some(number(v)? * MM),
            "y" => self.y = Some(number(v)? * MM),
            "width" => self.width = length(v)?,
            "height" => self.height = length(v)?,
            "margin" => {
                let m = number(v)? * MM;
                self.margin = m;
            }
            "space" => self.space = number(v)? * MM,
            "opacity" => {
                self.opacity = v
                    .strip_suffix('%')
                    .and_then(|n| number(n).ok())
                    .filter(|n| *n <= 100.)
                    .ok_or(ark_desktop::locale::pick(
                        "Use a percentage from 0% to 100% for opacity.",
                        "Bruk 0 % til 100 % for opacity.",
                    ))?
                    / 100.;
            }
            "anchor" | "offset" => {
                return Err(ark_desktop::tr_format!(
                    "Set '{key}' on a Box inside Layers.",
                    "Angi «{key}» på en Box i Layers."
                ));
            }
            "fill" => {
                self.fill = if v == "none" { None } else { Some(color(v)?) };
                self.fill_set = true;
            }
            "line style" => self.line_style = Some(BorderStyle::parse(v)?),
            "ink" => self.ink = if v == "auto" { None } else { Some(color(v)?) },
            "pad" => {
                self.pad = if v == "auto" {
                    None
                } else {
                    Some(number(v)? * MM)
                }
            }
            "gap" => self.gap = number(v)? * MM,
            "body" => self.body = Family::parse(v)?,
            "headings" => {
                self.headings = if v.eq_ignore_ascii_case("auto") {
                    None
                } else {
                    Some(Family::parse(v)?)
                }
            }
            "path" | "repeat" | "gradient" => self.art.set(key, v)?,
            "shape" => self.shape = Shape::parse(v)?,
            "rotation" => self.rotation = shape::degrees(v)?,
            "text rotation" => {
                self.text_rotation = if v == "upright" {
                    None
                } else {
                    Some(shape::degrees(v)?)
                }
            }
            "text direction" => {
                self.vertical = match v {
                    "vertical" => true,
                    "horizontal" => false,
                    _ => {
                        return Err(ark_desktop::locale::pick(
                            "Choose horizontal or vertical for text direction.",
                            "Velg horizontal eller vertical for tekstretning.",
                        )
                        .into());
                    }
                }
            }
            "radius" => self.radius = number(v)? * MM,
            "border" | "border width" | "border style" | "accent" | "accent width"
            | "accent side" => self.decoration.set(key, v)?,
            "columns" => {
                self.columns = v.parse().ok().filter(|n| (1..=6).contains(n)).ok_or(
                    ark_desktop::locale::pick("Use 1 to 6 columns.", "Bruk 1 til 6 spalter."),
                )?
            }
            "align" => {
                self.align = Some(match v {
                    "left" => 0.,
                    "center" => 0.5,
                    "right" => 1.,
                    _ => {
                        return Err(ark_desktop::locale::pick(
                            "Use align left, center or right.",
                            "Bruk left, center eller right for align.",
                        )
                        .into());
                    }
                })
            }
            "valign" => {
                self.valign = Some(match v {
                    "top" => 0.,
                    "middle" => 0.5,
                    "bottom" => 1.,
                    _ => {
                        return Err(ark_desktop::locale::pick(
                            "Use valign top, middle or bottom.",
                            "Bruk top, middle eller bottom for valign.",
                        )
                        .into());
                    }
                })
            }
            _ => {
                return Err(ark_desktop::tr_format!(
                    "Unknown property '{key}'. Open the Syntax Cheat Sheet in Help.",
                    "Ukjent egenskap «{key}». Åpne Kort om syntaks under Hjelp."
                ));
            }
        }
        Ok(())
    }
    // Keep reading existing single-line documents, including decimal commas.
    fn legacy(&mut self, s: &str) -> Result<(), String> {
        let lower = s.to_ascii_lowercase();
        let fields: Vec<_> = lower.split_whitespace().collect();
        let ["box", "at", x, y, "size", w, h, rest @ ..] = fields.as_slice() else {
            return Err(ark_desktop::locale::pick(
                "Expected Box at x y size width height.",
                "Forventet Box at x y size bredde høyde.",
            )
            .into());
        };
        for (key, v) in [("x", *x), ("y", *y), ("width", *w), ("height", *h)] {
            self.set(key, v, false)?;
        }
        for field in rest.chunks(2) {
            let [key, value] = field else {
                return Err(ark_desktop::tr_format!(
                    "Add a value after '{}'.",
                    "Legg til en verdi etter «{}».",
                    field[0]
                ));
            };
            self.set(key, value, false)?;
        }
        Ok(())
    }
}

impl Options {
    fn bounds(&self, bottom: Option<f64>, page: Page) -> Result<Rect, String> {
        page.check_margin(self.margin)?;
        let x = self.x.unwrap_or(self.margin);
        let y = self
            .y
            .unwrap_or_else(|| bottom.map_or(self.margin, |b| self.margin.max(b + self.space)));
        let w = self.width.unwrap_or(page.width - self.margin - x);
        let h = self.height.unwrap_or(if self.line_style.is_some() {
            0.5 * MM
        } else {
            page.height - self.margin - y
        });
        let rect = Rect { x, y, w, h };
        if x + w > page.width + 0.001 || y + h > page.height + 0.001 || w <= 0. || h <= 0. {
            return Err(ark_desktop::locale::pick(
                "Layout is outside the available page. Check position, size and margins.",
                "Oppsettet går utenfor siden. Sjekk plassering, størrelse og marger.",
            )
            .into());
        }
        Ok(rect)
    }
}

pub struct Spec {
    line: usize,
    options: Options,
    text: String,
}

impl Spec {
    fn new(line: usize, options: Options) -> Self {
        Self {
            line,
            options,
            text: String::new(),
        }
    }

    fn frame(self, mut rect: Rect, auto_height: bool, page: Page) -> Result<Frame, Issue> {
        let mut o = self.options;
        if o.line_style.is_some() {
            if !self.text.trim().is_empty()
                || o.image.file.is_some()
                || o.image.height.is_some()
                || o.image.cover
            {
                return Err(Issue {
                    line: self.line,
                    message: ark_desktop::locale::pick("A line needs an empty Box. Move text or images to another box or remove line style.", "En linje krever en tom Box. Flytt tekst eller bilder til en annen boks eller fjern line style.").into(),
                });
            }
            // Geometry is already resolved. Inherited card padding, borders
            // and shape settings must not consume or rotate a thin divider.
            o = Options {
                fill: if o.fill_set { o.fill } else { Some([0; 3]) },
                line_style: o.line_style,
                opacity: o.opacity,
                ..Default::default()
            };
        }
        let text_rotation = o.text_rotation.unwrap_or(-o.rotation);
        let geometric = o.art.active()
            || o.shape != Shape::Rectangle
            || o.rotation != 0.
            || text_rotation != 0.;
        if geometric && auto_height {
            let height = o
                .shape
                .height(rect.w, o.rotation)
                .min(page.height - 2. * o.margin);
            if height > rect.h + 0.001 {
                return Err(Issue { line: self.line, message: ark_desktop::locale::pick("Shape exceeds the available space. Use a smaller width or height, or switch to flow.", "Figuren er for stor. Reduser bredden eller høyden, eller bytt til flow.").into() });
            }
            rect.h = height;
        }
        let pad = o.pad.unwrap_or(if geometric { 2. * MM } else { 0. });
        if o.image.file.is_none()
            && (o.image.height.is_some() || o.image.cover || o.image.alt.is_some())
        {
            return Err(Issue {
                line: self.line,
                message: ark_desktop::locale::pick(
                    "Add image: photo.jpg to this box before setting image properties.",
                    "Legg til image: photo.jpg i boksen før du velger bildeegenskaper.",
                )
                .into(),
            });
        }
        let frame = Frame {
            image: o.image,
            line: self.line,
            rect,
            auto_height,
            layer: None,
            opacity: o.opacity,
            fill: o.fill,
            line_style: o.line_style,
            cell_background: None,
            ink: o.ink,
            columns: o.columns,
            gap: o.gap,
            pad,
            sizes: o.sizes,
            body: o.body,
            headings: o.headings.unwrap_or(o.body),
            headings_follow_body: o.headings.is_none(),
            art: o.art,
            shape: o.shape,
            rotation: o.rotation,
            text_rotation,
            vertical: o.vertical,
            radius: o.radius,
            decoration: o.decoration,
            align: o
                .align
                .unwrap_or(if geometric || o.vertical { 0.5 } else { 0. }),
            valign: o.valign.unwrap_or(if geometric { 0.5 } else { 0. }),
            text: self.text,
        };
        let inset = frame.insets();
        if frame.column_width() < 1. || rect.h <= inset.top + inset.bottom {
            return Err(Issue {
                line: self.line,
                message: if geometric {
                    ark_desktop::locale::pick("No room inside this shape. Increase its size or reduce padding, borders or columns.", "Ikke plass i figuren. Gjør den større eller reduser innvendig marg, rammebredde eller antall spalter.")
                } else if o.decoration.border_width.is_some() || o.decoration.accent_width.is_some() {
                    ark_desktop::locale::pick("No room for text. Increase the box size or reduce the border, accent or padding.", "Ikke plass til tekst. Gjør boksen større eller reduser ramme, utheving eller innvendig marg.")
                } else {
                    ark_desktop::locale::pick("No room for text. Increase size or reduce pad, gap or columns.", "Ikke plass til tekst. Øk størrelsen eller reduser pad, gap eller columns.")
                }.into(),
            });
        }
        Ok(frame)
    }
}

/// One item advances vertical flow once, regardless of its number of boxes.
pub enum Item {
    Box(Spec),
    Group(GroupSpec),
}

pub struct Group {
    pub line: usize,
    pub rect: Rect,
    pub auto_height: bool,
    pub frames: Vec<Frame>,
}
impl Item {
    pub fn flow(&self) -> Option<(f64, f64)> {
        let options = match self {
            Self::Box(b) => &b.options,
            Self::Group(r) => &r.options,
        };
        options
            .y
            .is_none()
            .then_some((options.margin, options.space))
    }

    pub fn resolve(self, bottom: Option<f64>, page: Page) -> Result<Group, Issue> {
        match self {
            Self::Group(group) => group.resolve(bottom, page),
            Self::Box(spec) => {
                let line = spec.line;
                let rect = spec
                    .options
                    .bounds(bottom, page)
                    .map_err(|message| Issue { line, message })?;
                let auto_height = spec.options.height.is_none();
                Ok(Group {
                    line,
                    rect,
                    auto_height,
                    frames: vec![spec.frame(rect, auto_height, page)?],
                })
            }
        }
    }
}

// Shared by group validation and context-sensitive editor suggestions.
pub fn dimensions(key: &str) -> &'static [&'static str] {
    match key {
        "size" => &["width", "height"],
        "width" | "weight" => &["width"],
        "height" => &["height"],
        "at" => &["x", "y"],
        "x" => &["x"],
        "y" => &["y"],
        "anchor" => &["anchor"],
        "offset" => &["offset"],
        "gap" => &["gap"],
        _ => &[],
    }
}

// Plain Markdown also produces a box, but only explicit boxes can be closed.
#[derive(Default, PartialEq)]
enum Story {
    #[default]
    None,
    Plain,
    Box,
}

pub fn style_key(key: &str) -> bool {
    TYPE_KEYS.contains(&key)
        || matches!(
            key,
            "opacity"
                | "fill"
                | "ink"
                | "body"
                | "headings"
                | "pad"
                | "path"
                | "gradient"
                | "repeat"
                | "shape"
                | "rotation"
                | "text rotation"
                | "text direction"
                | "radius"
                | "align"
                | "valign"
                | "border"
                | "border width"
                | "border style"
                | "accent"
                | "accent width"
                | "accent side"
        )
}

#[derive(Default)]
struct Parser {
    metadata: ark_desktop::pdf::Metadata,
    values: values::Values,
    styles: std::collections::HashMap<String, Vec<(String, String)>>,
    defining: Option<String>,
    flow: Option<bool>,
    page: Option<Page>,
    landscape: Option<bool>,
    margin_line: Option<usize>,
    story: Story,
    defaults: Options,
    seen_defaults: bool,
    items: Vec<Item>,
    group: Option<GroupSpec>,
    skipped_depth: usize,
    dimensions: Vec<(&'static str, usize)>,
    skip_body: bool,
}

impl Parser {
    fn new(src: &str, pending: Option<usize>) -> Self {
        Self {
            values: values::Values::editing(src, pending),
            ..Self::default()
        }
    }

    fn read(&mut self, line: usize, kind: Kind, s: &str) -> Result<(), String> {
        if self.skipped_depth > 0 {
            match kind {
                Kind::Row | Kind::Layers => self.skipped_depth += 1,
                Kind::EndRow | Kind::EndLayers => self.skipped_depth -= 1,
                _ => {}
            }
            return Ok(());
        }
        if kind != Kind::Property {
            self.defining = None;
        }
        if matches!(kind, Kind::Row | Kind::Layers | Kind::Box) {
            self.dimensions.clear();
        }
        match kind {
            Kind::Style => {
                let name = s.split_whitespace().nth(1).unwrap().to_lowercase();
                self.skip_body = true;
                if !self.items.is_empty() || self.group.is_some() {
                    return Err(ark_desktop::locale::pick(
                        "Define styles before the first story or group.",
                        "Definer stiler før første tekst eller gruppe.",
                    )
                    .into());
                }
                if self.styles.contains_key(&name) {
                    return Err(ark_desktop::tr_format!(
                        "Style '{name}' is already defined.",
                        "Stilen «{name}» er allerede definert."
                    ));
                }
                self.styles.insert(name.clone(), Vec::new());
                self.defining = Some(name);
                self.skip_body = false;
            }
            Kind::Defaults => {
                self.skip_body =
                    self.seen_defaults || !self.items.is_empty() || self.group.is_some();
                self.seen_defaults = true;
                if self.skip_body {
                    return Err(ark_desktop::locale::pick(
                        "Use Defaults once at the start of the document.",
                        "Bruk Defaults én gang i starten av dokumentet.",
                    )
                    .into());
                }
            }
            Kind::Row | Kind::Layers => {
                if self.group.is_some() {
                    self.skipped_depth = 1;
                    return Err(ark_desktop::locale::pick(
                        "Nested groups are not supported. Close the current Row or Layers first.",
                        "Grupper kan ikke ligge inni hverandre. Avslutt Row eller Layers først.",
                    )
                    .into());
                }
                self.skip_body = false;
                self.story = Story::None;
                self.group = Some(GroupSpec::new(line, &self.defaults, kind == Kind::Layers));
            }
            Kind::EndRow | Kind::EndLayers => {
                let name = if kind == Kind::EndLayers {
                    "Layers"
                } else {
                    "Row"
                };
                let group = self.group.take().ok_or_else(|| {
                    ark_desktop::tr_format!(
                        "End {name} has no matching {name}.",
                        "End {name} mangler en tilhørende {name}."
                    )
                })?;
                let expected = group.name();
                self.story = Story::None;
                self.items.push(Item::Group(group));
                self.skip_body = false;
                if expected != name {
                    return Err(ark_desktop::tr_format!(
                        "Expected End {expected} here.",
                        "Forventet End {expected} her."
                    ));
                }
            }
            Kind::EndBox => {
                if self.story != Story::Box {
                    return Err(ark_desktop::locale::pick(
                        "End Box has no matching Box.",
                        "End Box mangler en tilhørende Box.",
                    )
                    .into());
                }
                self.story = Story::None;
            }
            Kind::Box | Kind::Legacy => {
                self.skip_body = false;
                if let Some(group) = &mut self.group {
                    if kind == Kind::Legacy {
                        self.skip_body = true;
                        return Err(ark_desktop::locale::pick(
                            "Use Box inside a group. Put the position on Row or Layers.",
                            "Bruk Box inne i en gruppe. Angi plassering på Row eller Layers.",
                        )
                        .into());
                    }
                    group.add_box(line);
                } else {
                    let mut options = self.defaults.clone();
                    if kind == Kind::Legacy {
                        self.skip_body = true;
                        options.legacy(s)?;
                        self.skip_body = false;
                    }
                    self.items.push(Item::Box(Spec::new(line, options)));
                }
                self.story = Story::Box;
                if kind == Kind::Box
                    && let Some(name) = s.split_whitespace().nth(1)
                {
                    let style = self.styles.get(&name.to_lowercase()).ok_or_else(|| {
                        ark_desktop::tr_format!(
                            "Unknown style '{name}'. Define Style {name} at the top.",
                            "Ukjent stil «{name}». Definer Style {name} øverst."
                        )
                    })?;
                    let options = if let Some(group) = &mut self.group {
                        &mut group.cells.last_mut().unwrap().spec.options
                    } else if let Some(Item::Box(spec)) = self.items.last_mut() {
                        &mut spec.options
                    } else {
                        unreachable!()
                    };
                    for (key, value) in style {
                        options.set(key, value, false)?;
                    }
                }
            }
            _ if self.skip_body => {}
            Kind::Property => {
                let (key, value) = s.split_once(':').ok_or(ark_desktop::locale::pick(
                    "Use an indented property such as fill: navy.",
                    "Bruk en egenskap med innrykk, for eksempel fill: navy.",
                ))?;
                let key = key.trim().to_ascii_lowercase();
                if let Some(field) = key.strip_prefix("pdf ") {
                    if !self.seen_defaults
                        || self.defining.is_some()
                        || self.group.is_some()
                        || !self.items.is_empty()
                    {
                        return Err(ark_desktop::locale::pick(
                            "Set PDF metadata in Defaults.",
                            "Angi PDF-metadata i Defaults.",
                        )
                        .into());
                    }
                    let value = value.trim();
                    let target = if field == "language" {
                        if !matches!(value, "en" | "nb") {
                            return Err(ark_desktop::locale::pick(
                                "Use en or nb for the PDF language.",
                                "Bruk en eller nb for PDF-språk.",
                            )
                            .into());
                        }
                        &mut self.metadata.language
                    } else {
                        self.metadata
                            .fields()
                            .into_iter()
                            .find(|(k, _, _)| *k == field)
                            .map(|(_, _, v)| v)
                            .ok_or_else(|| {
                                ark_desktop::locale::pick("Unknown PDF field.", "Ukjent PDF-felt.")
                                    .to_owned()
                            })?
                    };
                    if !target.is_empty() || value.is_empty() {
                        return Err(ark_desktop::locale::pick(
                            "Give each PDF field one value.",
                            "Angi én verdi for hvert PDF-felt.",
                        )
                        .into());
                    }
                    *target = value.into();
                    return Ok(());
                }
                if key.starts_with('$') {
                    if self.defining.is_some() || self.group.is_some() || !self.items.is_empty() {
                        return Err(ark_desktop::locale::pick(
                            "Define shared values in Defaults.",
                            "Definer delte verdier i Defaults.",
                        )
                        .into());
                    }
                    return self.values.check(line, &key, value.trim());
                }
                if key == "line style"
                    && (self.story != Story::Box || self.group.as_ref().is_some_and(|g| !g.layers))
                {
                    return Err(ark_desktop::locale::pick(
                        "Set line style on an empty standalone Box or a Box in Layers.",
                        "Bruk line style på en tom frittstående Box eller en Box i Layers.",
                    )
                    .into());
                }
                if matches!(
                    key.as_str(),
                    "image" | "image alt" | "image decorative" | "image height" | "fit"
                ) {
                    if self.story != Story::Box || self.defining.is_some() {
                        return Err(ark_desktop::locale::pick(
                            "Set images on an individual Box.",
                            "Angi bilder i én enkelt Box.",
                        )
                        .into());
                    }
                    let image = if let Some(group) = &mut self.group {
                        &mut group.cells.last_mut().unwrap().spec.options.image
                    } else if let Some(Item::Box(spec)) = self.items.last_mut() {
                        &mut spec.options.image
                    } else {
                        unreachable!()
                    };
                    let value = value.trim();
                    match key.as_str() {
                        "image" if value.is_empty() => {
                            return Err(ark_desktop::locale::pick(
                                "Give the image a relative file name.",
                                "Angi en relativ filsti for bildet.",
                            )
                            .into());
                        }
                        "image" if image.file.is_some() => {
                            return Err(ark_desktop::locale::pick(
                                "Use one image per box.",
                                "Bruk ett bilde per boks.",
                            )
                            .into());
                        }
                        "image" => image.file = Some((line, value.to_owned())),
                        "image alt" | "image decorative" if image.alt.is_some() => {
                            return Err(ark_desktop::locale::pick(
                                "Use either image alt or image decorative once per box.",
                                "Bruk enten image alt eller image decorative én gang per boks.",
                            )
                            .into());
                        }
                        "image alt" if value.is_empty() || value.contains(['\r', '\0']) => {
                            return Err(ark_desktop::locale::pick(
                                "Describe the image on one line or use image decorative: yes.",
                                "Beskriv bildet på én linje eller bruk image decorative: yes.",
                            )
                            .into());
                        }
                        "image alt" => image.alt = Some(value.to_owned()),
                        "image decorative" if value == "yes" => image.alt = Some(String::new()),
                        "image decorative" => {
                            return Err(ark_desktop::locale::pick(
                                "Use image decorative: yes or remove this property.",
                                "Bruk image decorative: yes eller fjern egenskapen.",
                            )
                            .into());
                        }
                        "image height" => image.height = length(value)?,
                        _ => {
                            image.cover = match value {
                                "cover" => true,
                                "contain" => false,
                                _ => {
                                    return Err(ark_desktop::locale::pick(
                                        "Choose fit: contain or fit: cover.",
                                        "Velg fit: contain eller fit: cover.",
                                    )
                                    .into());
                                }
                            }
                        }
                    }
                    return Ok(());
                }
                let value = value.trim();
                let value = if value.starts_with('$') {
                    if !values::supported(&key) {
                        return Err(ark_desktop::tr_format!(
                            "Use a literal value for '{key}'.",
                            "Angi verdien for «{key}» direkte."
                        ));
                    }
                    self.values.resolve(value)?
                } else {
                    value
                };
                let value = if matches!(key.as_str(), "body" | "headings") {
                    value.to_owned()
                } else {
                    value.to_ascii_lowercase()
                };
                if let Some(name) = &self.defining {
                    if !style_key(&key) {
                        return Err(ark_desktop::tr_format!(
                            "Set '{key}' outside Style. Use only text and appearance settings here.",
                            "Angi «{key}» utenfor Style. Bruk bare valg for tekst og utseende her."
                        ));
                    }
                    Options::default().set(&key, &value, false)?;
                    let style = self.styles.get_mut(name).unwrap();
                    if style.iter().any(|(field, _)| field == &key) {
                        return Err(ark_desktop::tr_format!(
                            "Set '{key}' once in this style.",
                            "Angi «{key}» bare én gang i stilen."
                        ));
                    }
                    style.push((key, value));
                    return Ok(());
                }
                if let Some(group) = &mut self.group {
                    // Reject two declarations of the same dimension in one
                    // header. Inheritance and local overrides use distinct headers.
                    let fields = dimensions(&key);
                    if let Some((field, first)) =
                        self.dimensions.iter().find(|(f, _)| fields.contains(f))
                    {
                        return Err(ark_desktop::tr_format!(
                            "The {field} is already set on line {first}. Use one value per header.",
                            "{field} er allerede angitt på linje {first}. Bruk én verdi per oppsettslinje."
                        ));
                    }
                    group.property(line, &key, &value)?;
                    self.dimensions
                        .extend(fields.iter().map(|&field| (field, line)));
                } else if let Some(Item::Box(spec)) = self.items.last_mut() {
                    spec.options.set(&key, &value, false)?;
                } else {
                    if key == "paper" {
                        if self.page.is_some() {
                            return Err(ark_desktop::locale::pick(
                                "Set paper only once in Defaults.",
                                "Angi paper bare én gang i Defaults.",
                            )
                            .into());
                        }
                        self.page = Some(Page::parse(&value)?);
                    } else if key == "orientation" {
                        if self.landscape.is_some() {
                            return Err(ark_desktop::locale::pick(
                                "Set orientation only once in Defaults.",
                                "Angi orientation bare én gang i Defaults.",
                            )
                            .into());
                        }
                        self.landscape = Some(match value.as_str() {
                            "landscape" => true,
                            "portrait" => false,
                            _ => {
                                return Err(ark_desktop::locale::pick(
                                    "Choose orientation: portrait or orientation: landscape.",
                                    "Velg orientation: portrait eller orientation: landscape.",
                                )
                                .into());
                            }
                        });
                    } else if key == "mode" {
                        if self.flow.is_some() {
                            return Err(ark_desktop::locale::pick(
                                "Set mode only once in Defaults.",
                                "Angi mode bare én gang i Defaults.",
                            )
                            .into());
                        }
                        self.flow = Some(match value.as_str() {
                            "single" => false,
                            "flow" => true,
                            _ => {
                                return Err(ark_desktop::locale::pick(
                                    "Choose mode: single or mode: flow in Defaults.",
                                    "Velg mode: single eller mode: flow i Defaults.",
                                )
                                .into());
                            }
                        });
                    } else {
                        self.defaults.set(&key, &value, true)?;
                        if key == "margin" {
                            self.margin_line = Some(line);
                        }
                    }
                }
            }
            Kind::Fenced | Kind::Markdown => {
                if self.story == Story::None {
                    if s.trim().is_empty() {
                        return Ok(());
                    }
                    if let Some(group) = &self.group {
                        return Err(ark_desktop::tr_format!(
                            "Start a Box before writing text in this group, or use End {} to continue below it.",
                            "Start en Box før du skriver i gruppen, eller bruk End {} for å fortsette under den.",
                            group.name()
                        ));
                    }
                    self.items
                        .push(Item::Box(Spec::new(line, self.defaults.clone())));
                    self.story = Story::Plain;
                }
                let spec = if let Some(group) = &mut self.group {
                    &mut group.cells.last_mut().expect("active group box").spec
                } else {
                    let Some(Item::Box(spec)) = self.items.last_mut() else {
                        unreachable!()
                    };
                    spec
                };
                spec.text.push_str(s);
                spec.text.push('\n');
            }
        }
        Ok(())
    }
}

/// Stop immediately after the header, before its local properties. The
/// typography editor can then preview removing an override without laying out.
pub fn inherited_type(src: &str, header: usize) -> (TypeSizes, Family, Option<Family>) {
    let mut parser = Parser::new(src, None);
    for (index, entry) in structure::scan(src).take(header).enumerate() {
        let s = entry
            .content
            .trim_start_matches('\u{feff}')
            .trim_end_matches(['\n', '\r']);
        let _ = parser.read(index + 1, entry.kind, s);
    }
    let options = if let Some(group) = &parser.group {
        group
            .cells
            .last()
            .map_or(&group.options, |cell| &cell.spec.options)
    } else if let Some(Item::Box(spec)) = parser.items.last() {
        &spec.options
    } else {
        &parser.defaults
    };
    (options.sizes, options.body, options.headings)
}

pub fn parse(src: &str) -> (Vec<Item>, Vec<Issue>) {
    let (items, issues, _, _, _) = document(src, None);
    (items, issues)
}

pub fn document(
    src: &str,
    pending: Option<usize>,
) -> (
    Vec<Item>,
    Vec<Issue>,
    bool,
    Page,
    ark_desktop::pdf::Metadata,
) {
    let mut parser = Parser::new(src, pending);
    let mut issues = Vec::new();
    let mut empty_styles = Vec::new();
    let mut entries = structure::scan_editing(src, pending).enumerate().peekable();
    while let Some((idx, entry)) = entries.next() {
        let (kind, raw) = (entry.kind, entry.content);
        let line = idx + 1;
        if pending == Some(line) && kind == Kind::Property {
            continue;
        }
        let s = raw
            .trim_start_matches('\u{feff}')
            .trim_end_matches(['\n', '\r']);
        if let Err(mut message) = parser.read(line, kind, s) {
            if kind == Kind::Property
                && let Some((key, value)) = s.split_once(':')
                && values::supported(&key.trim().to_ascii_lowercase())
                && let Some(def) = parser.values.get(value.trim())
            {
                message = ark_desktop::tr_format!(
                    "{} (line {}) for '{}'. {message}",
                    "{} (linje {}) for «{}». {message}",
                    def.name,
                    def.line,
                    key.trim()
                );
            }
            issues.push(Issue { line, message });
        } else if kind == Kind::Style
            && entries
                .peek()
                .is_none_or(|(_, next)| next.kind != Kind::Property)
        {
            empty_styles.push(Issue{line,message:ark_desktop::locale::pick("Add at least one property below Style, or indent the header one space to keep it as prose.", "Legg til minst én egenskap under Style, eller rykk linjen inn ett mellomrom for å beholde den som tekst.").into()});
        }
    }
    issues.extend(empty_styles);
    if let Some(group) = parser.group {
        issues.push(Issue {
            line: group.line,
            message: ark_desktop::tr_format!(
                "Missing End {}. Close the group after its last box.",
                "Mangler End {}. Avslutt gruppen etter siste boks.",
                group.name()
            ),
        });
        // Preview the work in progress, but never export an unclosed group.
        if !group.cells.is_empty() {
            parser.items.push(Item::Group(group))
        }
    }
    // Apply orientation after the complete header so property order never matters.
    let page = parser.page.unwrap_or_default().oriented(parser.landscape);
    if let Some(line) = parser.margin_line
        && let Err(message) = page.check_margin(parser.defaults.margin)
    {
        issues.push(Issue { line, message });
    }
    (
        parser.items,
        issues,
        parser.flow.unwrap_or(false),
        page,
        parser.metadata,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_keywords_are_case_insensitive_and_stay_out_of_markdown() {
        let text = "\u{feff}rOw\r\n  GAP: 3\r\nBox\r\nA\r\nBox\r\nB\r\nEND ROW\r\n\r\nAfter";
        let (items, issues) = parse(text);
        assert!(issues.is_empty());
        let [Item::Group(row), Item::Box(after)] = items.as_slice() else {
            panic!()
        };
        assert_eq!(row.line, 1);
        assert_eq!(row.cells.len(), 2);
        assert_eq!(row.cells[0].spec.text, "A\n");
        assert_eq!(row.cells[1].spec.line, 5);
        assert_eq!(after.text, "After\n");
        assert_eq!(after.line, 9);
    }

    #[test]
    fn fenced_row_markers_are_literal_even_inside_a_row() {
        let (items, issues) = parse("Row\nBox\n~~~\nEnd Row\nRow\nBox\n~~~\nBox\nB\nEnd Row");
        assert!(issues.is_empty());
        let [Item::Group(row)] = items.as_slice() else {
            panic!()
        };
        assert_eq!(row.cells.len(), 2);
        assert!(row.cells[0].spec.text.contains("End Row\nRow\nBox"));
    }

    #[test]
    fn invalid_list_reports_its_line_and_recovers_for_the_next_box() {
        let (items, issues) = parse("Row\n  widths: auto, , 2\nBox\nFirst\nEnd Row\nBox\nSecond");
        assert_eq!(issues[0].line, 2);
        let [Item::Group(_), Item::Box(spec)] = items.as_slice() else {
            panic!()
        };
        assert_eq!(spec.text, "Second\n");
    }

    #[test]
    fn end_box_is_optional_and_respects_fenced_markdown() {
        let text =
            "Box\r\n~~~\r\nEnd Box\r\n~~~\r\nMore\r\neNd BoX  \r\n\r\n# After\r\nStill outside";
        let (items, issues) = parse(text);
        assert!(issues.is_empty());
        let [Item::Box(first), Item::Box(second)] = items.as_slice() else {
            panic!()
        };
        assert_eq!(first.text, "~~~\nEnd Box\n~~~\nMore\n");
        assert_eq!(second.line, 8);
        assert_eq!(second.text, "# After\nStill outside\n");
        let (items, issues) = parse("Box at 10 10 size 180 40\nA\nEnd Box");
        assert!(issues.is_empty());
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn an_end_box_must_close_an_explicit_box() {
        for (src, line) in [
            ("End Box", 1),
            ("Text\nEnd Box", 2),
            ("Box\nEnd Box\nEnd Box", 3),
            ("Row\nBox\nText\nEnd Row\nEnd Box", 5),
        ] {
            let (_, issues) = parse(src);
            assert_eq!(issues.len(), 1);
            assert_eq!(issues[0].line, line);
            assert!(issues[0].message.contains("no matching Box"));
        }
    }
}

#[cfg(test)]
mod styles {
    use super::*;
    #[test]
    fn styles_apply_only_declared_settings_after_the_row() {
        let text = "Defaults\n  font: 10\nStyle Note\n  font: 12\n  fill: mint\nRow\n  font: 9\n  pad: 3\n  Box Note\n    font: 15\n\n    One\n  Box Note\n    Two\n  Box\n    Three\nEnd Row\nBox Note\nOutside";
        for (src, size) in [
            (text.to_owned(), 12.),
            (text.replace("font: 12", "font: 14"), 14.),
        ] {
            let p = crate::paper::Paper::layout(&src);
            assert!(p.issues.is_empty(), "{:?}", p.issues);
            assert_eq!(
                p.blocks
                    .iter()
                    .map(|b| b.frame.sizes.body)
                    .collect::<Vec<_>>(),
                [15., size, 9., size]
            );
            assert_eq!(p.blocks[1].frame.pad, 3. * MM);
            assert_eq!(p.blocks[3].frame.pad, 0.);
        }
    }
    #[test]
    fn unknown_duplicate_and_invalid_styles_report_the_source_line() {
        assert!(
            parse("Style Guide\nAn introduction").1[0]
                .message
                .contains("prose")
        );
        for (src, n) in [
            ("Box Missing", 1),
            ("Style Note\nStyle Note", 2),
            ("Style Note\n  width: 11", 2),
            ("Style Note\n  fill: missing", 2),
            ("Style Note\n  ink: navy\n  ink: blue", 3),
        ] {
            assert_eq!(parse(src).1[0].line, n);
        }
        assert_eq!(
            lines("Box contents\nStyle and prose\n")
                .filter(|(k, _)| *k == Kind::Markdown)
                .count(),
            2
        );
    }
}
