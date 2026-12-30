//! Editable subset of Writer's Mermaid dialect. Never regenerate the source
//! just for opening a diagram, switching views or rendering a preview.
use super::{tr, tr_format};
use crate::mermaid;
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum Model {
    Flow(Graph),
    Sequence(Graph),
    Pie(Pie),
    Gantt(Plan),
    XY(super::data::Data),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Graph {
    pub direction: String,
    pub routing: mermaid::Routing,
    pub numbers: bool,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub shape: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub arrow: String,
    pub label: String,
}

pub const FLOW: [&str; 4] = ["-->", "-.->", "==>", "---"];
pub const SEQUENCE: [&str; 4] = ["->>", "-->>", "->", "-->"];

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pie {
    pub title: String,
    pub values: bool,
    pub slices: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Plan {
    pub title: String,
    pub dates: String,
    pub axis: String,
    pub tasks: Vec<Task>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Task {
    pub section: Option<String>,
    pub name: String,
    pub id: String,
    pub date: String,
    pub after: Vec<String>,
    pub duration: String,
    pub unit: String,
    pub status: String,
    pub critical: bool,
    pub milestone: bool,
}

pub fn unique<'a>(ids: impl Iterator<Item = &'a str> + Clone) -> String {
    for i in 1.. {
        let id = format!("N{i}");
        if !ids.clone().any(|v| v == id) {
            return id;
        }
    }
    unreachable!()
}

fn closing(open: &str) -> &'static str {
    mermaid::FLOW_SHAPES
        .into_iter()
        .find(|(s, ..)| *s == open)
        .expect("flow shape")
        .1
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Active {
    Step(usize),
    Link(usize),
}

impl Graph {
    // Split only a chosen arrow or an unambiguous continuation. Keep its
    // label on the original side, especially on Yes/No branches.
    pub fn insert_step(&mut self, active: Option<Active>, label: &str) -> usize {
        let starter = self.nodes.len() == 2
            && self.nodes.iter().all(|n| n.shape == "([")
            && self.links.len() == 1
            && self.links[0].from == self.nodes[0].id
            && self.links[0].to == self.nodes[1].id;
        let (pos, split) = match active {
            Some(Active::Link(i)) => {
                let at = self
                    .nodes
                    .iter()
                    .position(|n| n.id == self.links[i].from)
                    .unwrap();
                (at + 1, Some(i))
            }
            Some(Active::Step(i)) => {
                let mut routes = self
                    .links
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.from == self.nodes[i].id);
                let split = match (routes.next(), routes.next()) {
                    (Some((j, l)), None) if l.from != l.to => Some(j),
                    _ => None,
                };
                (i + 1, split)
            }
            None if starter => (1, Some(0)),
            None => (self.nodes.len(), None),
        };
        let id = unique(self.nodes.iter().map(|n| n.id.as_str()));
        self.nodes.insert(
            pos,
            Node {
                id: id.clone(),
                name: format!("{label} {}", self.nodes.len() + 1),
                shape: "[".into(),
            },
        );
        if let Some(j) = split {
            let to = std::mem::replace(&mut self.links[j].to, id.clone());
            self.links.insert(
                j + 1,
                Link {
                    from: id,
                    to,
                    arrow: self.links[j].arrow.clone(),
                    label: String::new(),
                },
            );
        }
        pos
    }

    pub fn insert_link(&mut self, active: Option<Active>) -> usize {
        let count = self.nodes.len();
        let (pos, from, to) = match active {
            Some(Active::Link(i)) => {
                let l = &self.links[i];
                let at = self.nodes.iter().position(|n| n.id == l.to).unwrap();
                let next = (at + 1..at + 1 + count)
                    .map(|x| x % count)
                    .find(|&j| self.nodes[j].id != l.from && self.nodes[j].id != l.to)
                    .unwrap_or(at);
                (i + 1, l.from.clone(), next)
            }
            Some(Active::Step(i)) => (self.links.len(), self.nodes[i].id.clone(), (i + 1) % count),
            None => (
                self.links.len(),
                self.nodes[count.saturating_sub(2)].id.clone(),
                count - 1,
            ),
        };
        self.links.insert(
            pos,
            Link {
                from,
                to: self.nodes[to].id.clone(),
                arrow: FLOW[0].into(),
                label: String::new(),
            },
        );
        pos
    }

    fn node(&mut self, id: &str, shape: &str, label: Option<&str>) -> Option<String> {
        if id.is_empty() || !id.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return None;
        }
        if let Some(node) = self.nodes.iter_mut().find(|n| n.id == id) {
            if let Some(name) = label {
                node.name = name.into();
                node.shape = shape.into();
            }
        } else {
            self.nodes.push(Node {
                id: id.into(),
                shape: shape.into(),
                name: label.unwrap_or(id).into(),
            });
        }
        Some(id.into())
    }

    fn step<'a>(&mut self, line: &'a str) -> Option<(String, &'a str)> {
        let line = line.trim_start();
        let end = line
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        let (id, tail) = line.split_at(end);
        let tail = tail.trim_start();
        for (shape, close, _) in mermaid::FLOW_SHAPES {
            if let Some(rest) = tail.strip_prefix(shape) {
                let (label, rest) = rest.split_once(close)?;
                return Some((self.node(id, shape, Some(label))?, rest.trim_start()));
            }
        }
        Some((self.node(id, "(", None)?, tail))
    }

    fn flow(&mut self, line: &str) -> Option<()> {
        for stmt in line.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let (mut from, mut tail) = self.step(stmt)?;
            while !tail.is_empty() {
                let arrow = FLOW.into_iter().find(|s| tail.starts_with(s))?;
                tail = tail[arrow.len()..].trim_start();
                let mut label = "";
                if let Some(rest) = tail.strip_prefix('|') {
                    (label, tail) = rest.split_once('|')?;
                }
                let (to, rest) = self.step(tail)?;
                self.links.push(Link {
                    from,
                    to: to.clone(),
                    arrow: arrow.into(),
                    label: label.trim().into(),
                });
                from = to;
                tail = rest;
            }
        }
        Some(())
    }

    fn sequence(&mut self, line: &str) -> Option<()> {
        if line == "autonumber" {
            if !self.links.is_empty() {
                return None;
            }
            self.numbers = true;
            return Some(());
        }
        for role in ["participant", "actor"] {
            if let Some(spec) = line.strip_prefix(role).and_then(|s| s.strip_prefix(' ')) {
                let (id, name) = spec.split_once(" as ").unwrap_or((spec, spec));
                self.node(id, role, Some(name))?;
                return Some(());
            }
        }
        let (route, message) = line.split_once(':')?;
        // Match the longest token first: -->> also contains ->>.
        let (arrow, (a, b)) = ["-->>", "->>", "-->", "->"]
            .into_iter()
            .find_map(|s| route.split_once(s).map(|ends| (s, ends)))?;
        let from = self.node(a.trim(), "participant", None)?;
        let to = self.node(b.trim(), "participant", None)?;
        self.links.push(Link {
            from,
            to,
            arrow: arrow.into(),
            label: message.trim().into(),
        });
        Some(())
    }

    fn write(&self, flow: bool) -> String {
        let mut out = if flow {
            let mut header = format!("flowchart {}", self.direction);
            if let Some(comment) = self.routing.comment() {
                write!(header, "\n{comment}").unwrap();
            }
            header
        } else if self.numbers {
            "sequenceDiagram\nautonumber".into()
        } else {
            "sequenceDiagram".into()
        };
        for Node { id, name, shape } in &self.nodes {
            if flow {
                let close = closing(shape);
                write!(out, "\n{id}{shape}{name}{close}").unwrap();
            } else {
                write!(out, "\n{shape} {id} as {name}").unwrap();
            }
        }
        for Link {
            from,
            to,
            arrow,
            label,
        } in &self.links
        {
            if flow {
                write!(out, "\n{from} {arrow}").unwrap();
                if !label.is_empty() {
                    write!(out, "|{label}|").unwrap()
                }
                write!(out, " {to}").unwrap()
            } else {
                write!(out, "\n{from}{arrow}{to}: {label}").unwrap()
            }
        }
        out
    }
}

impl Pie {
    pub fn value(s: &str) -> Option<f64> {
        s.trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n > 0.)
    }
    fn write(&self) -> String {
        let mut out = "pie".to_owned();
        if self.values {
            out.push_str(" showData")
        }
        if !self.title.trim().is_empty() {
            write!(out, " title {}", self.title).unwrap()
        }
        for (name, value) in &self.slices {
            writeln!(out).unwrap();
            write!(out, "\"{name}\": {}", value.trim().replace(',', ".")).unwrap()
        }
        out
    }
}

impl Task {
    fn read(line: &str, section: String) -> Option<Self> {
        let (name, tail) = line.split_once(':')?;
        let mut task = Self {
            name: name.trim().into(),
            section: (!section.is_empty()).then_some(section),
            ..Default::default()
        };
        let mut parts = tail.split(',').map(str::trim).peekable();
        while let Some(tag) =
            parts.next_if(|s| matches!(*s, "done" | "active" | "crit" | "milestone"))
        {
            match tag {
                "crit" => task.critical = true,
                "milestone" => task.milestone = true,
                _ if task.status.is_empty() => task.status = tag.into(),
                _ => return None,
            }
        }
        let parts: Vec<_> = parts.collect();
        let (id, start, end) = match parts.as_slice() {
            [id, start, end] => (*id, *start, *end),
            [start, end] => ("", *start, *end),
            [end] => ("", "", *end),
            _ => return None,
        };
        task.id = id.into();
        if let Some(deps) = start
            .strip_prefix("after")
            .filter(|s| s.starts_with(char::is_whitespace))
        {
            task.after = deps.split_whitespace().map(str::to_string).collect();
        } else {
            task.date = start.into()
        }
        if end.ends_with(['d', 'w']) {
            task.unit = end[end.len() - 1..].into();
            task.duration = end[..end.len() - 1].into();
        } else {
            task.duration = end.into()
        }
        Some(task)
    }
}

pub fn date_pattern(dates: &str) -> &str {
    if dates.is_empty() {
        "YYYY-MM-DD"
    } else {
        dates
    }
}

impl Plan {
    // Mermaid allows tasks without an ID and an implicit start after the
    // previous row. Resolve these once so references survive renames and moves.
    // This representation is only serialized after a visual edit.
    fn resolve_dependencies(&mut self) {
        for i in 0..self.tasks.len() {
            if self.tasks[i].id.is_empty() {
                self.tasks[i].id = unique(self.tasks.iter().map(|t| t.id.as_str()));
            }
            if i > 0 && self.tasks[i].date.is_empty() && self.tasks[i].after.is_empty() {
                let previous = self.tasks[i - 1].id.clone();
                self.tasks[i].after.push(previous);
            }
        }
    }

    fn write(&self) -> String {
        let mut out = "gantt".to_owned();
        for (name, value) in [
            ("title", &self.title),
            ("dateFormat", &self.dates),
            ("axisFormat", &self.axis),
        ] {
            if !value.trim().is_empty() {
                write!(out, "\n{name} {value}").unwrap()
            }
        }
        for t in &self.tasks {
            if let Some(heading) = &t.section {
                write!(out, "\nsection {}", heading).unwrap()
            }
            write!(out, "\n{} :", t.name).unwrap();
            if !t.status.is_empty() {
                write!(out, "{}, ", t.status).unwrap()
            }
            if t.critical {
                out.push_str("crit, ")
            }
            if t.milestone {
                out.push_str("milestone, ")
            }
            if !t.id.is_empty() {
                write!(out, "{}, ", t.id).unwrap()
            }
            if !t.after.is_empty() {
                write!(out, "after {}, ", t.after.join(" ")).unwrap()
            } else if !t.date.is_empty() {
                write!(out, "{}, ", t.date).unwrap()
            }
            write!(out, "{}{}", t.duration, t.unit).unwrap();
        }
        out
    }
}

// Use the same checks for highlighting fields and blocking a visual edit.
pub enum Field<'a> {
    Optional,
    Step(&'a str),
    Participant,
    Connection,
    Category,
    Value,
    Section,
    Task,
    Date(&'a str),
    Duration,
}

impl Field<'_> {
    pub fn warning(&self, text: &str) -> Option<&'static str> {
        let empty = text.trim().is_empty();
        Some(match self {
            Self::Step(_) if empty => tr("Name the step.", "Gi trinnet et navn."),
            Self::Participant if empty => tr("Name the participant.", "Gi deltakeren et navn."),
            Self::Step(shape) if text.contains(';') || text.contains(closing(shape)) => tr(
                "Remove the closing bracket or semicolon.",
                "Fjern sluttparentesen eller semikolonet.",
            ),
            Self::Connection if text.contains([';', '|']) => tr(
                "Remove the semicolon or vertical bar.",
                "Fjern semikolonet eller den loddrette streken.",
            ),
            Self::Category if empty || text.contains('"') => tr(
                "Enter a category without double quotes.",
                "Skriv et kategorinavn uten doble anførselstegn.",
            ),
            Self::Value if Pie::value(text).is_none() => {
                tr("Enter a value above zero.", "Skriv en verdi over null.")
            }
            Self::Section if empty => tr(
                "Name the section or remove its heading with ×.",
                "Gi seksjonen et navn eller fjern overskriften med ×.",
            ),
            Self::Task if empty || text.contains(':') => tr(
                "Enter a task name without a colon.",
                "Skriv et oppgavenavn uten kolon.",
            ),
            Self::Date(pattern) if !mermaid::valid_gantt_date(pattern, text) => tr(
                "Enter a date in the format shown.",
                "Skriv en dato i formatet som vises.",
            ),
            Self::Duration if empty || !text.bytes().all(|b| b.is_ascii_digit()) => tr(
                "Enter a whole number of days or weeks.",
                "Skriv et helt antall dager eller uker.",
            ),
            _ => return None,
        })
    }
}

impl Model {
    pub fn read(body: &str) -> Option<Self> {
        // Leave comments, custom headers and unknown syntax in Source.
        if body.len() > 32768 {
            return None;
        }
        mermaid::cached(body).ok()?;
        let mut lines = body.lines().map(str::trim).filter(|l| !l.is_empty());
        let header = lines.next()?;
        let (kind, args) = header
            .split_once(char::is_whitespace)
            .unwrap_or((header, ""));
        let args = args.trim();
        let mut lines = lines.peekable();
        let routing = if matches!(kind, "graph" | "flowchart") {
            mermaid::Routing::read(&mut lines)
        } else {
            mermaid::Routing::default()
        };
        if lines.clone().any(|s| s.starts_with("%%")) {
            return None;
        }
        match kind {
            "graph" | "flowchart" => {
                let direction = if args.is_empty() {
                    "TD"
                } else {
                    args.trim_end_matches(';')
                };
                let mut graph = Graph {
                    direction: direction.into(),
                    routing,
                    ..Default::default()
                };
                for l in lines {
                    graph.flow(l)?
                }
                Some(Self::Flow(graph))
            }
            "sequenceDiagram" => {
                let mut graph = Graph::default();
                for l in lines {
                    graph.sequence(l)?
                }
                Some(Self::Sequence(graph))
            }
            "pie" => {
                let mut pie = Pie::default();
                let args = if let Some(title) = args.strip_prefix("showData") {
                    pie.values = true;
                    title.trim()
                } else {
                    args
                };
                if !args.is_empty() {
                    pie.title = args.strip_prefix("title ")?.trim().into()
                }
                for line in lines {
                    if let Some(title) = line.strip_prefix("title ") {
                        if !pie.title.is_empty() {
                            return None;
                        }
                        pie.title = title.trim().into()
                    } else {
                        let (name, tail) = line.strip_prefix('"')?.split_once('"')?;
                        pie.slices.push((
                            name.into(),
                            tail.trim_start().strip_prefix(':')?.trim().into(),
                        ))
                    }
                }
                Some(Self::Pie(pie))
            }
            "xychart" | "xychart-beta" => super::data::Data::read(body).map(Self::XY),
            "gantt" => {
                let mut plan = Plan::default();
                let mut section = String::new();
                for line in lines {
                    let (k, v) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
                    let field = match k {
                        "title" => &mut plan.title,
                        "axisFormat" => &mut plan.axis,
                        "dateFormat" => &mut plan.dates,
                        "section" => &mut section,
                        _ => {
                            plan.tasks
                                .push(Task::read(line, std::mem::take(&mut section))?);
                            continue;
                        }
                    };
                    if !field.is_empty() || v.trim().is_empty() {
                        return None;
                    }
                    *field = v.trim().into();
                }
                if !section.is_empty() {
                    return None;
                }
                plan.resolve_dependencies();
                Some(Self::Gantt(plan))
            }
            _ => None,
        }
    }

    pub fn write(&self) -> String {
        match self {
            Self::Flow(g) => g.write(true),
            Self::Sequence(g) => g.write(false),
            Self::Pie(p) => p.write(),
            Self::Gantt(g) => g.write(),
            Self::XY(data) => data.write(),
        }
    }

    pub fn error(&self, source: &str) -> Option<String> {
        let bad = match self {
            Self::XY(data) => {
                if let Some(error) = data.warning() {
                    return Some(error);
                }
                None
            }
            Self::Flow(g) => g
                .nodes
                .iter()
                .find_map(|n| Field::Step(&n.shape).warning(&n.name))
                .or_else(|| {
                    g.links
                        .iter()
                        .find_map(|l| Field::Connection.warning(&l.label))
                }),
            Self::Sequence(g) => g
                .nodes
                .iter()
                .find_map(|n| Field::Participant.warning(&n.name)),
            Self::Pie(p) => p.slices.iter().find_map(|(name, value)| {
                Field::Category
                    .warning(name)
                    .or_else(|| Field::Value.warning(value))
            }),
            Self::Gantt(g) => g.tasks.iter().enumerate().find_map(|(i, t)| {
                if t.after
                    .iter()
                    .any(|id| !g.tasks[..i].iter().any(|p| &p.id == id))
                {
                    return Some(tr(
                        "Move each task below the tasks it depends on.",
                        "Flytt hver oppgave under oppgavene den avhenger av.",
                    ));
                }
                let date = Field::Date(date_pattern(&g.dates));
                t.section
                    .as_deref()
                    .and_then(|s| Field::Section.warning(s))
                    .or_else(|| Field::Task.warning(&t.name))
                    .or_else(|| {
                        if t.after.is_empty() {
                            date.warning(&t.date)
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        if t.unit.is_empty() {
                            date.warning(&t.duration)
                        } else {
                            Field::Duration.warning(&t.duration)
                        }
                    })
            }),
        };
        if let Some(s) = bad {
            return Some(s.into());
        }
        if let Err(e) = mermaid::cached(source) {
            return Some(tr_format!(
                "Line {} · {}",
                "Linje {} · {}",
                e.line + 1,
                e.message
            ));
        }
        // A label must never silently turn into extra Mermaid statements.
        if Self::read(source).is_none_or(|model| model.write() != source) {
            return Some(
                tr(
                    "Check labels for reserved characters or extra spaces.",
                    "Se etter reserverte tegn eller ekstra mellomrom i feltene.",
                )
                .into(),
            );
        }
        None
    }
}
