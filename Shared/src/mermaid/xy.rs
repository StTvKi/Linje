//! The same checked XY data feeds Markdown rendering and Writer's visual editor.
//! Keep decimal literals intact until projecting a point onto the page.
use super::{Border, DiagramError, Kind, Label, LineStyle, Scene, Shape, SourceLine, tr};
use crate::locale::tr_format;
use std::fmt::Write;

mod table;
pub use table::{TableLink, cell};

pub const MAX_POINTS: usize = 64;
pub const MAX_SERIES: usize = 6;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub title: String,
    pub horizontal: bool,
    pub x_title: String,
    pub y_title: String,
    pub labels: Vec<String>,
    pub x_range: Option<[String; 2]>,
    pub y_range: Option<[String; 2]>,
    pub series: Vec<Series>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub bars: bool,
    pub name: String,
    pub values: Vec<String>,
}

fn label(text: &str) -> Option<String> {
    let text = text.trim();
    let text = if let Some(quoted) = text.strip_prefix('"') {
        quoted.strip_suffix('"')?
    } else {
        if text.contains(['[', ']', ',']) || text.contains(char::is_whitespace) {
            return None;
        }
        text
    };
    (!text.trim().is_empty() && !text.contains(['"', '\n', '\r'])).then(|| text.to_owned())
}

pub fn number(text: &str) -> Option<f64> {
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    (value.abs() <= 1e15
        && (value.abs() >= 1e-12 || (value == 0. && body.trim_matches(['0', '.']).is_empty())))
    .then_some(value)
}

// Split only outside quoted category names, e.g. ["Oslo, NO", "Bergen, NO"].
fn list(text: &str) -> Option<Vec<&str>> {
    let body = text.strip_prefix('[')?.strip_suffix(']')?;
    let mut quoted = false;
    let entries: Vec<_> = body
        .split(|c| {
            if c == '"' {
                quoted = !quoted;
            }
            c == ',' && !quoted
        })
        .map(str::trim)
        .collect();
    (!quoted && (1..=MAX_POINTS).contains(&entries.len())).then_some(entries)
}

fn named(input: &str) -> Option<(String, &str)> {
    if let Some(s) = input.strip_prefix('"') {
        let (title, rest) = s.split_once('"')?;
        if title.trim().is_empty() {
            return None;
        }
        return Some((title.to_owned(), rest.trim_start()));
    }
    if input.starts_with('[') || input.split_whitespace().next().and_then(number).is_some() {
        return Some((String::new(), input));
    }
    let (name, rest) = input.split_once(char::is_whitespace).unwrap_or((input, ""));
    Some((label(name)?, rest.trim_start()))
}

fn bounds(text: &str) -> Option<[String; 2]> {
    let (a, b) = text.split_once("-->")?;
    let (a, b) = (a.trim(), b.trim());
    (number(a)? < number(b)?).then(|| [a.to_owned(), b.to_owned()])
}

impl Chart {
    /// For direct visual editing only. Other headers and comments stay in Source.
    pub fn read(source: &str) -> Option<Self> {
        let mut lines = source
            .lines()
            .map(str::trim)
            .enumerate()
            .filter(|(_, s)| !s.is_empty());
        let (at, header) = lines.next()?;
        let (kind, tail) = header
            .split_once(char::is_whitespace)
            .unwrap_or((header, ""));
        if !matches!(kind, "xychart" | "xychart-beta") {
            return None;
        }
        Self::parse(at, tail.trim(), &lines.collect::<Vec<_>>()).ok()
    }

    pub(super) fn parse(
        at: usize,
        orientation: &str,
        lines: &[SourceLine<'_>],
    ) -> Result<Self, DiagramError> {
        let mut chart = Self::default();
        match orientation {
            "horizontal" => chart.horizontal = true,
            "" | "vertical" => (),
            _ => {
                return Err(DiagramError::new(
                    at,
                    tr(
                        "Choose horizontal or vertical.",
                        "Velg horizontal eller vertical.",
                    ),
                ));
            }
        }
        let mut x = false;
        let mut y = false;
        let mut expected = None;
        for &(line, text) in lines {
            let (key, args) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
            let args = args.trim();
            let invalid = || {
                DiagramError::new(
                    line,
                    tr(
                        "Check the XY chart statement. Quote labels with spaces and separate values with commas.",
                        "Kontroller XY-diagrammet. Bruk anførselstegn rundt tekst med mellomrom og komma mellom verdier.",
                    ),
                )
            };
            let mismatch = || {
                DiagramError::new(
                    line,
                    tr(
                        "Use the same number of categories and values in every series.",
                        "Bruk like mange kategorier og verdier i hver dataserie.",
                    ),
                )
            };
            let mut check_count = |count| {
                if *expected.get_or_insert(count) != count {
                    return Err(mismatch());
                }
                Ok(())
            };
            match key {
                "title" if chart.title.is_empty() => {
                    chart.title = label(args).ok_or_else(invalid)?
                }
                "x-axis" if !x => {
                    x = true;
                    let (name, data) = named(args).ok_or_else(invalid)?;
                    chart.x_title = name;
                    if data.starts_with('[') {
                        chart.labels = list(data)
                            .and_then(|items| items.into_iter().map(label).collect())
                            .ok_or_else(invalid)?;
                        check_count(chart.labels.len())?;
                    } else if !data.is_empty() {
                        chart.x_range = Some(bounds(data).ok_or_else(invalid)?);
                    }
                }
                "y-axis" if !y => {
                    y = true;
                    let (name, data) = named(args).ok_or_else(invalid)?;
                    chart.y_title = name;
                    if !data.is_empty() {
                        chart.y_range = Some(bounds(data).ok_or_else(|| {
                            DiagramError::new(
                                line,
                                tr(
                                    "Use a minimum below the maximum, e.g. -10 --> 50.",
                                    "Angi et minimum under maksimum, for eksempel -10 --> 50.",
                                ),
                            )
                        })?);
                    }
                }
                "line" | "bar" => {
                    if chart.series.len() >= MAX_SERIES {
                        return Err(DiagramError::new(
                            line,
                            tr("Use up to six series.", "Bruk høyst seks dataserier."),
                        ));
                    }
                    let (name, data) = named(args).ok_or_else(invalid)?;
                    let values = list(data).ok_or_else(|| {
                        DiagramError::new(
                            line,
                            tr(
                                "Enter 1–64 values in brackets.",
                                "Skriv 1–64 verdier i klammeparenteser.",
                            ),
                        )
                    })?;
                    check_count(values.len())?;
                    if values.iter().any(|s| number(s).is_none()) {
                        return Err(DiagramError::new(
                            line,
                            tr(
                                "Use decimal numbers with a point and no empty values.",
                                "Bruk desimaltall med punktum og ingen tomme verdier.",
                            ),
                        ));
                    }
                    chart.series.push(Series {
                        bars: key == "bar",
                        name,
                        values: values.into_iter().map(String::from).collect(),
                    });
                }
                _ => return Err(invalid()),
            }
        }
        let count = chart
            .series
            .first()
            .ok_or_else(|| {
                DiagramError::new(
                    at,
                    tr(
                        "Add a line or bar series.",
                        "Legg til en linje- eller stolpeserie.",
                    ),
                )
            })?
            .values
            .len();
        if let Some((_, _, message)) = chart.range_warning() {
            return Err(DiagramError::new(at, message));
        }
        if chart.labels.is_empty() && chart.x_range.is_none() {
            chart.labels = (1..=count).map(|i| i.to_string()).collect();
        }
        Ok(chart)
    }

    pub fn source(&self) -> String {
        let mut s = String::from("xychart");
        if self.horizontal {
            s.push_str(" horizontal");
        }
        if !self.title.is_empty() {
            write!(s, "\n    title \"{}\"", self.title).unwrap();
        }
        let name = |text: &str| {
            if text.is_empty() {
                String::new()
            } else {
                format!(" \"{text}\"")
            }
        };
        write!(s, "\n    x-axis{}", name(&self.x_title)).unwrap();
        if let Some([a, b]) = &self.x_range {
            write!(s, " {a} --> {b}").unwrap();
        } else {
            write!(s, " [\"{}\"]", self.labels.join("\", \"")).unwrap();
        }
        if !self.y_title.is_empty() || self.y_range.is_some() {
            write!(s, "\n    y-axis{}", name(&self.y_title)).unwrap();
            if let Some([a, b]) = &self.y_range {
                write!(s, " {a} --> {b}").unwrap();
            }
        }
        for series in &self.series {
            write!(
                s,
                "\n    {}{} [{}]",
                if series.bars { "bar" } else { "line" },
                name(&series.name),
                series.values.join(", ")
            )
            .unwrap();
        }
        s
    }
}

// Bound tick work by the number of ticks, never by the magnitude of an axis.
fn tick(v: f64, span: f64) -> String {
    if v.abs() < span * 1e-10 {
        return "0".into();
    }
    if v.abs() >= 1e7 || v.abs() < 0.0001 {
        // Preserve distinct labels on narrow manual ranges with a large offset.
        let precision = ((v.abs() / span).log10().ceil() + 2.).clamp(3., 15.) as usize;
        return format!("{v:.precision$e}");
    }
    let decimals = (2. - span.log10().floor()).clamp(0., 14.) as usize;
    let value = format!("{v:.decimals$}");
    if decimals == 0 {
        value
    } else {
        value.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

impl Chart {
    /// Return the zero-based point and series for a limiting value. Give
    /// the full correction even if several points fall outside the range.
    pub fn range_warning(&self) -> Option<(usize, usize, String)> {
        let [a, b] = self.y_range.as_ref()?;
        let (mut lo, mut hi) = (number(a)?, number(b)?);
        let (mut below, mut above) = (None, None);
        for (c, series) in self.series.iter().enumerate() {
            for (r, v) in series.values.iter().enumerate() {
                let n = number(v)?;
                if n < lo {
                    lo = n;
                    below = Some((r, c));
                }
                if n > hi {
                    hi = n;
                    above = Some((r, c));
                }
            }
        }
        let (r, c) = below.or(above)?;
        let message = if below.is_some() && above.is_some() {
            tr_format!(
                "Extend the Y-axis range to cover {lo} to {hi}.",
                "Utvid Y-aksen slik at den dekker {lo} til {hi}."
            )
        } else if below.is_some() {
            tr_format!(
                "Set the Y-axis minimum to {lo} or lower.",
                "Sett minimum på Y-aksen til {lo} eller lavere."
            )
        } else {
            tr_format!(
                "Set the Y-axis maximum to {hi} or higher.",
                "Sett maksimum på Y-aksen til {hi} eller høyere."
            )
        };
        Some((r, c, message))
    }

    fn value_axis(&self) -> (f64, f64, usize) {
        if let Some([a, b]) = &self.y_range {
            return (number(a).unwrap(), number(b).unwrap(), 4);
        }
        let mut low = 0f64;
        let mut high = 0f64;
        for v in self.series.iter().flat_map(|s| &s.values) {
            let value = number(v).unwrap();
            high = high.max(value);
            low = low.min(value);
        }
        if high == low {
            high = 1.;
        }
        let step = (high - low) / 5.;
        let scale = 10f64.powf(step.log10().floor());
        let step = [1., 2., 2.5, 5., 10.]
            .into_iter()
            .map(|d| d * scale)
            .find(|d| *d >= step)
            .unwrap_or(scale * 10.);
        low = (low / step).floor() * step;
        high = (high / step).ceil() * step;
        (low, high, ((high - low) / step).round() as usize)
    }

    /// Start the manual scale at the visible limits. Keep the source in
    /// decimal notation and inside the numeric limits accepted by the parser.
    pub fn axis_bounds(&self) -> [String; 2] {
        let (low, high, _) = self.value_axis();
        [low, high].map(|v| v.clamp(-1e15, 1e15).to_string())
    }

    pub(super) fn scene(&self) -> Scene {
        let n = self.series[0].values.len();
        let (low, high, ticks) = self.value_axis();
        let horizontal = self.horizontal;
        let (side, below) = if horizontal {
            (&self.x_title, &self.y_title)
        } else {
            (&self.y_title, &self.x_title)
        };
        let mut scene = Scene::new(Kind::XY, 440., 0.);
        let mut top = 12.;
        if !self.title.is_empty() {
            scene.placed_label((5., 15.), (430., 26.), &self.title, Label::Title);
            top += 29.;
        }
        let tick_labels: Vec<_> = (0..=ticks)
            .map(|i| {
                let value = low + (high - low) * i as f64 / ticks as f64;
                (value, tick(value, high - low))
            })
            .collect();
        // The axis title occupies its own strip outside the tick labels. Keep
        // the tick labels flush to the plot even for signed and decimal values.
        let side_space = if side.is_empty() { 2. } else { 23. };
        let label_space = if horizontal {
            82.
        } else {
            crate::paper::diagram_axis_widths(tick_labels.iter().map(|(_, s)| s.as_str()))
                .into_iter()
                .fold(18., f64::max)
                .min(96.)
        };
        let left = side_space + label_space + 8.;
        let right = if horizontal { 411. } else { 433. };
        let bottom = top
            + if horizontal {
                (n as f64 * 26.).clamp(145., 335.)
            } else {
                166.
            };
        if !side.is_empty() {
            scene.placed_label(
                (11., (top + bottom) / 2.),
                (bottom - top, 19.),
                side,
                Label::Vertical,
            );
        }
        let point = |category: f64, v: f64| {
            let fraction = (v - low) / (high - low);
            if horizontal {
                (
                    left + fraction * (right - left),
                    top + category * (bottom - top),
                )
            } else {
                (
                    left + category * (right - left),
                    bottom - fraction * (bottom - top),
                )
            }
        };
        let baseline = 0f64.clamp(low, high);
        for (v, text) in tick_labels {
            let (x, y) = point(0., v);
            scene.path(&[(x, y), point(1., v)], false, LineStyle::Grid);
            if horizontal {
                scene.label(x - 28., bottom + 13., 56., 19., &text);
            } else {
                scene.placed_label((side_space, y), (label_space, 19.), &text, Label::Right);
            }
        }
        scene.path(
            &[point(0., baseline), point(1., baseline)],
            false,
            LineStyle::Solid,
        );
        let space = if horizontal {
            bottom - top
        } else {
            right - left
        };
        let step = (space / n as f64).max(1.);
        let skip = ((if horizontal { 15. } else { 27. }) / step).ceil() as usize;
        for i in (0..n).step_by(skip) {
            let text = if let Some([a, b]) = &self.x_range {
                let (a, b) = (number(a).unwrap(), number(b).unwrap());
                tick(
                    a + (b - a) * i as f64 / n.saturating_sub(1).max(1) as f64,
                    b - a,
                )
            } else {
                self.labels[i].clone()
            };
            let (x, y) = point((i as f64 + 0.5) / n as f64, baseline);
            if horizontal {
                scene.placed_label(
                    (side_space, y),
                    (label_space, (step * skip as f64 - 1.).min(35.)),
                    &text,
                    Label::Right,
                );
            } else {
                let w = (step * skip as f64 - 2.).min(2. * (440. - x));
                scene.label(x - w / 2., bottom + 19., w, 32., &text);
            }
        }
        let bars = self.series.iter().filter(|s| s.bars).count();
        // Place all bars behind lines, preserving series order in the legend.
        for (b, (i, series)) in self
            .series
            .iter()
            .enumerate()
            .filter(|(_, s)| s.bars)
            .enumerate()
        {
            for (j, v) in series.values.iter().enumerate() {
                // Centre the whole group on the point. Cap wide bars for small samples.
                let slot = (0.76 / bars as f64).min(54. / step);
                let centre = j as f64 + 0.5 + (b as f64 - (bars - 1) as f64 / 2.) * slot;
                let half = if bars == 1 { slot / 2. } else { slot * 0.45 };
                let (start, end) = (centre - half, centre + half);
                let (x0, y0) = point(start / n as f64, baseline);
                let (x1, y1) = point(end / n as f64, number(v).unwrap());
                if x0 != x1 && y0 != y1 {
                    scene.box_at(
                        x0.min(x1),
                        y0.min(y1),
                        (x0 - x1).abs(),
                        (y0 - y1).abs(),
                        Border::Square,
                        i + 1,
                    );
                }
            }
        }
        let radius = (step * 0.36).min(3.9);
        let mut markers = Vec::new();
        for (i, series) in self.series.iter().enumerate().filter(|(_, s)| !s.bars) {
            let points: Vec<_> = series
                .values
                .iter()
                .enumerate()
                .map(|(j, v)| point((j as f64 + 0.5) / n as f64, number(v).unwrap()))
                .collect();
            if n > 1 {
                scene.path(&points, false, LineStyle::Series(i));
            }
            for (x, y) in points {
                markers.push(Shape::Marker {
                    x,
                    y,
                    radius,
                    series: i,
                });
            }
        }
        scene.shapes.extend(markers);
        let mut foot = bottom + if horizontal { 28. } else { 39. };
        if !below.is_empty() {
            scene.label(left, foot + 8., right - left, 18., below);
            foot += 23.;
        }
        let names: Vec<_> = self
            .series
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.name.is_empty())
            .collect();
        let cols = names.len().clamp(1, 3);
        let widths = crate::paper::diagram_axis_widths(names.iter().map(|(_, s)| s.name.as_str()));
        for (row, entries) in names.chunks(cols).enumerate() {
            let widths: Vec<_> = widths[row * cols..row * cols + entries.len()]
                .iter()
                .map(|w| (w + 24.).min(450. / entries.len() as f64 - 20.))
                .collect();
            let mut x =
                (scene.width - widths.iter().sum::<f64>() - 20. * (entries.len() - 1) as f64) / 2.;
            let y = foot + 12. + row as f64 * 26.;
            for (&(i, s), width) in entries.iter().zip(widths) {
                if s.bars {
                    scene.box_at(x + 2., y - 4., 14., 8., Border::Square, i + 1);
                } else {
                    scene.path(&[(x, y), (x + 18., y)], false, LineStyle::Series(i));
                    scene.shapes.push(Shape::Marker {
                        x: x + 9.,
                        y,
                        radius: 3.9,
                        series: i,
                    });
                }
                scene.placed_label((x + 23., y), (width - 23., 24.), &s.name, Label::Left);
                x += width + 20.;
            }
        }
        scene.height = foot + names.len().div_ceil(cols) as f64 * 26. + 4.;
        scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid::{Shape, cached};

    #[test]
    fn categories_numbers_and_named_series_round_trip() {
        let input = "xychart-beta horizontal\r\ntitle \"Mål i år\"\r\nx-axis \"Sted\" [\"Øya, NO\",Bergen,Tromsø]\r\ny-axis \"%\" -25 --> 50\r\nline \"Mål\" [.5, 3.0, +10]\r\nbar \"Verdi\" [-12, 0, 15.2]";
        let chart = Chart::read(input).unwrap();
        assert_eq!(Chart::read(&chart.source()), Some(chart));
        for source in [
            input,
            "xychart\nbar [0]",
            "xychart\nline [0,0]",
            "xychart\nx-axis 0 --> 2\nline [-2,-1,0]",
            "xychart\nbar [1,2]\nbar [3,5]",
            "xychart\nline [0.000000000001]",
        ] {
            let scene = cached(source).unwrap();
            assert!(scene.kind == Kind::XY);
            for shape in &scene.shapes {
                match shape {
                    Shape::Path { points, .. } => {
                        assert!(points.iter().all(|(x, y)| x.is_finite() && y.is_finite()))
                    }
                    Shape::Box { w, h, .. } => assert!(*w > 0. && *h > 0.),
                    _ => (),
                }
            }
        }
    }
    #[test]
    fn range_feedback_covers_every_plotted_series() {
        let mut chart =
            Chart::read("xychart\nbar [42, 56, 48, 61]\nline [45, 50, -3, 60]").unwrap();
        chart.y_range = Some(["-4".into(), "5".into()]);
        let (r, c, message) = chart.range_warning().unwrap();
        assert_eq!((r, c), (3, 0));
        assert!(message.contains("61"), "{message}");
        chart.y_range = Some(["0".into(), "5".into()]);
        let (_, _, message) = chart.range_warning().unwrap();
        assert!(
            message.contains("-3") && message.contains("61"),
            "{message}"
        );
        chart.y_range = Some(["0".into(), "61".into()]);
        let (r, c, message) = chart.range_warning().unwrap();
        assert_eq!((r, c), (2, 1));
        assert!(message.contains("-3"), "{message}");
    }

    #[test]
    fn grouped_bars_straddle_zero_and_lines_follow_category_centres() {
        let plot = cached("xychart\nbar [5,-5]\nbar [2,-2]\nline [4,-4]").unwrap();
        let rectangles: Vec<_> = plot
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Box { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
                _ => None,
            })
            .collect();
        let [a, b, c, d] = rectangles.as_slice() else {
            panic!()
        };
        assert!(a.0 + a.2 < c.0 && c.0 + c.2 < b.0 && b.0 + b.2 < d.0);
        assert!((a.1 + a.3 - b.1).abs() < 1e-8);
        assert!((c.1 + c.3 - d.1).abs() < 1e-8);
        assert!(plot.shapes.iter().any(
            |s| matches!(s, Shape::Path { style: LineStyle::Series(2), points, .. }
            if points.len()==2 && points[0].1 < b.1 && points[1].1 > b.1
            && (a.0..c.0+c.2).contains(&points[0].0) && (b.0..d.0+d.2).contains(&points[1].0))
        ));
        assert_ne!(tick(100_000_000., 4.), tick(100_000_001., 4.));
    }

    #[test]
    fn axis_titles_follow_their_scales_and_bars_align_with_line_markers() {
        for (direction, side, below) in [("", "Count", "Month"), (" horizontal", "Month", "Count")]
        {
            let source = format!(
                "xychart{direction}\ntitle Visits\nx-axis Month [Jan, Feb]\ny-axis Count 0 --> 10\nline A [5,10]\nbar B [8,4]"
            );
            let scene = cached(&source).unwrap();
            let label = |name: &str| {
                scene
                    .shapes
                    .iter()
                    .find_map(|s| match s {
                        Shape::Text {
                            x,
                            y,
                            width,
                            height,
                            label,
                            layout,
                            ..
                        } if label == name => Some((*x, *y, *width, *height, *layout)),
                        _ => None,
                    })
                    .unwrap()
            };
            let (x, y, length, thickness, layout) = label(side);
            let (tx, ty, _, _, _) = label("Jan");
            let (_, by, _, _, _) = label(below);
            assert_eq!(layout, Label::Vertical);
            assert!(tx > x + thickness / 2. && ty < by);
            assert!(y - length / 2. > label("Visits").1 && y + length / 2. < by);
            let bars: Vec<_> = scene
                .shapes
                .iter()
                .filter_map(|s| match s {
                    Shape::Box { x, y, w, h, .. } => Some((x + w / 2., y + h / 2.)),
                    _ => None,
                })
                .collect();
            let points: Vec<_> = scene
                .shapes
                .iter()
                .filter_map(|s| match s {
                    Shape::Marker { x, y, .. } => Some((*x, *y)),
                    _ => None,
                })
                .collect();
            // Two data points and the legend sample.
            assert_eq!(points.len(), 3);
            assert_eq!(bars.len(), 3);
            for i in 0..2 {
                let delta = if direction.is_empty() {
                    points[i].0 - bars[i].0
                } else {
                    points[i].1 - bars[i].1
                };
                assert!(delta.abs() < 1e-8);
            }
        }
    }

    #[test]
    fn reject_inconsistent_or_unsafe_charts_with_locations() {
        for line in [
            "bar [1]",
            "bar [1,]",
            "bar [NaN, 3]",
            "bar [1e99,0]",
            "bar [inf,0]",
            "line [1 2,3]",
            "bar [1,2,3]",
            "x-axis [a,b]",
            "y-axis 9 --> 9",
            "bar [1,2] anything",
        ] {
            let result = cached(&format!("xychart\n%% caption\nx-axis [a,b]\n{line}"));
            assert_eq!(result.err().unwrap().line, 3, "{line}");
        }
        assert!(cached("xychart\nbar [3,5]\ny-axis 0 --> 4").is_err());
        assert!(
            cached("xychart\nbar [0]\nline [0]\nline [0]\nline [0]\nline [0]\nline [0]\nline [0]")
                .is_err()
        );
    }
}
