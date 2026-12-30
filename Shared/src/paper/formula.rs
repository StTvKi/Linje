#[cfg(target_os = "macos")]
use std::{ffi::c_void, rc::Rc};

#[cfg(target_os = "macos")]
use core_foundation::base::{CFType, TCFType};
#[cfg(target_os = "macos")]
use core_graphics::{
    context::CGContext,
    geometry::{CGPoint, CGRect, CGSize},
};
#[cfg(target_os = "macos")]
use foreign_types::ForeignType;

#[cfg(target_os = "macos")]
use super::{CTLineDraw, Face, Line, Native, Typesetter};
#[cfg(windows)]
use super::{Canvas, Face, Line, Typesetter};
use crate::math::{Accent, Expression, FractionStyle, Variant};
use skrifa::raw::tables::math::{MathConstant as C, StretchAxis};
pub(super) mod font;
mod row;

#[cfg(windows)]
use std::rc::Rc;

#[cfg(target_os = "macos")]
#[repr(C)]
struct Callbacks {
    version: isize,
    dealloc: unsafe extern "C" fn(*mut c_void),
    ascent: unsafe extern "C" fn(*mut c_void) -> f64,
    descent: unsafe extern "C" fn(*mut c_void) -> f64,
    width: unsafe extern "C" fn(*mut c_void) -> f64,
}

#[cfg(target_os = "macos")]
#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    pub(super) static kCTRunDelegateAttributeName: core_foundation::string::CFStringRef;
    fn CTRunDelegateCreate(callbacks: *const Callbacks, metrics: *mut c_void) -> Native;
}

pub(super) struct Graphic {
    pub(super) width: f64,
    pub(super) ascent: f64,
    pub(super) descent: f64,
    marks: Vec<Mark>,
    italic: f64,
    attachment: Option<f64>,
    pub(super) actual_text: String,
}

enum Mark {
    Glyph {
        id: u16,
        ch: char,
        x: f64,
        y: f64,
        size: f64,
    },
    Text {
        x: f64,
        y: f64,
        line: Line,
    },
    Rule {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
}

#[derive(Clone)]
pub(super) struct Placement {
    #[cfg(target_os = "macos")]
    pub(super) position: isize,
    pub(super) x: f64,
    pub(super) scale: f64,
    pub(super) graphic: Rc<Graphic>,
}

impl Placement {
    #[cfg(target_os = "macos")]
    pub(super) fn draw(&self, canvas: &CGContext, x: f64, baseline: f64) {
        use core_graphics::{
            data_provider::CGDataProvider, font::CGFont, geometry::CGAffineTransform,
        };
        thread_local! {
            static MATH: CGFont = CGFont::from_data_provider(CGDataProvider::from_buffer(
                std::sync::Arc::new(font::DATA)
            )).expect("bundled Latin Modern Math");
        }
        canvas.save();
        canvas.translate(x + self.x, baseline);
        canvas.scale(self.scale, self.scale);
        for mark in &self.graphic.marks {
            match mark {
                Mark::Glyph { id, x, y, size, .. } => {
                    MATH.with(|font| canvas.set_font(font));
                    canvas.set_font_size(*size);
                    canvas.set_text_matrix(&CGAffineTransform::new(1., 0., 0., 1., 0., 0.));
                    canvas.show_glyphs_at_positions(&[*id], &[CGPoint::new(*x, *y)]);
                }
                Mark::Text { x, y, line } => {
                    canvas.set_text_position(*x, *y);
                    unsafe { CTLineDraw(line.native.0, canvas.as_ptr().cast()) };
                }
                Mark::Rule { x, y, w, h } => {
                    canvas.fill_rect(CGRect::new(&CGPoint::new(*x, *y), &CGSize::new(*w, *h)));
                }
            }
        }
        canvas.restore();
    }
    #[cfg(windows)]
    pub(super) fn draw(&self, canvas: &mut Canvas, x: f64, baseline: f64) {
        for mark in &self.graphic.marks {
            match mark {
                Mark::Glyph {
                    id,
                    ch,
                    x: a,
                    y,
                    size,
                } => {
                    let run = super::shaping::math_run(*id, *ch, *size);
                    canvas.runs(
                        &[run],
                        x + self.x + a * self.scale,
                        baseline - y * self.scale,
                        self.scale,
                    );
                }
                Mark::Text { x: a, y, line } => canvas.text(
                    line,
                    x + self.x + a * self.scale,
                    baseline - y * self.scale,
                    self.scale,
                ),
                Mark::Rule { x: a, y, w, h } => canvas.rect(
                    x + self.x + a * self.scale,
                    baseline - (y + h) * self.scale,
                    w * self.scale,
                    h * self.scale,
                ),
            }
        }
    }
}

impl Graphic {
    fn empty() -> Self {
        Self {
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
            marks: Vec::new(),
            italic: 0.,
            attachment: None,
            actual_text: String::new(),
        }
    }

    fn text(text: &str, size: f64, face: Face, typesetter: &mut Typesetter) -> Self {
        let Some(line) = typesetter.unwrapped(text, face, size) else {
            return Self::empty();
        };
        Self {
            width: line.width,
            ascent: line.ascent,
            descent: line.descent,
            marks: vec![Mark::Text {
                x: 0.0,
                y: 0.0,
                line,
            }],
            ..Self::empty()
        }
    }

    fn place(&mut self, child: Self, x: f64, y: f64) {
        self.width = self.width.max(x + child.width);
        self.ascent = self.ascent.max(y + child.ascent);
        self.descent = self.descent.max(child.descent - y);
        self.marks
            .extend(child.marks.into_iter().map(|mark| match mark {
                Mark::Glyph {
                    id,
                    ch,
                    size,
                    x: a,
                    y: b,
                } => Mark::Glyph {
                    id,
                    ch,
                    size,
                    x: a + x,
                    y: b + y,
                },
                Mark::Text { x: a, y: b, line } => Mark::Text {
                    x: a + x,
                    y: b + y,
                    line,
                },
                Mark::Rule { x: a, y: b, w, h } => Mark::Rule {
                    x: a + x,
                    y: b + y,
                    w,
                    h,
                },
            }));
    }

    pub(super) fn scale(&self, max_width: Option<f64>, max_height: Option<f64>) -> f64 {
        max_width
            .map_or(1.0, |width| width.max(1.0) / self.width.max(1.0))
            .min(max_height.map_or(1.0, |height| height / (self.ascent + self.descent).max(1.0)))
            .min(1.0)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn run_delegate(&self, scale: f64) -> Option<CFType> {
        unsafe extern "C" fn width(ptr: *mut c_void) -> f64 {
            unsafe { (*ptr.cast::<[f64; 3]>())[0] }
        }
        unsafe extern "C" fn ascent(ptr: *mut c_void) -> f64 {
            unsafe { (*ptr.cast::<[f64; 3]>())[1] }
        }
        unsafe extern "C" fn descent(ptr: *mut c_void) -> f64 {
            unsafe { (*ptr.cast::<[f64; 3]>())[2] }
        }
        unsafe extern "C" fn drop_metrics(ptr: *mut c_void) {
            drop(unsafe { Box::from_raw(ptr.cast::<[f64; 3]>()) });
        }
        let callbacks = Callbacks {
            version: 1,
            dealloc: drop_metrics,
            ascent,
            descent,
            width,
        };
        let metrics = Box::into_raw(Box::new([
            self.width * scale,
            self.ascent * scale,
            self.descent * scale,
        ]));
        // Core Text copies the callback table and owns the metrics until deallocation.
        let delegate = unsafe { CTRunDelegateCreate(&callbacks, metrics.cast()) };
        if delegate.is_null() {
            drop(unsafe { Box::from_raw(metrics) });
            None
        } else {
            Some(unsafe { CFType::wrap_under_create_rule(delegate) })
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Display,
    Text,
    Script,
    ScriptScript,
}

#[derive(Clone, Copy)]
struct Style {
    base: f64,
    level: Level,
    cramped: bool,
    variant: Variant,
}

impl Style {
    fn display(self) -> bool {
        self.level == Level::Display
    }

    fn em(self) -> f64 {
        let scale = match self.level {
            Level::Display | Level::Text => 1.,
            Level::Script => font::percent(C::ScriptPercentScaleDown),
            Level::ScriptScript => font::percent(C::ScriptScriptPercentScaleDown),
        };
        (self.base * scale).max(3.)
    }

    fn script(self) -> Self {
        let level = match self.level {
            Level::Display | Level::Text => Level::Script,
            _ => Level::ScriptScript,
        };
        Self { level, ..self }
    }

    fn cramped(self) -> Self {
        Self {
            cramped: true,
            ..self
        }
    }

    fn metric(self, key: C) -> f64 {
        font::measure(key, self.em())
    }

    fn axis(self) -> f64 {
        self.metric(C::AxisHeight)
    }
}

struct Layout<'a> {
    face: Face,
    typesetter: &'a mut Typesetter,
}

impl Graphic {
    pub(super) fn prepare(
        expression: &Expression,
        face: Face,
        size: f64,
        typesetter: &mut Typesetter,
        display: bool,
    ) -> Self {
        let style = Style {
            base: if display {
                size
            } else {
                size * typesetter.style.graphics.inline_math_scale
            },
            level: if display { Level::Display } else { Level::Text },
            variant: if matches!(face, Face::Text { bold: true, .. }) {
                Variant::Bold
            } else {
                Variant::Normal
            },
            cramped: false,
        };
        let mut graphic = Layout { face, typesetter }.layout(expression, style);
        graphic.actual_text = expression.linear_text();
        graphic.ascent = graphic.ascent.max(0.);
        graphic.descent = graphic.descent.max(0.);
        graphic.width = (graphic.width + graphic.italic).max(0.);
        graphic
    }

    fn rule(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.ascent = self.ascent.max(y + h);
        self.descent = self.descent.max(-y);
        self.width = self.width.max(x + w);
        self.marks.push(Mark::Rule { x, y, w, h });
    }

    fn centered(self, axis: f64) -> Self {
        let dy = axis + (self.descent - self.ascent) / 2.;
        let mut out = Self {
            italic: self.italic,
            ..Self::empty()
        };
        out.place(self, 0., dy);
        out
    }

    fn fenced(self, left: char, right: char, style: Style) -> Self {
        let axis = style.axis();
        let height = 2. * (self.ascent - axis).max(self.descent + axis);
        // TeX's delimiter factor and shortfall allow a small optical inset.
        let target = (height * 0.901).max(height - 5.);
        let fence =
            |ch| Self::stretch(ch, style.em(), target, StretchAxis::Vertical).centered(axis);
        let mut out = Self::empty();
        if left != '.' {
            out.place(fence(left), 0., 0.);
        }
        let italic = self.italic;
        out.place(self, out.width, 0.);
        out.width += italic;
        if right != '.' {
            out.place(fence(right), out.width, 0.);
        }
        out
    }
}

impl Layout<'_> {
    fn layout(&mut self, expression: &Expression, style: Style) -> Graphic {
        match expression {
            Expression::Row(row) => self.row(row, style),
            Expression::Text(text) => self.text(text, style),
            Expression::Space(mu) => Graphic {
                width: style.em() * f64::from(*mu) / 18.,
                ..Graphic::empty()
            },
            Expression::Styled(variant, value) => self.layout(
                value,
                Style {
                    variant: *variant,
                    ..style
                },
            ),
            Expression::Fenced(left, value, right) => {
                self.layout(value, style).fenced(*left, *right, style)
            }
            Expression::Operator(op) if op.is_ascii() => self.text(
                op,
                Style {
                    variant: Variant::Roman,
                    ..style
                },
            ),
            Expression::Operator(op) => {
                let target = if style.display() {
                    style.metric(C::DisplayOperatorMinHeight)
                } else {
                    0.
                };
                Graphic::stretch(
                    op.chars().next().unwrap(),
                    style.em(),
                    target,
                    StretchAxis::Vertical,
                )
                .centered(style.axis())
            }
            Expression::Fraction(kind, top, bottom) => {
                let level = match kind {
                    FractionStyle::Auto => style.level,
                    FractionStyle::Display => Level::Display,
                    FractionStyle::Text => Level::Text,
                };
                self.fraction(top, bottom, Style { level, ..style })
            }
            Expression::Scripts { base, sub, sup } => {
                self.scripts(base, sub.as_deref(), sup.as_deref(), style)
            }
            Expression::Root(degree, value) => self.root(degree.as_deref(), value, style),
            Expression::Accent(accent, value) => self.accent(accent, value, style),
            Expression::Matrix { rows, fence } => self.matrix(rows, *fence, style),
        }
    }

    fn fraction(&mut self, top: &Expression, bottom: &Expression, style: Style) -> Graphic {
        let child = if style.display() {
            Style {
                level: Level::Text,
                ..style
            }
        } else {
            style.script()
        };
        let num = self.layout(top, child);
        let den = self.layout(bottom, child.cramped());
        let thickness = style.metric(C::FractionRuleThickness);
        let axis = style.axis();
        let (up, down, num_gap, den_gap) = if style.display() {
            (
                C::FractionNumeratorDisplayStyleShiftUp,
                C::FractionDenominatorDisplayStyleShiftDown,
                C::FractionNumDisplayStyleGapMin,
                C::FractionDenomDisplayStyleGapMin,
            )
        } else {
            (
                C::FractionNumeratorShiftUp,
                C::FractionDenominatorShiftDown,
                C::FractionNumeratorGapMin,
                C::FractionDenominatorGapMin,
            )
        };
        let y1 = style
            .metric(up)
            .max(axis + thickness / 2. + style.metric(num_gap) + num.descent);
        let y2 = style
            .metric(down)
            .max(den.ascent - axis + thickness / 2. + style.metric(den_gap));
        let w1 = num.width + num.italic;
        let w2 = den.width + den.italic;
        let width = w1.max(w2);
        let pad = style.em() * 0.1;
        let mut out = Graphic::empty();
        out.place(num, pad + (width - w1) / 2., y1);
        out.place(den, pad + (width - w2) / 2., -y2);
        out.rule(pad, axis - thickness / 2., width, thickness);
        out.width += pad;
        out
    }

    fn scripts(
        &mut self,
        base: &Expression,
        sub: Option<&Expression>,
        sup: Option<&Expression>,
        style: Style,
    ) -> Graphic {
        let limits = style.display() && base.takes_limits();
        let nucleus = self.layout(base, style);
        let sub = sub.map(|v| self.layout(v, style.script().cramped()));
        let sup = sup.map(|v| self.layout(v, style.script()));
        let mut out = Graphic::empty();
        let italic = nucleus.italic;
        if limits {
            let width = std::iter::once(&nucleus)
                .chain(&sub)
                .chain(&sup)
                .map(|g| g.width + g.italic)
                .fold(0., f64::max);
            let center = |g: &Graphic| (width - g.width - g.italic) / 2.;
            let x = center(&nucleus);
            let (ascent, descent) = (nucleus.ascent, nucleus.descent);
            out.place(nucleus, x, 0.);
            if let Some(s) = sup {
                let x = center(&s) + italic / 2.;
                let y = style
                    .metric(C::UpperLimitBaselineRiseMin)
                    .max(ascent + style.metric(C::UpperLimitGapMin) + s.descent);
                out.place(s, x, y);
            }
            if let Some(s) = sub {
                let x = center(&s) - italic / 2.;
                let y = style
                    .metric(C::LowerLimitBaselineDropMin)
                    .max(descent + style.metric(C::LowerLimitGapMin) + s.ascent);
                out.place(s, x, -y);
            }
            out.width = out.width.max(width);
            return out;
        }

        let mut up = style.metric(if style.cramped {
            C::SuperscriptShiftUpCramped
        } else {
            C::SuperscriptShiftUp
        });
        let mut down = style.metric(C::SubscriptShiftDown);
        if !matches!(nucleus.marks.as_slice(), [Mark::Glyph { .. }])
            || matches!(base, Expression::Operator(_))
        {
            up = up.max(nucleus.ascent - style.metric(C::SuperscriptBaselineDropMax));
            down = down.max(nucleus.descent + style.metric(C::SubscriptBaselineDropMin));
        }
        if let Some(s) = &sup {
            up = up.max(s.descent + style.metric(C::SuperscriptBottomMin));
        }
        if let Some(s) = &sub {
            down = down.max(s.ascent - style.metric(C::SubscriptTopMax));
        }
        if let (Some(top), Some(bottom)) = (&sup, &sub) {
            let missing =
                style.metric(C::SubSuperscriptGapMin) - (up + down - top.descent - bottom.ascent);
            if missing > 0. {
                let lift = (style.metric(C::SuperscriptBottomMaxWithSubscript) + top.descent - up)
                    .clamp(0., missing);
                up += lift;
                down += missing - lift;
            }
        }
        // The advance of a slanted integral already includes its top hook.
        // Tuck the lower limit back underneath it using the MATH correction.
        let x = if matches!(base, Expression::Operator("∫" | "∬" | "∭" | "∮")) {
            nucleus.width - italic
        } else {
            nucleus.width
        };
        out.place(nucleus, 0., 0.);
        if let Some(s) = sup {
            out.width = out.width.max(x + italic + s.width + s.italic);
            out.place(s, x + italic, up);
        }
        if let Some(s) = sub {
            out.width = out.width.max(x + s.width + s.italic);
            out.place(s, x, -down);
        }
        out.width += style.metric(C::SpaceAfterScript);
        out
    }

    fn root(&mut self, degree: Option<&Expression>, value: &Expression, style: Style) -> Graphic {
        let body = self.layout(value, style.cramped());
        let gap = style.metric(if style.display() {
            C::RadicalDisplayStyleVerticalGap
        } else {
            C::RadicalVerticalGap
        });
        let rule = style.metric(C::RadicalRuleThickness);
        let height = body.ascent + body.descent + gap + rule;
        let radical = Graphic::stretch('√', style.em(), height, StretchAxis::Vertical);
        let h = radical.ascent + radical.descent;
        let top = body.ascent + gap + rule + (h - height).max(0.) / 2.;
        let mut out = Graphic::empty();
        let mut x = 0.;
        if let Some(degree) = degree {
            let index = self.layout(
                degree,
                Style {
                    level: Level::ScriptScript,
                    ..style
                },
            );
            let start = style.metric(C::RadicalKernBeforeDegree);
            x = (start + index.width + style.metric(C::RadicalKernAfterDegree)).max(0.);
            let y = top - h + h * font::percent(C::RadicalDegreeBottomRaisePercent) + index.descent;
            out.place(index, start, y);
        }
        let y = top - radical.ascent;
        let edge = x + radical.width;
        // Overlap the end of the hook slightly to avoid raster seams.
        let join = x + radical.glyph_extent().1.min(radical.width) - rule / 2.;
        out.place(radical, x, y);
        out.rule(
            join,
            top - rule,
            edge - join + body.width + body.italic,
            rule,
        );
        out.place(body, edge, 0.);
        out.ascent += style.metric(C::RadicalExtraAscender);
        out
    }

    fn accent(&mut self, accent: &Accent, value: &Expression, style: Style) -> Graphic {
        let mut body = self.layout(value, style.cramped());
        let (left, right) = body.glyph_extent();
        let w = right - left;
        let center = body.attachment.unwrap_or((left + right) / 2.);
        let top = body.ascent;
        let mark = match accent {
            Accent::Bar => {
                body.rule(
                    left,
                    top + style.metric(C::OverbarVerticalGap),
                    w,
                    style.metric(C::OverbarRuleThickness),
                );
                body.ascent += style.metric(C::OverbarExtraAscender);
                return body;
            }
            Accent::Hat => '̂',
            Accent::Tilde => '̃',
            Accent::Dot => '̇',
            Accent::DoubleDot => '̈',
            Accent::Vector => '⃗',
        };
        let target = if matches!(accent, Accent::Hat | Accent::Tilde) {
            w
        } else {
            0.
        };
        let accent = Graphic::stretch(mark, style.em(), target, StretchAxis::Horizontal);
        let (l, r) = accent.glyph_extent();
        let x = center - accent.attachment.unwrap_or((l + r) / 2.);
        let y = (top.min(style.metric(C::AccentBaseHeight)) - style.metric(C::AccentBaseHeight))
            .max(top + accent.descent + style.em() * 0.065);
        body.place(accent, x, y);
        body
    }

    fn matrix(
        &mut self,
        rows: &[Vec<Expression>],
        fence: Option<(char, char)>,
        style: Style,
    ) -> Graphic {
        let cell_style = if style.display() {
            Style {
                level: Level::Text,
                ..style
            }
        } else {
            style
        };
        let em = cell_style.em();
        let mut widths = vec![0.0_f64; rows.iter().map(Vec::len).max().unwrap_or_default()];
        let mut height = 0.;
        let mut lines = Vec::new();
        for row in rows {
            let mut ascent = em * 0.78;
            let mut descent = em * 0.25;
            let mut cells = Vec::new();
            for (expr, width) in row.iter().zip(&mut widths) {
                let cell = self.layout(expr, cell_style);
                *width = width.max(cell.width + cell.italic);
                ascent = ascent.max(cell.ascent);
                descent = descent.max(cell.descent);
                cells.push(cell);
            }
            lines.push((height + ascent, cells));
            height += ascent + descent + em * 0.17;
        }
        let mut matrix = Graphic::empty();
        let top = (height - em * 0.17) / 2. + style.axis();
        for (baseline, cells) in lines {
            let pad = if fence.is_some() { em * 0.12 } else { 0. };
            let mut x = pad;
            for (cell, width) in cells.into_iter().zip(&widths) {
                let inset = (width - cell.width - cell.italic) / 2.;
                matrix.place(cell, x + inset, top - baseline);
                x += width + em * 0.85;
            }
            matrix.width = (x - em * 0.85 + pad).max(0.);
        }
        matrix.ascent = matrix.ascent.max(top);
        matrix.descent = matrix.descent.max(top - 2. * style.axis());
        if let Some((l, r)) = fence {
            matrix.fenced(l, r, style)
        } else {
            matrix
        }
    }
}

#[cfg(test)]
mod tests;
