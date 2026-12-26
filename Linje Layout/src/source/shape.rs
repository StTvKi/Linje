//! Layout uses top-left page coordinates. Keep the outer flow cell fixed and
//! measure content in local rectangles before rotating it for display.
use super::{Frame, Insets, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shape {
    #[default]
    Rectangle,
    Circle,
    Ellipse,
    Triangle,
    Diamond,
    Arrow,
    Star,
}

pub const SHAPES: &[(&str, Shape)] = &[
    ("rectangle", Shape::Rectangle),
    ("circle", Shape::Circle),
    ("ellipse", Shape::Ellipse),
    ("triangle", Shape::Triangle),
    ("diamond", Shape::Diamond),
    ("arrow", Shape::Arrow),
    ("star", Shape::Star),
];

pub(super) fn degrees(value: &str) -> Result<f64, String> {
    value
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v % 360.)
        .ok_or_else(|| {
            ark_desktop::locale::pick(
                "Use a rotation in degrees, such as 90 or -12.5.",
                "Angi rotasjon i grader, for eksempel 90 eller -12.5.",
            )
            .into()
        })
}

fn projection(angle: f64) -> (f64, f64) {
    match angle.abs() {
        0. | 180. => return (1., 0.),
        90. | 270. => return (0., 1.),
        _ => {}
    }
    let (s, c) = angle.to_radians().sin_cos();
    (c.abs(), s.abs())
}

impl Shape {
    pub(super) fn parse(value: &str) -> Result<Self, String> {
        SHAPES
            .iter()
            .find(|(name, _)| *name == value)
            .map(|(_, shape)| *shape)
            .ok_or_else(|| {
                ark_desktop::locale::pick("Choose rectangle, circle, ellipse, triangle, diamond, arrow or star for shape.", "Velg rectangle, circle, ellipse, triangle, diamond, arrow eller star for shape.")
                    .into()
            })
    }

    fn ratio(self) -> f64 {
        match self {
            Self::Triangle => 3_f64.sqrt() / 2.,
            Self::Ellipse => 0.6,
            Self::Arrow => 0.55,
            _ => 1.,
        }
    }

    pub(super) fn height(self, width: f64, rotation: f64) -> f64 {
        let (c, s) = projection(rotation);
        let ratio = self.ratio();
        width * (s + ratio * c) / (c + ratio * s)
    }

    // Fractions of the outer bounds, measured from the top left.
    pub fn vertices(self) -> &'static [(f64, f64)] {
        match self {
            Self::Triangle => &[(0.5, 0.), (1., 1.), (0., 1.)],
            Self::Diamond => &[(0.5, 0.), (1., 0.5), (0.5, 1.), (0., 0.5)],
            Self::Arrow => &[
                (0., 0.24),
                (0.64, 0.24),
                (0.64, 0.),
                (1., 0.5),
                (0.64, 1.),
                (0.64, 0.76),
                (0., 0.76),
            ],
            // Alternating radii of 0.5 and 0.25 about the cell center.
            Self::Star => &[
                (0.5, 0.),
                (0.647, 0.298),
                (0.976, 0.345),
                (0.738, 0.577),
                (0.794, 0.905),
                (0.5, 0.75),
                (0.206, 0.905),
                (0.262, 0.577),
                (0.024, 0.345),
                (0.353, 0.298),
            ],
            _ => &[],
        }
    }
}

impl Rect {
    pub fn inset(self, i: &Insets) -> Self {
        Self {
            x: self.x + i.left,
            y: self.y + i.top,
            w: self.w - i.left - i.right,
            h: self.h - i.top - i.bottom,
        }
    }

    fn centered(self, w: f64, h: f64) -> Self {
        Self {
            x: self.x + (self.w - w) / 2.,
            y: self.y + (self.h - h) / 2.,
            w,
            h,
        }
    }

    // Fit the projected corners before measuring any text. At a quarter
    // turn the local width and height simply exchange places.
    pub(super) fn fit_rotation(self, angle: f64) -> Self {
        if self.w <= 0. || self.h <= 0. || angle == 0. {
            return self;
        }
        let (c, s) = projection(angle);
        self.fit_aspect(c * self.w + s * self.h, s * self.w + c * self.h, c, s)
    }

    fn fit_aspect(self, w: f64, h: f64, c: f64, s: f64) -> Self {
        let scale = (self.w / (c * w + s * h)).min(self.h / (s * w + c * h));
        self.centered(w * scale, h * scale)
    }
}

impl Frame {
    pub fn flexible_story(&self) -> bool {
        !self.art.active()
            && self.shape == Shape::Rectangle
            && self.rotation == 0.
            && self.text_rotation == 0.
    }

    pub fn shape_rect(&self) -> Rect {
        let r = self.rect;
        if self.shape == Shape::Circle {
            let d = r.w.min(r.h);
            return r.centered(d, d);
        }
        if self.rotation != 0. && self.auto_height {
            let (c, s) = projection(self.rotation);
            return r.fit_aspect(1., self.shape.ratio(), c, s);
        }
        r.fit_rotation(self.rotation)
    }

    pub fn safe_insets(&self) -> Insets {
        use Shape::*;
        let mut pad = self.decoration.insets(self.pad);
        let r = self.shape_rect();
        // The arrow label sits in its shaft, the star label inside its core.
        let (left, right, top, bottom) = match self.shape {
            Rectangle => (0., 0., 0., 0.),
            Circle | Ellipse => (0.15, 0.15, 0.15, 0.15),
            Triangle => (0.25, 0.25, 0.5, 0.),
            Diamond => (0.25, 0.25, 0.25, 0.25),
            Arrow => (0., 0.36, 0.24, 0.24),
            Star => (0.33, 0.33, 0.33, 0.33),
        };
        let dx = (self.rect.w - r.w) * 0.5;
        let dy = (self.rect.h - r.h) * 0.5;
        pad.left += dx + left * r.w;
        pad.right += dx + right * r.w;
        pad.top += dy + top * r.h;
        pad.bottom += dy + bottom * r.h;
        pad
    }
}
