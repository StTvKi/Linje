use crate::locale::{Language, pick as tr, tr_format};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};

pub mod xy;

#[derive(Clone, Copy)]
pub enum Border {
    Rounded,
    Square,
    Diamond,
    Terminal,
    Circle,
}

// Match longer openers before the single parenthesis for rounded boxes.
// Writer uses the same delimiters to edit and serialize its visual fields.
pub const FLOW_SHAPES: [(&str, &str, Border); 5] = [
    ("([", "])", Border::Terminal),
    ("((", "))", Border::Circle),
    ("[", "]", Border::Square),
    ("(", ")", Border::Rounded),
    ("{", "}", Border::Diamond),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStyle {
    Solid,
    Dashed,
    Thick,
    Grid,
    Series(usize),
}

/// Flowcharts without a Linje comment retain the original layout.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Routing {
    #[default]
    Orthogonal,
    Rounded,
    Curved,
}

impl Routing {
    pub fn comment(self) -> Option<&'static str> {
        match self {
            Self::Orthogonal => None,
            Self::Rounded => Some("%% linje:routing rounded"),
            Self::Curved => Some("%% linje:routing curved"),
        }
    }

    /// Only a recognized comment immediately after the flowchart header
    /// describes routing. Other comments are left for the source editor.
    pub fn read<'a>(lines: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>) -> Self {
        for mode in [Self::Rounded, Self::Curved] {
            if lines
                .next_if(|line| Some(line.trim()) == mode.comment())
                .is_some()
            {
                return mode;
            }
        }
        Self::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    Center,
    Left,
    Right,
    Title,
    /// Rotate the text about its centre, keeping the logical width along the axis.
    Vertical,
}

pub enum Shape {
    Box {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        border: Border,
        color: usize,
    },
    Text {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        label: String,
        layout: Label,
        on_fill: bool,
    },
    Marker {
        x: f64,
        y: f64,
        radius: f64,
        series: usize,
    },
    Path {
        points: Vec<(f64, f64)>,
        arrow: bool,
        style: LineStyle,
    },
    Wedge {
        x: f64,
        y: f64,
        radius: f64,
        start: f64,
        end: f64,
        color: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Flow,
    Sequence,
    Pie,
    Gantt,
    XY,
}

pub struct Scene {
    pub kind: Kind,
    pub width: f64,
    pub height: f64,
    pub shapes: Vec<Shape>,
    // Source identifiers in declaration order, independent of displayed labels.
    pub identifiers: Vec<String>,
}

impl Scene {
    fn new(kind: Kind, width: f64, height: f64) -> Self {
        Self {
            kind,
            width,
            height,
            shapes: Vec::new(),
            identifiers: Vec::new(),
        }
    }

    fn text(&mut self, x: f64, y: f64, width: f64, label: &str) {
        self.label(x, y, width, 26.0, label);
    }

    fn label(&mut self, x: f64, y: f64, width: f64, height: f64, label: &str) {
        self.placed_label((x, y), (width, height), label, Label::Center);
    }

    fn placed_label(
        &mut self,
        (x, y): (f64, f64),
        (width, height): (f64, f64),
        label: &str,
        layout: Label,
    ) {
        self.shapes.push(Shape::Text {
            x,
            y,
            width,
            height,
            label: label.trim().trim_matches('"').into(),
            layout,
            on_fill: false,
        });
    }

    fn box_at(&mut self, x: f64, y: f64, w: f64, h: f64, border: Border, color: usize) {
        self.shapes.push(Shape::Box {
            x,
            y,
            w,
            h,
            border,
            color,
        });
    }

    fn path(&mut self, points: &[(f64, f64)], arrow: bool, style: LineStyle) {
        self.shapes.push(Shape::Path {
            points: points.to_vec(),
            arrow,
            style,
        });
    }
}

#[derive(Clone, Debug)]
pub struct DiagramError {
    pub line: usize,
    pub message: String,
}

impl DiagramError {
    fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

pub type DiagramResult = Result<Arc<Scene>, DiagramError>;
type Scenes = VecDeque<(Language, String, DiagramResult)>;
type SourceLine<'a> = (usize, &'a str);

pub fn cached(source: &str) -> DiagramResult {
    if source.len() > 20_000 {
        return Err(DiagramError::new(
            0,
            tr(
                "This diagram is too large. Split it into smaller diagrams.",
                "Diagrammet er for stort. Del det opp i mindre diagrammer.",
            ),
        ));
    }
    let language = Language::current();
    static CACHE: Mutex<Scenes> = Mutex::new(VecDeque::new());
    {
        let mut cache = CACHE.lock().unwrap();
        if let Some(index) = cache
            .iter()
            .position(|(lang, key, _)| *lang == language && key == source)
        {
            let entry = cache.remove(index).unwrap();
            let result = entry.2.clone();
            cache.push_front(entry);
            return result;
        }
    }
    let scene = parse(source).map(Arc::new);
    let mut cache = CACHE.lock().unwrap();
    cache.push_front((language, source.into(), scene.clone()));
    cache.truncate(24);
    scene
}

fn parse(source: &str) -> Result<Scene, DiagramError> {
    let lines: Vec<_> = source
        .lines()
        .map(str::trim)
        .enumerate()
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"))
        .take(101)
        .collect();
    if lines.len() > 100 {
        return Err(DiagramError::new(
            lines[100].0,
            tr(
                "Use at most 100 lines of Mermaid statements per diagram.",
                "Bruk høyst 100 linjer med Mermaid-kode per diagram.",
            ),
        ));
    }
    let (first, rest) = lines.split_first().ok_or_else(|| {
        DiagramError::new(
            0,
            tr(
                "Start the block with a diagram type such as gantt or flowchart.",
                "Start blokken med en diagramtype som gantt eller flowchart.",
            ),
        )
    })?;
    let (title, &(header_line, first), rest) = if first.1 == "---" {
        let Some((title, [(_, "---"), first, rest @ ..])) = rest.split_first() else {
            return Err(DiagramError::new(
                first.0,
                tr(
                    "Use a title followed by --- and a diagram type.",
                    "Angi en tittel etterfulgt av --- og en diagramtype.",
                ),
            ));
        };
        let title = title.1.strip_prefix("title:").ok_or_else(|| {
            DiagramError::new(
                title.0,
                tr(
                    "This diagram header supports only a title field.",
                    "Bare tittelfeltet støttes i denne diagramtoppen.",
                ),
            )
        })?;
        (Some(title.trim()), first, rest)
    } else {
        (None, first, rest)
    };
    let (kind, tail) = first.split_once(char::is_whitespace).unwrap_or((first, ""));
    let mut header = tail.split_whitespace();
    let invalid = || {
        DiagramError::new(
            header_line,
            tr(
                "Invalid or unsupported diagram syntax. See the Markdown Cheat Sheet.",
                "Ugyldig eller ukjent diagramsyntaks. Se hurtigguiden for Markdown.",
            ),
        )
    };
    let mut scene = if matches!(kind, "xychart" | "xychart-beta") {
        xy::Chart::parse(header_line, tail.trim(), rest)?.scene()
    } else if kind == "gantt" {
        if header.next().is_some() {
            return Err(DiagramError::new(
                header_line,
                tr(
                    "Put gantt on its own line.",
                    "Skriv gantt på en egen linje.",
                ),
            ));
        }
        if let Some((line, _)) = source
            .lines()
            .enumerate()
            .find(|(_, text)| text.trim_start().starts_with("%%{"))
        {
            return Err(DiagramError::new(
                line,
                tr(
                    "Configuration directives are unsupported in Linje Writer Gantt charts.",
                    "Linje Writer støtter ikke konfigurasjonsdirektiver i Gantt-diagrammer.",
                ),
            ));
        }
        gantt(rest, header_line)?
    } else {
        let rest: Vec<_> = rest.iter().map(|(_, text)| *text).collect();
        match kind {
            "flowchart" | "graph" => {
                let direction = header.next().unwrap_or("TD").trim_end_matches(';');
                if header.next().is_some() {
                    return Err(invalid());
                }
                let mut body = source
                    .lines()
                    .skip(header_line + 1)
                    .filter(|s| !s.trim().is_empty())
                    .peekable();
                flowchart(direction, &rest, Routing::read(&mut body))
            }
            "sequenceDiagram" if header.next().is_none() => sequence(&rest),
            "pie" => {
                let tail = tail.trim_start();
                let (word, remainder) = tail.split_once(char::is_whitespace).unwrap_or((tail, ""));
                let show_values = word == "showData";
                let tail = if show_values {
                    remainder.trim_start()
                } else {
                    tail
                };
                let title = if tail.is_empty() {
                    ""
                } else {
                    pie_title(tail).ok_or_else(invalid)?
                };
                pie(&rest, show_values, title)
            }
            "sequenceDiagram" => return Err(invalid()),
            _ => {
                return Err(DiagramError::new(
                    header_line,
                    tr(
                        "Use a supported diagram type: flowchart, sequenceDiagram, pie, gantt or xychart.",
                        "Bruk flowchart, sequenceDiagram, pie, gantt eller xychart.",
                    ),
                ));
            }
        }
        .ok_or_else(invalid)?
    };
    if let Some(title) = title {
        for shape in &mut scene.shapes {
            match shape {
                Shape::Box { y, .. }
                | Shape::Text { y, .. }
                | Shape::Marker { y, .. }
                | Shape::Wedge { y, .. } => *y += 35.0,
                Shape::Path { points, .. } => points.iter_mut().for_each(|(_, y)| *y += 35.0),
            }
        }
        scene.height += 35.0;
        scene.label(8.0, 20.0, scene.width - 16.0, 34.0, title);
        scene.shapes.rotate_right(1);
    }
    Ok(scene)
}

#[derive(Clone)]
struct Node {
    label: String,
    border: Border,
}

fn flow_node<'a>(
    node: &'a str,
    nodes: &mut Vec<Node>,
    names: &mut HashMap<String, usize>,
) -> Option<(usize, &'a str)> {
    let node = node.trim_start();
    let end = node
        .bytes()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
        .count();
    if end == 0 {
        return None;
    }
    let name = &node[..end];
    let mut rest = node[end..].trim_start();
    let mut label = None;
    if let Some((open, close, border)) = FLOW_SHAPES
        .into_iter()
        .find(|(open, ..)| rest.starts_with(open))
    {
        let (caption, tail) = rest[open.len()..].split_once(close)?;
        let caption = caption.trim_matches('"');
        if caption.is_empty() {
            return None;
        }
        label = Some(Node {
            label: caption.into(),
            border,
        });
        rest = tail.trim_start();
    }
    let index = if let Some(&index) = names.get(name) {
        if let Some(label) = label {
            nodes[index] = label;
        }
        index
    } else {
        if nodes.len() >= 40 {
            return None;
        }
        let index = nodes.len();
        names.insert(name.into(), index);
        nodes.push(label.unwrap_or_else(|| Node {
            label: name.into(),
            border: Border::Rounded,
        }));
        index
    };
    Some((index, rest))
}

mod flow;

struct Edge {
    from: usize,
    to: usize,
    arrow: bool,
    style: LineStyle,
    label: Option<String>,
}

fn flowchart(direction: &str, lines: &[&str], routing: Routing) -> Option<Scene> {
    let horizontal = matches!(direction, "LR" | "RL");
    let reverse = matches!(direction, "RL" | "BT");
    if !matches!(direction, "LR" | "RL" | "TD" | "TB" | "BT") {
        return None;
    }
    let mut nodes = Vec::new();
    let mut names = HashMap::new();
    let mut edges = Vec::<Edge>::new();
    for statement in lines
        .iter()
        .flat_map(|line| line.split(';'))
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let (mut from, mut tail) = flow_node(statement, &mut nodes, &mut names)?;
        while !tail.is_empty() {
            let (token, rest) = ["-.->", "==>", "-->", "---"]
                .iter()
                .find_map(|token| tail.strip_prefix(token).map(|rest| (*token, rest)))?;
            tail = rest.trim_start();
            let label = if let Some(text) = tail.strip_prefix('|') {
                let (label, rest) = text.split_once('|')?;
                tail = rest;
                Some(label.trim().to_owned())
            } else {
                None
            };
            let (to, rest) = flow_node(tail, &mut nodes, &mut names)?;
            edges.push(Edge {
                from,
                to,
                arrow: token != "---",
                style: match token {
                    "==>" => LineStyle::Thick,
                    "-.->" => LineStyle::Dashed,
                    _ => LineStyle::Solid,
                },
                label,
            });
            if edges.len() > 100 {
                return None;
            }
            from = to;
            tail = rest;
        }
    }
    if nodes.is_empty() {
        return None;
    }
    let mut scene = flow::layout(&nodes, &edges, horizontal, reverse, routing);
    scene.identifiers.resize(names.len(), String::new());
    for (id, index) in names {
        scene.identifiers[index] = id;
    }
    let (mut shapes, mut labels): (Vec<_>, Vec<_>) = scene
        .shapes
        .into_iter()
        .partition(|shape| !matches!(shape, Shape::Text { .. }));
    labels.sort_by(|a, b| {
        let (Shape::Text { x: ax, y: ay, .. }, Shape::Text { x: bx, y: by, .. }) = (a, b) else {
            unreachable!()
        };
        ay.total_cmp(by).then_with(|| ax.total_cmp(bx))
    });
    shapes.extend(labels);
    scene.shapes = shapes;
    Some(scene)
}

struct Participant<'a> {
    label: &'a str,
    actor: bool,
}

fn participant<'a>(
    names: &mut HashMap<&'a str, usize>,
    participants: &mut Vec<Participant<'a>>,
    name: &'a str,
) -> Option<usize> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return None;
    }
    if let Some(&index) = names.get(name) {
        return Some(index);
    }
    let index = participants.len();
    if index >= 12 {
        return None;
    }
    names.insert(name, index);
    participants.push(Participant {
        label: name,
        actor: false,
    });
    Some(index)
}

// The figure is 30 pt tall. The label's top inset leaves 2 pt below its feet.
const ACTOR_SPACE: f64 = 28.;

fn draw_actor(scene: &mut Scene, x: f64, y: f64) {
    scene.box_at(x - 5., y, 10., 10., Border::Circle, 0);
    scene.path(&[(x, y + 10.), (x, y + 21.)], false, LineStyle::Solid);
    scene.path(
        &[(x - 9., y + 14.), (x + 9., y + 14.)],
        false,
        LineStyle::Solid,
    );
    scene.path(
        &[(x - 7., y + 30.), (x, y + 21.), (x + 7., y + 30.)],
        false,
        LineStyle::Solid,
    );
}

fn sequence(lines: &[&str]) -> Option<Scene> {
    let mut names = HashMap::new();
    let mut participants = Vec::new();
    let mut messages = Vec::new();
    let mut numbers = false;
    for line in lines {
        if *line == "autonumber" {
            numbers = true;
            continue;
        }
        if let Some((role @ ("participant" | "actor"), spec)) = line.split_once(' ') {
            let (name, label) = spec
                .split_once(" as ")
                .map_or((spec, None), |(a, b)| (a, Some(b)));
            let index = participant(&mut names, &mut participants, name)?;
            participants[index].actor = role == "actor";
            if let Some(label) = label {
                participants[index].label = label;
            }
            continue;
        }
        let (route, message) = line.split_once(':')?;
        let (arrow, start, end) = ["-->>", "->>", "-->", "->"]
            .into_iter()
            .find_map(|arrow| route.split_once(arrow).map(|(a, b)| (arrow, a, b)))?;
        let a = participant(&mut names, &mut participants, start)?;
        let b = participant(&mut names, &mut participants, end)?;
        let text = if numbers {
            format!("{}  {}", messages.len() + 1, message.trim())
        } else {
            message.trim().into()
        };
        let style = if arrow.starts_with("--") {
            LineStyle::Dashed
        } else {
            LineStyle::Solid
        };
        messages.push((a, b, style, arrow.ends_with(">>"), text));
    }
    if participants.is_empty() {
        return None;
    }
    let mut identifiers = vec![String::new(); names.len()];
    for (id, index) in names {
        identifiers[index] = id.into();
    }
    let names = crate::paper::diagram_label_sizes(participants.iter().map(|p| p.label));
    let captions =
        crate::paper::diagram_label_sizes(messages.iter().map(|(_, _, _, _, text)| text.as_str()));
    let label_height = names.iter().map(|&(_, height)| height).fold(34.0, f64::max);
    let head = label_height
        + if participants.iter().any(|p| p.actor) {
            ACTOR_SPACE
        } else {
            0.
        };
    let step = names
        .iter()
        .map(|&(width, _)| width + 12.0)
        .chain(
            messages
                .iter()
                .zip(&captions)
                .map(|((a, b, ..), &(width, _))| width / a.abs_diff(*b).max(1) as f64),
        )
        .fold(78.0, f64::max);
    let height = |i: usize| {
        let (_, h): (f64, f64) = captions[i];
        h + if messages[i].0 == messages[i].1 {
            9.0
        } else {
            -6.0
        }
    };
    let bottom = 8.0 + head + (0..messages.len()).map(height).sum::<f64>() + 12.0;
    let overflow = if messages
        .iter()
        .any(|(a, b, ..)| a == b && *a == participants.len() - 1)
    {
        step / 2.0
    } else {
        0.0
    };
    let mut scene = Scene::new(
        Kind::Sequence,
        participants.len() as f64 * step + overflow + 16.0,
        bottom + 9.0,
    );
    scene.identifiers = identifiers;
    let at = |index| 8.0 + (index as f64 + 0.5) * step;
    for (index, (person, &(width, _))) in participants.iter().zip(&names).enumerate() {
        let x = at(index);
        let top = if person.actor {
            draw_actor(&mut scene, x, 8.);
            8. + ACTOR_SPACE
        } else {
            let y = 8. + (head - label_height) / 2.;
            scene.box_at(x - width / 2., y, width, label_height, Border::Rounded, 0);
            y
        };
        scene.label(
            x - width / 2.0 + 10.0,
            top + label_height / 2.0,
            width - 20.0,
            label_height - 8.0,
            person.label,
        );
        scene.path(
            &[(x, top + label_height), (x, bottom)],
            false,
            LineStyle::Dashed,
        );
    }
    let mut top = 10.0 + head;
    for (row, (a, b, style, arrow, text)) in messages.iter().enumerate() {
        let label_height = captions[row].1 - 12.0;
        let y = top + label_height + 3.0;
        let middle = top + label_height / 2.0;
        let (a, b) = (*a, *b);
        let (ax, bx) = (at(a), at(b));
        if a == b {
            scene.path(
                &[
                    (ax, y),
                    (ax + 31.0, y),
                    (ax + 31.0, y + 13.0),
                    (ax, y + 13.0),
                ],
                *arrow,
                *style,
            );
            scene.label(ax + 5.0, middle, step - 10.0, label_height, text);
        } else {
            scene.path(&[(ax, y), (bx, y)], *arrow, *style);
            scene.label(
                ax.min(bx) + 5.0,
                middle,
                (ax - bx).abs() - 10.0,
                label_height,
                text,
            );
        }
        top += height(row);
    }
    Some(scene)
}

fn pie_title(text: &str) -> Option<&str> {
    let (word, title) = text.split_once(char::is_whitespace)?;
    (word == "title" && !title.trim().is_empty()).then_some(title.trim())
}

fn pie<'a>(lines: &[&'a str], show_values: bool, mut title: &'a str) -> Option<Scene> {
    let mut sections = Vec::new();
    for line in lines {
        if let Some(value) = pie_title(line) {
            title = value;
            continue;
        }
        let (label, tail) = line.strip_prefix('"')?.split_once('"')?;
        let value: f64 = tail.trim_start().strip_prefix(':')?.trim().parse().ok()?;
        if value <= 0.0 || !value.is_finite() {
            return None;
        }
        sections.push((label, value));
    }
    let total: f64 = sections.iter().map(|(_, value)| value).sum();
    if sections.is_empty() || sections.len() > 20 || !total.is_finite() {
        return None;
    }
    let legend: Vec<_> = sections
        .iter()
        .enumerate()
        .map(|(index, (label, value))| {
            let number = index + 1;
            let share = value / total * 100.0;
            if show_values {
                format!("{number}. {label} · {value} ({share:.1}%)")
            } else {
                format!("{number}. {label} ({share:.1}%)")
            }
        })
        .collect();
    let sizes = crate::paper::diagram_label_sizes(legend.iter().map(String::as_str));
    let legend_width = sizes.iter().map(|&(w, _)| w - 16.0).fold(0.0, f64::max);
    let row_heights: Vec<_> = sizes.iter().map(|&(_, h)| (h - 12.0).max(19.0)).collect();
    let legend_height = row_heights.iter().sum::<f64>();
    let title_space = if title.is_empty() {
        0.0
    } else {
        crate::paper::diagram_label_sizes(std::iter::once(title))[0].1
    };
    let radius: f64 = 64.0;
    let body_height = (radius * 2.0).max(legend_height);
    let body_top = title_space + 10.0;
    let legend_x = 2.0 * radius + 27.0;
    let mut scene = Scene::new(
        Kind::Pie,
        legend_x + 19.0 + legend_width + 10.0,
        body_top + body_height + 10.0,
    );
    if !title.is_empty() {
        scene.label(
            10.0,
            title_space / 2.0 + 5.0,
            scene.width - 20.0,
            title_space,
            title,
        );
    }
    let mut start = std::f64::consts::FRAC_PI_2;
    let mut y = body_top + (body_height - legend_height) / 2.0;
    for (index, ((_, value), (text, height))) in sections
        .into_iter()
        .zip(legend.into_iter().zip(row_heights))
        .enumerate()
    {
        let end = start - value / total * std::f64::consts::TAU;
        let color = 1 + index % 6;
        scene.shapes.push(Shape::Wedge {
            x: radius + 10.0,
            y: body_top + body_height / 2.0,
            radius,
            start,
            end,
            color,
        });
        if value / total >= 0.055 {
            let angle = (start + end) / 2.0;
            let x = radius + 10.0 + radius * 0.69 * angle.cos();
            let y = body_top + body_height / 2.0 - radius * 0.69 * angle.sin();
            scene.shapes.push(Shape::Text {
                x: x - 9.0,
                y,
                width: 18.0,
                height: 17.0,
                label: (index + 1).to_string(),
                layout: Label::Center,
                on_fill: true,
            });
        }
        let center = y + height / 2.0;
        scene.box_at(legend_x, center - 5.0, 10.0, 10.0, Border::Square, color);
        scene.shapes.push(Shape::Text {
            x: legend_x + 17.0,
            y: center,
            width: legend_width,
            height,
            label: text,
            layout: Label::Left,
            on_fill: false,
        });
        y += height;
        start = end;
    }
    Some(scene)
}

#[derive(Clone, Copy, Default)]
enum DateFormat {
    #[default]
    Iso,
    DayFirst,
    Dotted,
}

/// Validate a visual Gantt field with the same calendar rules as the parser.
pub fn valid_gantt_date(pattern: &str, text: &str) -> bool {
    DateFormat::named(pattern)
        .and_then(|format| format.parse(text))
        .is_some()
}

impl DateFormat {
    fn named(format: &str) -> Option<Self> {
        match format {
            "YYYY-MM-DD" => Some(Self::Iso),
            "DD-MM-YYYY" => Some(Self::DayFirst),
            "DD.MM.YYYY" => Some(Self::Dotted),
            _ => None,
        }
    }

    fn pattern(self) -> &'static str {
        match self {
            Self::Iso => "YYYY-MM-DD",
            Self::DayFirst => "DD-MM-YYYY",
            Self::Dotted => "DD.MM.YYYY",
        }
    }

    fn parse(self, value: &str) -> Option<i32> {
        let separator = if matches!(self, Self::Dotted) {
            '.'
        } else {
            '-'
        };
        let mut fields = value.split(separator).map(|field| {
            (!field.is_empty() && field.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| field.parse::<i32>().ok())
                .flatten()
        });
        let (a, b, c) = (fields.next()??, fields.next()??, fields.next()??);
        let (year, month, day) = match self {
            Self::Iso => (a, b, c),
            Self::DayFirst | Self::Dotted => (c, b, a),
        };
        if fields.next().is_some()
            || !(1..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || !(1..=days_in_month(year, month)).contains(&day)
        {
            return None;
        }
        Some(year_start(year) + (1..month).map(|m| days_in_month(year, m)).sum::<i32>() + day - 1)
    }
}

use crate::calendar::{date_parts, days_in_month, year_start};

enum AxisPart {
    Literal(char),
    Format(char),
}

struct AxisFormat(Vec<AxisPart>);

impl AxisFormat {
    fn parse(pattern: &str) -> Option<Self> {
        let pattern = match DateFormat::named(pattern) {
            Some(DateFormat::Iso) => "%Y-%m-%d",
            Some(DateFormat::DayFirst) => "%d-%m-%Y",
            Some(DateFormat::Dotted) => "%d.%m.%Y",
            None => pattern,
        };
        if pattern.chars().count() > 40 {
            return None;
        }
        let mut parts = Vec::new();
        let mut has_date = false;
        let mut chars = pattern.chars();
        while let Some(ch) = chars.next() {
            if ch == '%' {
                match chars.next()? {
                    '%' => parts.push(AxisPart::Literal('%')),
                    token @ ('d' | 'e' | 'm' | 'b' | 'B' | 'y' | 'Y') => {
                        has_date = true;
                        parts.push(AxisPart::Format(token));
                    }
                    _ => return None,
                }
            } else {
                parts.push(AxisPart::Literal(ch));
            }
        }
        has_date.then_some(Self(parts))
    }

    fn label(&self, days: i32) -> String {
        use std::fmt::Write;

        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let (year, month, day) = date_parts(days);
        let mut label = String::new();
        for part in &self.0 {
            match *part {
                AxisPart::Literal(ch) => label.push(ch),
                AxisPart::Format('b') => label.push_str(&MONTHS[(month - 1) as usize][..3]),
                AxisPart::Format('B') => label.push_str(MONTHS[(month - 1) as usize]),
                AxisPart::Format(token) => {
                    let result = match token {
                        'd' => write!(label, "{day:02}"),
                        'e' => write!(label, "{day:2}"),
                        'm' => write!(label, "{month:02}"),
                        'y' => write!(label, "{:02}", year % 100),
                        'Y' => write!(label, "{year:04}"),
                        _ => unreachable!(),
                    };
                    result.expect("writing to a String cannot fail");
                }
            }
        }
        label
    }
}

struct GanttTask {
    label: String,
    start: i32,
    end: i32,
    color: usize,
}

fn gantt(lines: &[SourceLine<'_>], header_line: usize) -> Result<Scene, DiagramError> {
    let mut input = DateFormat::default();
    let mut axis = None;
    for &(line, statement) in lines {
        let (name, value) = directive(statement);
        match name {
            "dateFormat" => {
                input = DateFormat::named(value).ok_or_else(|| {
                    DiagramError::new(
                        line,
                        tr(
                            "Use dateFormat YYYY-MM-DD, DD-MM-YYYY or DD.MM.YYYY.",
                            "Bruk dateFormat YYYY-MM-DD, DD-MM-YYYY eller DD.MM.YYYY.",
                        ),
                    )
                })?;
            }
            "axisFormat" => {
                axis = Some(AxisFormat::parse(value).ok_or_else(|| {
                    DiagramError::new(
                        line,
                        tr(
                            "Unsupported axisFormat. Try %d.%m.%Y or %b %d.",
                            "Ugyldig axisFormat. Prøv %d.%m.%Y eller %b %d.",
                        ),
                    )
                })?);
            }
            _ => {}
        }
    }

    let mut title = "";
    let mut tasks: Vec<GanttTask> = Vec::new();
    let mut dates = HashMap::new();
    let mut sections = Vec::new();
    for &(line, statement) in lines {
        let (name, value) = directive(statement);
        let error = |message: &str| DiagramError::new(line, message);
        match name {
            "dateFormat" | "axisFormat" => continue,
            "title" => {
                title = value;
                continue;
            }
            "section" => {
                if value.is_empty() {
                    return Err(error(tr(
                        "Give this Gantt section a name after section.",
                        "Skriv et navn etter section.",
                    )));
                }
                sections.push((tasks.len(), value));
                continue;
            }
            "excludes" | "includes" | "weekend" | "tickInterval" | "todayMarker" | "weekday"
                if !statement.contains(':') =>
            {
                return Err(DiagramError::new(
                    line,
                    tr_format!(
                        "Gantt directive '{name}' is unsupported in Linje Writer.",
                        "Linje Writer støtter ikke Gantt-direktivet «{name}»."
                    ),
                ));
            }
            _ => {}
        }
        let (label, sequence) = statement.split_once(':').ok_or_else(|| {
            error(tr(
                "Expected a Gantt task, for example Review :after draft, 2d.",
                "Forventet en Gantt-oppgave, for eksempel Kontroll :after utkast, 2d.",
            ))
        })?;
        let label = label.trim();
        if label.is_empty() {
            return Err(error(tr(
                "Give this Gantt task a name before the colon.",
                "Gi Gantt-oppgaven et navn før kolonet.",
            )));
        }
        let mut fields = sequence.split(',').map(str::trim).peekable();
        let mut color = 1;
        let mut statuses = Vec::new();
        while let Some(status) =
            fields.next_if(|word| matches!(*word, "done" | "active" | "crit" | "milestone"))
        {
            let (order, status) = match status {
                "done" => (3, "done"),
                "crit" => (4, "critical"),
                "milestone" => (5, "milestone"),
                _ => (2, "active"),
            };
            color = color.max(order);
            if !statuses.contains(&status) {
                statuses.push(status);
            }
        }
        let fields: Vec<_> = fields.collect();
        let (id, from, to) = match fields.as_slice() {
            [to] => (None, None, *to),
            [from, to] => (None, Some(*from), *to),
            [id, from, to] => (Some(*id), Some(*from), *to),
            _ => {
                return Err(error(tr(
                    "Use a task ID, start date or after reference, and end date or duration.",
                    "Angi oppgave-ID, startdato eller after-referanse og sluttdato eller varighet.",
                )));
            }
        };
        if fields.contains(&"") {
            return Err(error(tr(
                "A Gantt task field is empty. Check the commas on this line.",
                "Et felt i Gantt-oppgaven er tomt. Kontroller kommaene på denne linjen.",
            )));
        }
        if let Some(id) = id {
            if id.chars().any(char::is_whitespace) {
                return Err(error(tr(
                    "Use a task ID without spaces before the start date.",
                    "Bruk en oppgave-ID uten mellomrom før startdatoen.",
                )));
            }
            if dates.contains_key(id) {
                return Err(DiagramError::new(
                    line,
                    tr_format!(
                        "Task ID '{id}' is already in use.",
                        "Oppgave-ID-en «{id}» er allerede i bruk."
                    ),
                ));
            }
        }
        let date_error = |which| {
            DiagramError::new(
                line,
                tr_format!(
                    "Invalid {which} date. Use a calendar date in {} format.",
                    "Ugyldig dato ({which}). Bruk en kalenderdato i formatet {}.",
                    input.pattern()
                ),
            )
        };
        let start = match from {
            None => tasks.last().map(|task| task.end).ok_or_else(|| {
                error(tr(
                    "Give the first Gantt task an explicit start date.",
                    "Angi startdato for den første Gantt-oppgaven.",
                ))
            })?,
            Some(from) => {
                let (name, value) = directive(from);
                if name == "after" {
                    let mut latest = None;
                    for id in value.split_whitespace() {
                        let end = *dates.get(id).ok_or_else(|| DiagramError::new(line,
                            tr_format!("No earlier task has the ID '{id}'. Check the spelling or move that task earlier.", "Ingen tidligere oppgave har ID-en «{id}». Kontroller skrivemåten eller flytt oppgaven opp.")))?;
                        latest = Some(latest.map_or(end, |previous: i32| previous.max(end)));
                    }
                    latest.ok_or_else(|| {
                        error(tr(
                            "Give at least one earlier task ID after 'after'.",
                            "Angi minst én tidligere oppgave-ID etter «after».",
                        ))
                    })?
                } else {
                    input.parse(from).ok_or_else(|| date_error("start"))?
                }
            }
        };
        let end =
            gantt_end(input, start, to).map_err(|message| DiagramError::new(line, message))?;
        let label = if statuses.is_empty() {
            label.to_owned()
        } else {
            format!("{label} ({})", statuses.join(", "))
        };
        if let Some(id) = id {
            dates.insert(id, end);
        }
        tasks.push(GanttTask {
            label,
            start,
            end,
            color,
        });
    }
    if tasks.is_empty() {
        return Err(DiagramError::new(
            header_line,
            tr(
                "Add at least one Gantt task with a start date.",
                "Legg til minst én Gantt-oppgave med startdato.",
            ),
        ));
    }
    sections.retain(|(index, _)| *index < tasks.len());
    Ok(gantt_scene(title, &sections, &tasks, axis.as_ref()))
}

fn directive(statement: &str) -> (&str, &str) {
    let (name, value) = statement
        .split_once(char::is_whitespace)
        .unwrap_or((statement, ""));
    (name, value.trim())
}

fn gantt_end(input: DateFormat, start: i32, value: &str) -> Result<i32, String> {
    if matches!(directive(value).0, "until" | "vert") {
        return Err(tr(
            "This Gantt task needs an end date or a duration in days or weeks.",
            "Gantt-oppgaven trenger en sluttdato eller varighet i dager eller uker.",
        )
        .into());
    }
    let end = if let Some(date) = input.parse(value) {
        date
    } else if value.contains(['-', '.', '/'])
        && !value.starts_with('-')
        && value.ends_with(|ch: char| ch.is_ascii_digit())
    {
        return Err(tr_format!(
            "Invalid end date. Use a calendar date in {} format.",
            "Ugyldig sluttdato. Bruk en kalenderdato i formatet {}.",
            input.pattern()
        ));
    } else {
        let units = match value.as_bytes().last() {
            Some(b'd') => 1,
            Some(b'w') => 7,
            _ => {
                return Err(tr_format!(
                    "Use an end date in {} format or a duration such as 3d or 2w.",
                    "Bruk sluttdato i formatet {} eller en varighet som 3d eller 2w.",
                    input.pattern()
                ));
            }
        };
        let amount = &value[..value.len() - 1];
        if amount.is_empty() || !amount.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(tr(
                "Use a whole, nonnegative number of days (d) or weeks (w).",
                "Bruk et helt antall dager (d) eller uker (w) fra null og oppover.",
            )
            .into());
        }
        amount
            .parse::<i32>()
            .ok()
            .and_then(|n| n.checked_mul(units))
            .and_then(|days| start.checked_add(days))
            .filter(|&day| day < year_start(10_000))
            .ok_or_else(|| {
                tr(
                    "This duration extends past the year 9999.",
                    "Varigheten går ut over år 9999.",
                )
                .to_owned()
            })?
    };
    if end < start {
        return Err(tr(
            "The end date must be on or after the start date.",
            "Sluttdatoen kan ikke være før startdatoen.",
        )
        .into());
    }
    Ok(end)
}

struct AxisTick {
    day: i32,
    label: String,
    width: f64,
}

fn axis_ticks(axis: &AxisFormat, start: i32, days: i32) -> (Vec<AxisTick>, f64) {
    use std::collections::BTreeMap;

    let divisions = days.clamp(1, 6);
    let candidates =
        (1..=divisions).flat_map(|count| (0..=count).map(move |index| index * days / count));
    let mut labels: BTreeMap<_, _> = candidates
        .map(|day| (day, axis.label(start + day)))
        .collect();
    let sizes = crate::paper::diagram_axis_widths(labels.values().map(String::as_str));
    let widths: HashMap<_, _> = labels.keys().copied().zip(sizes).collect();
    let chart = (divisions as f64 * 49.0)
        .max(124.0)
        .max((widths[&0] + widths[&days]) / 2.0 + 8.0);
    let labels_for = |count| {
        let mut days_to_label = Vec::new();
        for index in 0..=count {
            let day = index * days / count;
            if days_to_label
                .last()
                .is_none_or(|previous| labels[previous] != labels[&day])
            {
                days_to_label.push(day);
            }
        }
        days_to_label
    };
    let selected = (1..=divisions)
        .rev()
        .map(labels_for)
        .find(|values| {
            values.windows(2).all(|pair| {
                let distance = f64::from(pair[1] - pair[0]) * chart / f64::from(days.max(1));
                distance >= (widths[&pair[0]] + widths[&pair[1]]) / 2.0 + 8.0
            })
        })
        .unwrap_or_else(|| labels_for(1));
    let ticks = selected
        .into_iter()
        .map(|day| AxisTick {
            day,
            label: labels.remove(&day).unwrap(),
            width: widths[&day],
        })
        .collect();
    (ticks, chart)
}

fn gantt_scene(
    title: &str,
    sections: &[(usize, &str)],
    tasks: &[GanttTask],
    axis: Option<&AxisFormat>,
) -> Scene {
    let start = tasks.iter().map(|task| task.start).min().unwrap();
    let end = tasks.iter().map(|task| task.end).max().unwrap();
    let days = end - start;
    let default_axis = || {
        AxisFormat::parse(if date_parts(start).0 == date_parts(end).0 {
            "%m-%d"
        } else {
            "%Y-%m-%d"
        })
        .unwrap()
    };
    let fallback;
    let axis = if let Some(axis) = axis {
        axis
    } else {
        fallback = default_axis();
        &fallback
    };
    let (ticks, chart) = axis_ticks(axis, start, days);
    let labels = crate::paper::diagram_label_sizes(
        tasks
            .iter()
            .map(|task| task.label.as_str())
            .chain(sections.iter().map(|&(_, label)| label)),
    );
    let label_width = labels.iter().map(|&(w, _)| w).fold(92.0, f64::max);
    let axis_pad = ticks
        .iter()
        .map(|tick| tick.width / 2.0)
        .fold(10.0, f64::max)
        + 5.0;
    let origin = label_width + axis_pad / 2.0;
    let row = labels.iter().map(|&(_, h)| h - 12.0).fold(21.0, f64::max);
    let title_height = if title.is_empty() { 0.0 } else { 30.0 };
    let top = title_height + 25.0;
    let height = (tasks.len() + sections.len()) as f64 * row + top + 12.0;
    let width = origin + chart + axis_pad;
    let x_at = |day| {
        if days == 0 {
            origin + chart / 2.0
        } else {
            origin + f64::from(day) * chart / f64::from(days)
        }
    };
    let mut scene = Scene::new(Kind::Gantt, width, height);
    if !title.is_empty() {
        scene.label(10.0, title_height / 2.0, width - 20.0, title_height, title);
    }
    for tick in ticks {
        let x = x_at(tick.day);
        scene.path(&[(x, top), (x, height - 9.0)], false, LineStyle::Dashed);
        scene.text(x - tick.width / 2.0, top - 10.0, tick.width, &tick.label);
    }
    let mut y = top;
    let mut sections = sections.iter().copied().peekable();
    for (index, task) in tasks.iter().enumerate() {
        while let Some((_, section)) = sections.next_if(|(row, _)| *row == index) {
            scene.box_at(7.0, y + 1.0, width - 14.0, row - 2.0, Border::Square, 0);
            scene.label(8.0, y + row / 2.0, label_width - 16.0, row - 2.0, section);
            y += row;
        }
        let start_x = x_at(task.start - start);
        let end_x = x_at(task.end - start);
        let (x, w, border) = if task.color == 5 {
            ((start_x + end_x) / 2.0 - 6.0, 12.0, Border::Diamond)
        } else {
            (start_x, (end_x - start_x).max(1.0), Border::Rounded)
        };
        scene.label(
            8.0,
            y + row / 2.0,
            label_width - 16.0,
            row - 2.0,
            &task.label,
        );
        scene.box_at(x, y + row / 2.0 - 6.0, w, 12.0, border, task.color);
        y += row;
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gantt_calculates_leap_days_weeks_and_the_latest_dependency() {
        for (format, first, leap) in [
            ("YYYY-MM-DD", "2024-02-28", "2024-02-29"),
            ("DD-MM-YYYY", "28-02-2024", "29-02-2024"),
            ("DD.MM.YYYY", "28.02.2024", "29.02.2024"),
        ] {
            let scene = parse(&format!(
                "gantt\naxisFormat %d %b %Y\nWeek :done, week, {first}, 1w\nDay :active, day, {leap}, 1d\nRelease :crit, milestone, release, after week day, 0d\nFollow-up :2d\ndateFormat {format}"
            )).unwrap();
            let marks: Vec<_> = scene
                .shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Box {
                        x,
                        w,
                        border,
                        color,
                        ..
                    } => Some((*x, *w, border, *color)),
                    _ => None,
                })
                .collect();
            let [week, day, release, follow] = marks.as_slice() else {
                panic!("expected four tasks")
            };
            let daily_width = week.1 / 7.0;
            assert!((day.0 - week.0 - daily_width).abs() < 1e-8);
            assert!((day.1 - daily_width).abs() < 1e-8);
            assert!((release.0 + release.1 / 2.0 - week.0 - week.1).abs() < 1e-8);
            assert!((follow.0 - (release.0 + release.1 / 2.0)).abs() < 1e-8);
            assert!((follow.1 - 2.0 * daily_width).abs() < 1e-8);
            assert!(matches!(release.2, Border::Diamond));
            assert_eq!([week.3, day.3, release.3, follow.3], [3, 2, 5, 1]);
            for expected in [
                "28 Feb 2024",
                "08 Mar 2024",
                "Release (critical, milestone)",
            ] {
                assert!(
                    scene.shapes.iter().any(
                        |shape| matches!(shape, Shape::Text { label, .. } if label == expected)
                    )
                );
            }
        }
        assert!(DateFormat::Iso.parse("1900-02-29").is_none());
        assert!(DateFormat::Iso.parse("2000-02-29").is_some());
        assert_eq!(date_parts(year_start(10_000) - 1), (9999, 12, 31));
    }

    #[test]
    fn gantt_axes_fit_full_dates_and_show_a_single_day_once() {
        let axis = AxisFormat::parse("%d %B %Y").unwrap();
        let start = DateFormat::Iso.parse("2026-09-01").unwrap();
        for days in [0, 1, 4, 12, 185, 730] {
            let (ticks, chart) = axis_ticks(&axis, start, days);
            assert_eq!(ticks.first().unwrap().label, "01 September 2026");
            assert_eq!(ticks.last().unwrap().day, days);
            for pair in ticks.windows(2) {
                let distance = f64::from(pair[1].day - pair[0].day) * chart / f64::from(days);
                assert!(distance + 1e-8 >= (pair[0].width + pair[1].width) / 2.0 + 8.0);
            }
        }
        let scene = parse("gantt\naxisFormat %Y-%m-%d\nLaunch :milestone, 9999-12-31, 0d").unwrap();
        assert_eq!(
            scene
                .shapes
                .iter()
                .filter(|shape| matches!(shape, Shape::Text {
            label, ..
        } if label == "9999-12-31"))
                .count(),
            1
        );
    }

    #[test]
    fn gantt_errors_identify_invalid_and_unsupported_input() {
        for (statement, expected) in [
            ("dateFormat MM-DD-YYYY", "Use dateFormat"),
            ("axisFormat %H:%M", "Unsupported axisFormat"),
            ("excludes weekends", "directive 'excludes'"),
            ("Task :after unknown, 2d", "No earlier task"),
            ("Task :2025-02-29, 2d", "Invalid start date"),
            ("Task :2026-03-01, 2026-02-30", "Invalid end date"),
            ("Task :2026-03-01, 2026-02-28", "on or after"),
            ("Task :2026-03-01, -2w", "nonnegative"),
            ("Task :9999-12-31, 1d", "past the year 9999"),
            ("Task :9999-12-31, 2147483647w", "past the year 9999"),
        ] {
            let error = parse(&format!("gantt\n\n%% A comment\n{statement}"))
                .err()
                .unwrap();
            assert_eq!(error.line, 3);
            assert!(error.message.contains(expected), "{}", error.message);
        }
        let error = parse("gantt\nDraft :a, 2026-01-01, 3d\nReview :a, after a, 1d")
            .err()
            .unwrap();
        assert!(error.message.contains("already in use"));
    }

    #[test]
    fn pie_title_on_header_preserves_values_and_sector_proportions() {
        let scene = parse(
            "pie showData title Resources\n\"Development\": 40\n\"Design\": 25\n\"Other\": 35",
        )
        .unwrap();
        let labels: Vec<_> = scene
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { label, .. } => Some(label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            [
                "Resources",
                "1",
                "1. Development · 40 (40.0%)",
                "2",
                "2. Design · 25 (25.0%)",
                "3",
                "3. Other · 35 (35.0%)"
            ]
        );
        let sectors: Vec<_> = scene
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Wedge {
                    start, end, color, ..
                } => Some(((start - end) / std::f64::consts::TAU, color)),
                _ => None,
            })
            .collect();
        for ((proportion, color), expected) in sectors.into_iter().zip([0.40, 0.25, 0.35]) {
            assert!((proportion - expected).abs() < 1e-12);
            assert!(
                scene
                    .shapes
                    .iter()
                    .any(|shape| matches!(shape, Shape::Box { color: key, .. } if key == color))
            );
        }
    }

    #[test]
    fn flowchart_directions_and_node_sizes_follow_the_source() {
        for direction in ["TD", "TB", "BT", "LR", "RL"] {
            let source = format!(
                "flowchart {direction}\nA[Start] --> B[A longer description within the second node]"
            );
            let scene = cached(&source).unwrap();
            let boxes: Vec<_> = scene
                .shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Box { x, y, w, h, .. } => Some((x + w / 2.0, y + h / 2.0, *w)),
                    _ => None,
                })
                .collect();
            let (a, b) = (boxes[0], boxes[1]);
            assert!(b.2 > a.2);
            match direction {
                "LR" => assert!(a.0 < b.0),
                "RL" => assert!(a.0 > b.0),
                "BT" => assert!(a.1 > b.1),
                _ => assert!(a.1 < b.1),
            }
        }
        let scene = cached("pie showData\ntitle Share\n\"One\": 3\n\"Two\": 1").unwrap();
        assert!(
            scene
                .shapes
                .iter()
                .any(|shape| matches!(shape, Shape::Text { label, .. } if label.contains("75.0%")))
        );
    }

    #[test]
    fn sequence_actor_keeps_its_alias_and_lifeline_across_messages() {
        let source = "sequenceDiagram\nactor A as Åse\nparticipant B as Butikk\nA->>B: Hei\nB-->>A: Svar\nA->>A: Kontroller";
        let mixed = cached(source).unwrap();
        let boxes = cached(&source.replace("actor A", "participant A")).unwrap();
        assert_eq!(mixed.identifiers, ["A", "B"]);
        assert_eq!(mixed.width, boxes.width);
        assert_eq!(mixed.height, boxes.height + ACTOR_SPACE);
        let mut figures = 0;
        let mut rectangles = 0;
        let mut lifelines = Vec::new();
        let mut labels = Vec::new();
        for shape in &mixed.shapes {
            match shape {
                Shape::Box {
                    border: Border::Circle,
                    ..
                } => figures += 1,
                Shape::Box {
                    border: Border::Rounded,
                    ..
                } => rectangles += 1,
                Shape::Text {
                    label, y, height, ..
                } => labels.push((label.as_str(), y + height / 2.)),
                Shape::Path {
                    points,
                    arrow: false,
                    style: LineStyle::Dashed,
                } => lifelines.push(points),
                _ => {}
            }
        }
        assert_eq!((figures, rectangles), (1, 1));
        assert_eq!(
            labels.iter().map(|l| l.0).collect::<Vec<_>>(),
            ["Åse", "Butikk", "Hei", "Svar", "Kontroller"]
        );
        assert_eq!(lifelines.len(), 2);
        for (i, line) in lifelines.iter().enumerate() {
            assert!(line[0].1 > labels[i].1);
            assert_eq!(line[0].0, line[1].0);
            assert_eq!(line[1].1, lifelines[0][1].1);
        }
        // A message can introduce a participant before its role is declared.
        let late = cached("sequenceDiagram\nA->>B: Test\nactor A\nB-->>A: OK").unwrap();
        assert_eq!(late.identifiers, ["A", "B"]);
        assert!(late.shapes.iter().any(|s| matches!(
            s,
            Shape::Box {
                border: Border::Circle,
                ..
            }
        )));
        assert!(late.shapes.iter().any(|s| matches!(
            s,
            Shape::Box {
                border: Border::Rounded,
                ..
            }
        )));
    }

    #[test]
    fn renders_supported_diagrams_and_keeps_unknown_syntax_as_source() {
        for diagram in [
            "flowchart TD\nA[Start] -->|yes| B{Continue?}\nB --> C[Done]",
            "sequenceDiagram\nparticipant U as User\nU->>S: Hello\nS-->>U: Hi",
            "gantt\ndateFormat YYYY-MM-DD\nsection Work\nFirst :a, 2026-02-28, 3d\nNext :after a, 2d",
            "pie showData\ntitle Example\n\"One\": 12\n\"Two\": 8",
        ] {
            let scene = cached(diagram).unwrap();
            assert!(scene.shapes.len() >= 4);
            assert!(Arc::ptr_eq(&scene, &cached(diagram).unwrap()));
        }
        assert!(cached("flowchart TD\nclick A href \"https://example.com\"").is_err());
        assert!(DateFormat::Iso.parse("2025-02-29").is_none());
        assert_eq!(
            AxisFormat::parse("%m-%d")
                .unwrap()
                .label(DateFormat::Iso.parse("2026-12-06").unwrap()),
            "12-06"
        );
    }
}
