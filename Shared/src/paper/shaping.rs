// Shape each run once. Preview, print and PDF consume identical glyph IDs and advances.
use super::*;
use crate::syntax::Token;
use krilla::text::Font;
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
};
use unicode_bidi::{BidiInfo, Level};
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Typeface {
    name: String,
    pub face: FontRef<'static>,
    pub font: skrifa::Font,
    metrics: skrifa::metrics::Metrics,
    pub pdf: Font,
}

thread_local! {
    static FONTS:Vec<Rc<Typeface>>=load();
}
fn typeface(data: &'static [u8], index: u32, face: FontRef<'static>) -> Option<Rc<Typeface>> {
    if !font_engine::can_embed(data, &face) {
        return None;
    }
    let font = skrifa::Font::new(data, index)?;
    let metrics = face.metrics(Size::unscaled(), LocationRef::default());
    if metrics.units_per_em == 0 {
        return None;
    }
    let name = crate::fonts::postscript_name(&face).unwrap_or_default();
    let bytes: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync> = std::sync::Arc::new(data);
    let pdf = Font::new(bytes.into(), index)?;
    Some(Rc::new(Typeface {
        name,
        face,
        font,
        metrics,
        pdf,
    }))
}

pub(super) fn math_run(id: u16, ch: char, size: f64) -> Run {
    use super::formula::font::DATA;
    thread_local! {
        static MATH: Rc<Typeface> = typeface(DATA, 0, FontRef::new(DATA).unwrap()).expect("bundled Latin Modern Math");
    }
    Run {
        font: MATH.with(Rc::clone),
        text: ch.to_string(),
        glyphs: vec![Glyph {
            id: id.into(),
            advance: 0.,
            dx: 0.,
            dy: 0.,
            bytes: 0..ch.len_utf8(),
        }],
        x: 0.,
        shift: 0.,
        size,
        token: None,
    }
}
fn load() -> Vec<Rc<Typeface>> {
    let mut fonts = vec![];
    for data in crate::fonts::files() {
        for (index, face) in crate::fonts::faces(data) {
            fonts.extend(typeface(data, index, face));
        }
    }
    // Keep the editor usable on a minimal installation without optional fonts.
    static FALLBACK: std::sync::OnceLock<eframe::egui::FontDefinitions> =
        std::sync::OnceLock::new();
    for data in FALLBACK.get_or_init(Default::default).font_data.values() {
        let bytes: &'static [u8] = data.font.as_ref().as_ref();
        if let Ok(face) = FontRef::from_index(bytes, data.index) {
            fonts.extend(typeface(bytes, data.index, face));
        }
    }
    fonts
}
fn select(face: Face, cluster: &str, requested: Option<&str>) -> Rc<Typeface> {
    let supports = |f: &&Rc<Typeface>| {
        cluster.chars().all(|ch| {
            matches!(ch, '\u{fe0f}' | '\u{fe0e}' | '\u{200d}')
                || f.font.charmap().map_unicode(ch).is_some()
        })
    };
    FONTS.with(|fonts| {
        if let Some(name) = requested
            && let Some(found) = fonts.iter().find(|f| f.name == name && supports(f))
        {
            return found.clone();
        }
        let names = face.font_names();
        names
            .iter()
            .find_map(|name| fonts.iter().find(|f| f.name == *name && supports(f)))
            .or_else(|| fonts.iter().find(supports))
            .unwrap_or(&fonts[0])
            .clone()
    })
}

#[derive(Clone)]
pub(super) struct Glyph {
    pub id: u32,
    pub advance: f64,
    pub dx: f64,
    pub dy: f64,
    pub bytes: Range<usize>,
}
#[derive(Clone)]
pub(super) struct Run {
    pub font: Rc<Typeface>,
    pub text: String,
    pub glyphs: Vec<Glyph>,
    pub x: f64,
    pub shift: f64,
    pub size: f64,
    pub token: Option<Token>,
}
impl Line {
    pub(super) fn ink_bounds(&self) -> (f64, f64, f64, f64) {
        let (mut l, mut r, mut t, mut b) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
        );
        for run in &self.runs {
            let metrics = run
                .font
                .face
                .glyph_metrics(Size::unscaled(), LocationRef::default());
            let k = run.size / f64::from(run.font.metrics.units_per_em);
            let mut x = run.x;
            for g in &run.glyphs {
                if let Some(a) = metrics.bounds(GlyphId::new(g.id)) {
                    l = l.min(x + g.dx + a.x_min as f64 * k);
                    r = r.max(x + g.dx + a.x_max as f64 * k);
                    t = t.max(run.shift + g.dy + a.y_max as f64 * k);
                    b = b.min(run.shift + g.dy + a.y_min as f64 * k);
                }
                x += g.advance;
            }
        }
        if l.is_finite() {
            (l, r, t, b)
        } else {
            (0., self.width, self.ascent, -self.descent)
        }
    }
}
struct Piece<'a> {
    span: &'a Span,
    source: Option<usize>,
    level: Level,
    content: Content,
    width: f64,
    ascent: f64,
    descent: f64,
    space: bool,
    can_break: bool,
    newline: bool,
}
enum Content {
    Text(Run),
    Formula(formula::Placement),
    Break,
}
impl Typesetter {
    fn shape(&self, font: Rc<Typeface>, text: &str, level: Level, size: f64, tracking: f64) -> Run {
        let shaped = font_engine::shape(
            &font.font,
            text,
            level.is_rtl(),
            self.language.as_ref(),
            self.digits,
        );
        let k = size / f64::from(font.metrics.units_per_em);
        let mut bounds: Vec<_> = shaped
            .glyph_infos()
            .iter()
            .map(|g| g.cluster as usize)
            .collect();
        bounds.push(text.len());
        bounds.sort_unstable();
        bounds.dedup();
        let glyphs = shaped
            .glyph_infos()
            .iter()
            .zip(shaped.glyph_positions())
            .enumerate()
            .map(|(index, (g, p))| {
                // Offset only the trailing edge of a shaped cluster. Do not
                // separate combining marks or interrupt joining RTL scripts.
                let spacing = if level.is_rtl()
                    || shaped
                        .glyph_infos()
                        .get(index + 1)
                        .is_some_and(|next| next.cluster == g.cluster)
                {
                    0.
                } else {
                    tracking
                };
                let start = g.cluster as usize;
                let end = bounds[bounds.partition_point(|v| *v <= start)];
                Glyph {
                    id: g.glyph_id,
                    advance: p.x_advance as f64 * k + spacing,
                    dx: p.x_offset as f64 * k,
                    dy: p.y_offset as f64 * k,
                    bytes: start..end,
                }
            })
            .collect();
        Run {
            font,
            text: text.to_owned(),
            glyphs,
            x: 0.,
            shift: 0.,
            size,
            token: None,
        }
    }

    pub(super) fn layout(
        &mut self,
        spans: &[Span],
        face: Face,
        size: f64,
        options: LineLayout,
    ) -> Vec<Line> {
        self.layout_runs(spans, face, size, options, &[])
    }
    fn layout_runs(
        &mut self,
        spans: &[Span],
        face: Face,
        size: f64,
        options: LineLayout,
        styles: &[(&str, f64)],
    ) -> Vec<Line> {
        let mut pieces = Vec::new();
        let limit = options.wrap_width.unwrap_or(f64::INFINITY);
        for (index, span) in spans.iter().enumerate() {
            let tracking = if span.code || span.footnote.is_some() {
                0.
            } else {
                options.tracking.unwrap_or_default()
            };
            let requested = styles.get(index).map(|s| s.0);
            let size = styles.get(index).map_or(size, |s| s.1);
            let face = if span.code {
                Face::Mono
            } else {
                face.with_emphasis(span.bold, span.italic)
            };
            let em = if span.code && !options.code {
                size * self.style.code.inline_scale
            } else {
                size
            };
            let source = span.source.as_ref().map(|r| r.start);
            if let Some(math) = &span.math {
                let graphic =
                    self.formula_graphic(&span.text, math, face, em, options.display_math);
                let scale = graphic.scale(
                    options.wrap_width.map(|w| w - options.first_indent),
                    self.formula_height,
                );
                pieces.push(Piece {
                    span,
                    source,
                    level: Level::ltr(),
                    width: graphic.width * scale,
                    ascent: graphic.ascent * scale,
                    descent: graphic.descent * scale,
                    content: Content::Formula(formula::Placement {
                        x: 0.,
                        scale,
                        graphic,
                    }),
                    space: false,
                    can_break: true,
                    newline: false,
                });
                continue;
            }
            let shift = em
                * match span.script {
                    1 => 0.32,
                    -1 => -0.17,
                    _ => 0.,
                };
            let em = if span.script == 0 { em } else { em * 0.72 };
            let text = &span.text;
            let bidi = BidiInfo::new(text, None);
            let mut breaks = unicode_linebreak::linebreaks(text).peekable();
            let mut tokens = span.tokens.iter().peekable();
            let mut clusters = text.grapheme_indices(true).peekable();
            let mut chars = 0;
            while let Some((start, first)) = clusters.next() {
                let offset = source.map(|s| s + chars);
                chars += first.chars().count();
                let level = bidi.levels[start];
                if matches!(first, "\r" | "\n" | "\r\n") {
                    pieces.push(Piece {
                        span,
                        source: offset,
                        level,
                        content: Content::Break,
                        width: 0.,
                        ascent: em * 0.8,
                        descent: em * 0.2,
                        space: true,
                        can_break: true,
                        newline: true,
                    });
                    continue;
                }
                while breaks.peek().is_some_and(|(n, _)| *n <= start) {
                    breaks.next();
                }
                while tokens.peek().is_some_and(|(r, _)| r.end <= start) {
                    tokens.next();
                }
                let token = tokens
                    .peek()
                    .filter(|(r, _)| r.contains(&start))
                    .map(|(_, t)| *t);
                let space = first == " " || first == "\t";
                let font = select(face, first, requested);
                let mut end = start + first.len();
                while let Some(&(at, next)) = clusters.peek() {
                    if space
                        || next.chars().any(char::is_whitespace)
                        || bidi.levels[at] != level
                        || breaks.peek().is_some_and(|(n, _)| *n <= at)
                        || tokens
                            .peek()
                            .is_some_and(|(r, _)| r.contains(&start) != r.contains(&at))
                        || !Rc::ptr_eq(&font, &select(face, next, requested))
                    {
                        break;
                    }
                    end = at + next.len();
                    chars += next.chars().count();
                    clusters.next();
                }
                let can_break = space || breaks.peek().is_some_and(|(n, _)| *n == end);
                let value = if first == "\t" {
                    "    "
                } else {
                    &text[start..end]
                };
                let mut run = self.shape(font.clone(), value, level, em, tracking);
                let width: f64 = run.glyphs.iter().map(|g| g.advance).sum();
                let k = em / f64::from(font.metrics.units_per_em);
                let ascent = f64::from(font.metrics.ascent) * k + shift;
                let descent = -f64::from(font.metrics.descent) * k - shift;
                let mut emit = |mut run: Run, width, source, can_break| {
                    run.shift = shift;
                    run.token = token;
                    pieces.push(Piece {
                        span,
                        source,
                        level,
                        width,
                        ascent,
                        descent,
                        space,
                        can_break,
                        newline: false,
                        content: Content::Text(run),
                    });
                };
                if width > limit - options.first_indent && value.graphemes(true).nth(1).is_some() {
                    let mut i = 0;
                    for cluster in value.graphemes(true) {
                        run = self.shape(font.clone(), cluster, level, em, tracking);
                        let w = run.glyphs.iter().map(|g| g.advance).sum();
                        emit(run, w, offset.map(|v| v + i), true);
                        i += cluster.chars().count();
                    }
                } else {
                    emit(run, width, offset, can_break);
                }
            }
        }
        let mut lines = Vec::new();
        let mut start = 0;
        let mut continuation = 0.;
        while start < pieces.len() {
            if options.code && (start == 0 || pieces[start - 1].newline) {
                let spaces = pieces[start..]
                    .iter()
                    .take_while(|p| p.space && !p.newline)
                    .take(40)
                    .map(|p| p.width)
                    .sum::<f64>();
                continuation = (spaces + size * 1.2).min(limit * 0.26);
            }
            let inset = if start == 0 {
                options.first_indent
            } else if options.code && !pieces[start - 1].newline {
                continuation
            } else {
                0.
            };
            let mut end = start;
            let mut last = start;
            let mut x = 0.;
            while let Some(p) = pieces.get(end) {
                if end > start && !p.space && x + p.width > limit - inset + 0.01 {
                    if last > start {
                        end = last;
                    }
                    break;
                }
                x += p.width;
                end += 1;
                if p.can_break {
                    last = end;
                }
                if p.newline {
                    break;
                }
            }
            let row = &pieces[start..end];
            // Preserve logical reading order separately from the visual bidirectional runs.
            let logical_text = row
                .iter()
                .map(|p| match &p.content {
                    Content::Text(r) => r.text.as_str(),
                    Content::Formula(f) => f.graphic.actual_text.as_str(),
                    Content::Break => "",
                })
                .collect();
            let mut line = Line {
                tracking: (options.tracking.unwrap_or_default() * 1000. / size).round() as i16,
                tag: Default::default(),
                base_face: face,
                base_size: size,
                logical_text,
                width: 0.,
                inset,
                ascent: 0.,
                descent: 0.,
                runs: vec![],
                decorations: vec![],
                formulas: vec![],
                source: row.iter().find_map(|p| p.source),
            };
            let levels: Vec<_> = row.iter().map(|p| p.level).collect();
            let mut x = 0.;
            let mut decorated = None;
            for i in BidiInfo::reorder_visual(&levels) {
                let p = &row[i];
                let s = p.span;
                line.ascent = line.ascent.max(p.ascent);
                line.descent = line.descent.max(p.descent);
                match &p.content {
                    Content::Text(run) => {
                        let mut run = run.clone();
                        run.x = x;
                        if let Some(last) = line.runs.last_mut()
                            && Rc::ptr_eq(&run.font, &last.font)
                            && last.size == run.size
                            && last.shift == run.shift
                            && last.token == run.token
                            && !p.level.is_rtl()
                        {
                            let n = last.text.len();
                            last.text.push_str(&run.text);
                            last.glyphs.extend(run.glyphs.into_iter().map(|mut g| {
                                g.bytes = g.bytes.start + n..g.bytes.end + n;
                                g
                            }));
                        } else {
                            line.runs.push(run);
                        }
                    }
                    Content::Formula(f) => {
                        let mut f = f.clone();
                        f.x = x;
                        line.formulas.push(f);
                    }
                    Content::Break => {}
                }
                if s.strike || s.highlight || s.underline || s.link.is_some() {
                    if decorated == Some(std::ptr::from_ref(s)) {
                        line.decorations.last_mut().unwrap().right = x + p.width;
                    } else {
                        line.decorations.push(Decoration {
                            left: x,
                            right: x + p.width,
                            strike: s.strike,
                            highlight: s.highlight,
                            underline: s.underline || s.link.is_some(),
                            footnote: s.footnote,
                            link: s.link.clone(),
                            link_label: s
                                .link
                                .as_ref()
                                .map(|_| s.text.chars().take(1024).collect()),
                            book_target: s.book_target,
                            title: s.title.clone(),
                        });
                    }
                    decorated = Some(std::ptr::from_ref(s));
                } else {
                    decorated = None;
                }
                x += p.width;
                if !p.space || options.wrap_width.is_none() {
                    line.width = x;
                }
            }
            lines.push(line);
            start = end;
        }
        lines
    }
}

/// Named fonts use the same embedding checks and glyph fallback as document styles.
pub fn print_fonts() -> Vec<String> {
    FONTS.with(|fonts| {
        fonts
            .iter()
            .map(|f| f.name.clone())
            .filter(|s| !s.is_empty())
            .collect()
    })
}
pub struct PrintLine(pub(super) Line);
impl PrintLine {
    /// Text, PostScript face, point size, horizontal origin and advance of each painted run.
    pub fn positioned_runs(&self) -> impl Iterator<Item = (&str, &str, f64, f64, f64)> {
        self.0.runs.iter().map(|r| {
            (
                r.text.as_str(),
                r.font.name.as_str(),
                r.size,
                r.x,
                r.glyphs.iter().map(|g| g.advance).sum(),
            )
        })
    }

    pub fn metrics(&self) -> (f64, f64, f64) {
        (self.0.width, self.0.ascent, self.0.descent)
    }
}
pub fn print_lines(runs: &[(&str, &str, f64)], width: f64) -> Vec<PrintLine> {
    let spans: Vec<_> = runs
        .iter()
        .map(|(text, _, _)| Span {
            text: (*text).into(),
            ..Default::default()
        })
        .collect();
    let styles: Vec<_> = runs.iter().map(|&(_, name, size)| (name, size)).collect();
    Typesetter::default()
        .layout_runs(
            &spans,
            Face::Mono,
            12.,
            LineLayout {
                wrap_width: Some(width),
                ..Default::default()
            },
            &styles,
        )
        .into_iter()
        .map(PrintLine)
        .collect()
}
