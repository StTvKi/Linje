//! A named Style owns the original paths. Instances share them, even across pages.
use super::{Color, Rect, color};
use std::sync::Arc;
#[derive(Clone, Copy, Debug)]
pub enum Segment {
    Move(f64, f64),
    Line(f64, f64),
    Curve([f64; 6]),
    Close,
}
use Segment::*;
type Figure = (Color, Vec<Segment>);
#[derive(Clone, Debug)]
pub struct Artwork {
    pub paths: Arc<[Figure]>,
    pub repeat: [usize; 2],
    pub gradient: Option<[Color; 2]>,
}
impl Default for Artwork {
    fn default() -> Self {
        Self {
            paths: Arc::default(),
            repeat: [1, 1],
            gradient: None,
        }
    }
}
impl Artwork {
    pub fn active(&self) -> bool {
        !self.paths.is_empty() || self.gradient.is_some()
    }
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let v = value.to_ascii_lowercase();
        match key {
            "gradient" => {
                let words: Vec<_> = v.split_whitespace().collect();
                let [a, b] = words.as_slice() else {
                    return Err(ark_desktop::locale::pick(
                        "Use two colors, e.g. navy teal.",
                        "Bruk to farger, for eksempel navy teal.",
                    )
                    .into());
                };
                self.gradient = Some([color(a)?, color(b)?]);
            }
            "repeat" => {
                let Some((cols, rows)) = v.split_once(',') else {
                    return Err(ark_desktop::locale::pick(
                        "Use columns, rows.",
                        "Bruk spalter, rader.",
                    )
                    .into());
                };
                let count = |s: &str| {
                    s.trim()
                        .parse::<usize>()
                        .ok()
                        .filter(|v| (1..=32).contains(v))
                        .ok_or(ark_desktop::locale::pick(
                            "Use 1 to 32 copies in each direction.",
                            "Bruk 1 til 32 kopier i hver retning.",
                        ))
                };
                self.repeat = [count(cols)?, count(rows)?];
            }
            _ => {
                let mut shapes = vec![];
                let mut budget = 4096usize;
                for shape in v.split(';') {
                    let mut words = shape.split_whitespace();
                    let fill = color(words.next().ok_or(ark_desktop::locale::pick(
                        "Start each path with a color.",
                        "Start hver bane med en farge.",
                    ))?)?;
                    let mut path = vec![];
                    let mut open = false;
                    while let Some(cmd) = words.next() {
                        budget = budget.checked_sub(1).ok_or(ark_desktop::locale::pick(
                            "Use at most 4096 commands per group.",
                            "Bruk høyst 4096 kommandoer per gruppe.",
                        ))?;
                        let mut n = || {
                            words
                                .next()
                                .and_then(|s| s.parse::<f64>().ok())
                                .filter(|x| (0.0..=100.).contains(x))
                                .ok_or(ark_desktop::locale::pick(
                                    "Use path coordinates from 0 to 100.",
                                    "Bruk koordinater fra 0 til 100 for banen.",
                                ))
                        };
                        path.push(match cmd {
                            "m" if !open => {
                                open = true;
                                Move(n()?, n()?)
                            }
                            "l" if open => Line(n()?, n()?),
                            "c" if open => Curve([n()?, n()?, n()?, n()?, n()?, n()?]),
                            "z" if open && !matches!(path.last(), Some(Move(..))) => {
                                open = false;
                                Close
                            }
                            _ => {
                                return Err(ark_desktop::locale::pick(
                                    "Use M to start, L or C to draw and Z to close.",
                                    "Bruk M for å starte, L eller C for å tegne og Z for å lukke.",
                                )
                                .into());
                            }
                        });
                    }
                    if open || path.is_empty() {
                        return Err(ark_desktop::locale::pick(
                            "Complete the path and close with Z.",
                            "Fullfør banen og lukk med Z.",
                        )
                        .into());
                    }
                    shapes.push((fill, path));
                }
                self.paths = shapes.into();
            }
        }
        if self.paths.iter().map(|(_, p)| p.len()).sum::<usize>() * self.repeat[0] * self.repeat[1]
            > 32768
        {
            return Err(ark_desktop::locale::pick(
                "Use fewer copies or simplify this path.",
                "Bruk færre kopier eller forenkle banen.",
            )
            .into());
        }
        Ok(())
    }
    pub fn draw(&self, r: Rect, mut paint: impl FnMut(Color, &[Segment])) {
        if self.paths.is_empty() {
            return;
        }
        let [nx, ny] = self.repeat;
        let mut out = vec![];
        for row in 0..ny {
            for col in 0..nx {
                let x = |v: f64| r.x + r.w * (col as f64 + v / 100.) / nx as f64;
                let y = |v: f64| r.y + r.h * (row as f64 + v / 100.) / ny as f64;
                for (color, segments) in self.paths.iter() {
                    out.clear();
                    out.extend(segments.iter().map(|seg| match *seg {
                        Move(a, b) => Move(x(a), y(b)),
                        Line(a, b) => Line(x(a), y(b)),
                        Curve([a, b, c, d, e, f]) => Curve([x(a), y(b), x(c), y(d), x(e), y(f)]),
                        Close => Close,
                    }));
                    paint(*color, &out)
                }
            }
        }
    }
}
#[test]
fn scaled_instances_and_invalid_paths() {
    let mut a = Artwork::default();
    for bad in [
        "navy M NaN 0 Z",
        "gold M 0 0 L 100 0",
        "blue M 1 2 C 1 2 Z",
        "teal Z",
    ] {
        assert!(a.set("path", bad).is_err())
    }
    a.set(
        "path",
        "navy M 0 0 L 90 0 L 0 90 Z; teal M 0 10 C 20 30 50 70 80 80 Z",
    )
    .unwrap();
    a.set("repeat", "2, 1").unwrap();
    let mut xs = vec![];
    a.draw(
        Rect {
            x: 2.,
            y: 1.,
            w: 20.,
            h: 5.,
        },
        |_, p| {
            if let Move(x, _) = p[0] {
                xs.push(x)
            }
        },
    );
    assert_eq!(xs, [2., 2., 12., 12.]);
}
