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
use super::{CTLineDraw, CTLineGetImageBounds, Face, Line, Native, Typesetter};
#[cfg(windows)]
use super::{Canvas, Face, Line, Typesetter};
use crate::math::{Accent, Expression};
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
    pub(super) actual_text: String,
}

enum Mark {
    Text { x: f64, y: f64, line: Line },
    Rule { x: f64, y: f64, w: f64, h: f64 },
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
        canvas.save();
        canvas.translate(x + self.x, baseline);
        canvas.scale(self.scale, self.scale);
        for mark in &self.graphic.marks {
            match mark {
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
            actual_text: String::new(),
            marks: vec![Mark::Text {
                x: 0.0,
                y: 0.0,
                line,
            }],
        }
    }

    fn place(&mut self, child: Self, x: f64, y: f64) {
        self.width = self.width.max(x + child.width);
        self.ascent = self.ascent.max(y + child.ascent);
        self.descent = self.descent.max(child.descent - y);
        self.marks
            .extend(child.marks.into_iter().map(|mark| match mark {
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

    fn ink_bounds(&self) -> (f64, f64, f64, f64) {
        if let [Mark::Text { x, y, line }] = self.marks.as_slice() {
            #[cfg(target_os = "macos")]
            {
                let bounds = unsafe { CTLineGetImageBounds(line.native.0, std::ptr::null()) };
                if bounds.size.width > 0.0 && bounds.size.height > 0.0 {
                    return (
                        x + bounds.origin.x,
                        bounds.size.width,
                        y + bounds.origin.y + bounds.size.height,
                        y + bounds.origin.y,
                    );
                }
            }
            #[cfg(windows)]
            {
                let (left, right, top, bottom) = line.ink_bounds();
                return (x + left, right - left, y + top, y + bottom);
            }
        }
        (0.0, self.width, self.ascent, -self.descent)
    }

    pub(super) fn compose(
        expression: &Expression,
        face: Face,
        size: f64,
        typesetter: &mut Typesetter,
    ) -> Self {
        Self::layout(expression, face, size, typesetter, false)
    }

    pub(super) fn prepare(
        expression: &Expression,
        face: Face,
        size: f64,
        typesetter: &mut Typesetter,
        display: bool,
    ) -> Self {
        let mut graphic = Self::layout(expression, face, size, typesetter, display);
        graphic.actual_text = expression.linear_text();
        graphic
    }

    pub(super) fn layout(
        expression: &Expression,
        face: Face,
        size: f64,
        typesetter: &mut Typesetter,
        display: bool,
    ) -> Self {
        let size = size.max(3.0);
        let mut output = Self::empty();
        match expression {
            Expression::Text(text) => return Self::text(text, size, face, typesetter),
            Expression::Operator(operator) => {
                let glyph = Self::text(operator, size * 1.25, face, typesetter);
                let width = glyph.width + size * 0.12;
                let axis = size * 0.24;
                let (_, _, top, bottom) = glyph.ink_bounds();
                let shift = axis - (top + bottom) / 2.0;
                output.place(glyph, size * 0.06, shift);
                output.width = width;
            }
            Expression::Row(row) => {
                if let [child] = row.as_slice() {
                    return Self::layout(child, face, size, typesetter, display);
                }
                let mut text = String::new();
                for (index, child) in row.iter().enumerate() {
                    if let Expression::Text(atom) = child {
                        let relation = matches!(
                            atom.as_str(),
                            "=" | "≠" | "<" | ">" | "≤" | "≥" | "≈" | "→" | "↔"
                        );
                        let binary = matches!(atom.as_str(), "+" | "−" | "×" | "÷" | "·" | "±")
                            && index > 0
                            && !matches!(row.get(index - 1), Some(Expression::Text(previous))
                                if matches!(previous.trim(), "" | "(" | "[" | "=" | "+" | "−" | "×" | "÷"));
                        let spacing = if relation { "\u{205f}" } else { "\u{2009}" };
                        if (relation || binary) && index > 0 && !text.ends_with(char::is_whitespace)
                        {
                            text.push_str(spacing);
                        }
                        text.push_str(atom);
                        if (relation || binary)
                            && index + 1 < row.len()
                            && !matches!(row.get(index + 1), Some(Expression::Text(next)) if next.starts_with(char::is_whitespace))
                        {
                            text.push_str(spacing);
                        }
                    } else {
                        if !text.is_empty() {
                            output.place(
                                Self::text(&text, size, face, typesetter),
                                output.width,
                                0.0,
                            );
                            text.clear();
                        }
                        output.place(
                            Self::layout(child, face, size, typesetter, display),
                            output.width,
                            0.0,
                        );
                    }
                }
                if !text.is_empty() {
                    output.place(Self::text(&text, size, face, typesetter), output.width, 0.0);
                }
            }
            Expression::Fraction(numerator, denominator) => {
                let top = Self::compose(numerator, face, size * 0.78, typesetter);
                let bottom = Self::compose(denominator, face, size * 0.78, typesetter);
                let width = top.width.max(bottom.width) + size * 0.27;
                let rule = size * 0.20;
                let top_at = rule + size * 0.12 + top.descent;
                let bottom_at = rule - size * 0.12 - bottom.ascent;
                let top_x = (width - top.width) / 2.0;
                let bottom_x = (width - bottom.width) / 2.0;
                output.place(top, top_x, top_at);
                output.place(bottom, bottom_x, bottom_at);
                output.marks.push(Mark::Rule {
                    x: 0.0,
                    y: rule,
                    w: width,
                    h: (size * 0.045).max(0.4),
                });
                output.width = width;
            }
            Expression::Root(degree, value) => {
                let body = Self::compose(value, face, size, typesetter);
                let (_, _, top, bottom) = body.ink_bounds();
                let thickness = (size * 0.045).max(0.4);
                let rule_y = top.max(size * 0.65) + size * 0.12;
                let roof = rule_y + thickness;

                // Fit the visible radical around the radicand. Font ascent and
                // advance include very different amounts of space around √.
                let sample = Self::text("√", size, face, typesetter);
                let (_, _, high, low) = sample.ink_bounds();
                let height = roof - bottom.min(-size * 0.08);
                let root_size = size * height / (high - low).max(size * 0.5);
                let mut radical = Self::text("√", root_size, face, typesetter);
                let (left, width, high, low) = radical.ink_bounds();
                let radical_y = roof - high;
                radical.ascent = high;
                radical.descent = -low;

                let mut offset = 0.0;
                if let Some(degree) = degree {
                    let index = Self::compose(degree, face, size * 0.55, typesetter);
                    let (x, w, _, bottom) = index.ink_bounds();
                    // Tuck the degree above the hook, even for a wide index.
                    let shift = left + width * 0.45 - (x + w);
                    offset = (-shift).max(0.0);
                    output.place(index, shift.max(0.0), roof - (high - low) * 0.32 - bottom);
                }
                let tip = offset + left + width;
                // Overlap the tip so rasterisation cannot open a seam.
                let start = tip - thickness * 1.25;
                let end = tip + body.width + size * 0.08;
                output.place(radical, offset, radical_y);
                output.place(body, tip, 0.0);
                output.marks.push(Mark::Rule {
                    x: start,
                    y: rule_y,
                    w: end - start,
                    h: thickness,
                });
                output.width = output.width.max(end);
            }
            Expression::Accent(accent, value) => {
                let mut body = Self::compose(value, face, size, typesetter);
                let (left, width, top, _) = body.ink_bounds();
                let y = top + size * 0.09;
                if matches!(accent, Accent::Bar) {
                    let h = (size * 0.045).max(0.4);
                    body.marks.push(Mark::Rule {
                        x: left,
                        y,
                        w: width,
                        h,
                    });
                    body.ascent = body.ascent.max(y + h);
                } else {
                    let glyph = match accent {
                        Accent::Hat => "ˆ",
                        Accent::Tilde => "˜",
                        Accent::Dot => "˙",
                        Accent::DoubleDot => "¨",
                        Accent::Vector => "→",
                        Accent::Bar => unreachable!(),
                    };
                    let mark = Self::text(glyph, size * 0.82, face, typesetter);
                    let (mark_left, mark_width, _, mark_bottom) = mark.ink_bounds();
                    let x = left + (width - mark_width) / 2.0 - mark_left;
                    let advance = body.width;
                    body.place(mark, x, y - mark_bottom);
                    body.width = advance;
                }
                return body;
            }
            Expression::Scripts { base, sub, sup } => {
                let limits = display && matches!(base.as_ref(), Expression::Operator("∑" | "∏"));
                let base = Self::compose(base, face, size, typesetter);
                let sup = sup
                    .as_ref()
                    .map(|sup| Self::compose(sup, face, size * 0.64, typesetter));
                let sub = sub
                    .as_ref()
                    .map(|sub| Self::compose(sub, face, size * 0.64, typesetter));
                if limits {
                    let width = base
                        .width
                        .max(sup.as_ref().map_or(0.0, |g| g.width))
                        .max(sub.as_ref().map_or(0.0, |g| g.width));
                    let (_, _, top, bottom) = base.ink_bounds();
                    let top = top + size * 0.08;
                    let bottom = bottom - size * 0.08;
                    let center = |graphic: &Self| (width - graphic.width) / 2.0;
                    let x = center(&base);
                    output.place(base, x, 0.0);
                    if let Some(sup) = sup {
                        let x = center(&sup);
                        let y = top + sup.descent;
                        output.place(sup, x, y);
                    }
                    if let Some(sub) = sub {
                        let x = center(&sub);
                        let y = bottom - sub.ascent;
                        output.place(sub, x, y);
                    }
                    return output;
                }
                let start = base.width + size * 0.06;
                let sup_y = base.ascent * 0.67;
                let sub_y = -base.descent - size * 0.13;
                output.place(base, 0.0, 0.0);
                if let Some(sup) = sup {
                    output.place(sup, start, sup_y);
                }
                if let Some(sub) = sub {
                    output.place(sub, start, sub_y);
                }
            }
            Expression::Matrix { rows, fence } => {
                let rows: Vec<Vec<_>> = rows
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|expr| Self::compose(expr, face, size * 0.88, typesetter))
                            .collect()
                    })
                    .collect();
                let mut widths = vec![0.0_f64; rows.iter().map(Vec::len).max().unwrap_or_default()];
                let metrics: Vec<_> = rows
                    .iter()
                    .map(|row| {
                        let (mut ascent, mut descent) = (size * 0.63, size * 0.14);
                        for (width, cell) in widths.iter_mut().zip(row) {
                            *width = width.max(cell.width);
                            ascent = ascent.max(cell.ascent);
                            descent = descent.max(cell.descent);
                        }
                        (ascent, descent)
                    })
                    .collect();
                let spacing = size * 0.42;
                let height: f64 = metrics.iter().map(|(a, d)| a + d + spacing / 2.0).sum();
                let mut y = height / 2.0 + size * 0.21;
                let left =
                    fence.map(|(left, _)| Self::text(&left.to_string(), height, face, typesetter));
                let first_x = left.as_ref().map_or(0.0, |left| left.width);
                if let Some(left) = left {
                    let baseline = (left.descent - left.ascent) / 2.0 + size * 0.21;
                    output.place(left, 0.0, baseline);
                }
                for (row, (ascent, descent)) in rows.into_iter().zip(metrics) {
                    y -= ascent;
                    let mut x = first_x;
                    for (cell, width) in row.into_iter().zip(&widths) {
                        let pad = (width - cell.width) / 2.0;
                        output.place(cell, x + pad, y);
                        x += width + spacing;
                    }
                    y -= descent + spacing / 2.0;
                }
                if let Some((_, right)) = fence {
                    let right = Self::text(&right.to_string(), height, face, typesetter);
                    let baseline = (right.descent - right.ascent) / 2.0 + size * 0.21;
                    let matrix_width = widths.iter().sum::<f64>()
                        + spacing * widths.len().saturating_sub(1) as f64;
                    output.place(right, first_x + matrix_width + size * 0.12, baseline);
                }
            }
        }
        output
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
