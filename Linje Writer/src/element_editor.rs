// All editors work on a private draft. Only a confirmed change touches Markdown.
use crate::locale::{pick as tr, tr_format};
use crate::{
    chrome, dialog,
    document::Settings,
    markdown::{self, Block, EditTarget, Element},
    paper,
    table_editor::TableEditor,
    writing::{self, Insertion},
};
use eframe::egui::{
    self, Id, Key, RichText, TextEdit, Ui,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use std::ops::Range;

mod diagram;
mod formula;
mod image;
pub mod note;
pub mod simple;
mod structure;
#[cfg(test)]
mod test_window;

pub enum Editor {
    Image(Box<image::Draft>),
    Note(Box<note::Draft>),
    Structure(Box<structure::Draft>),
    Table(Box<TableEditor>, Option<Box<Draft>>),
    Graphic(Draft),
    Simple(Box<simple::Draft>),
}
pub struct Change {
    pub notes: Option<(crate::document::NoteSettings, usize)>,
    pub title: Option<(u32, crate::document::TitlePage)>,
    range: Option<Range<usize>>,
    source: String,
    block: bool,
}
impl Change {
    pub fn changes_text(&self, text: &str) -> bool {
        self.range
            .as_ref()
            .is_none_or(|r| text.get(r.clone()) != Some(&self.source))
    }
    pub fn apply(self, text: &mut String, before: CCursorRange) -> CCursorRange {
        if let Some(range) = self.range {
            let at = text[..range.start].chars().count();
            if range.is_empty() && self.block {
                return writing::insert_element(text, writing::cursors(at..at), &self.source, true);
            }
            text.replace_range(range, &self.source);
            // Keep the pencil on the element when a block starts on a new line.
            let padding = usize::from(self.block && self.source.starts_with('\n'));
            CCursorRange::one(CCursor::new(at + padding))
        } else {
            writing::insert_element(text, before, &self.source, self.block)
        }
    }
}
impl Editor {
    pub fn open(
        kind: Element,
        template: Option<Insertion>,
        document: &crate::document::Document,
        blocks: &[Block],
        caret: usize,
        target: Option<&EditTarget>,
    ) -> Result<Self, &'static str> {
        let source = &document.text;
        if matches!(kind, Element::TitlePage | Element::Contents) {
            let draft =
                structure::Draft::new(kind, document, blocks, target.filter(|t| t.kind == kind))?;
            return Ok(Self::Structure(Box::new(draft)));
        }
        if kind == Element::Image {
            let range = target.filter(|t| t.kind == kind).map(|t| t.bytes.clone());
            return image::Draft::new(document, caret, range).map(|d| Self::Image(Box::new(d)));
        }
        if kind == Element::Table {
            return Ok(Self::Table(
                Box::new(TableEditor::new(markdown::table_at(source, blocks, caret)?)),
                None,
            ));
        }
        if kind == Element::Diagram && target.is_some_and(|t| t.kind == Element::Table) {
            let table = markdown::table_at(source, blocks, caret)?
                .ok_or_else(|| tr("Select the table again.", "Velg tabellen på nytt."))?;
            let table = Box::new(TableEditor::new(Some(table)));
            let draft = diagram::from_table(&table, false)?;
            return Ok(Self::Table(table, Some(Box::new(draft))));
        }
        let equation = matches!(kind, Element::InlineMath | Element::DisplayMath);
        if let Some(target) = target.filter(|t| {
            t.kind == kind
                || (equation && matches!(t.kind, Element::InlineMath | Element::DisplayMath))
        }) {
            let range = target.bytes.clone();
            let raw = &source[range.clone()];
            let mut draft = Draft::new(target.kind, raw, Some(range), None)?;
            if let Some(tools) = &mut draft.formula {
                let start = target.start() + draft.prefix.chars().count();
                if let Some(pos) = caret.checked_sub(start)
                    && pos > 0
                    && let Some((byte, _)) = draft.body.char_indices().nth(pos)
                {
                    tools.focus_bytes(&draft.body, byte..byte);
                }
            }
            if target.kind == Element::Diagram {
                diagram::bind_table(&mut draft, source, blocks, target.bytes.start);
            }
            return Ok(Self::Graphic(draft));
        }
        if equation && template.is_none() {
            let raw = if kind == Element::InlineMath {
                "$$"
            } else {
                "$$$$"
            };
            return Ok(Self::Graphic(Draft::new(kind, raw, None, None)?));
        }
        let (before, example, after) = match template {
            Some(Insertion::Inline(a, b, c) | Insertion::Block(a, b, c)) => (a, b, c),
            _ => {
                return Err(tr(
                    "The selection has changed. Select the element again.",
                    "Utvalget er endret. Velg elementet på nytt.",
                ));
            }
        };
        let raw = format!("{before}{example}{after}");
        Ok(Self::Graphic(Draft::new(
            kind,
            &raw,
            None,
            Some(before.len()..before.len() + example.len()),
        )?))
    }

    pub fn show(&mut self, ctx: &egui::Context, settings: &Settings) -> Option<bool> {
        match self {
            Self::Simple(d) => d.show(ctx),
            Self::Image(d) => d.show(ctx, settings),
            Self::Note(d) => d.show(ctx),
            Self::Structure(d) => d.show(ctx, settings),
            Self::Table(t, chart) => {
                if let Some(draft) = chart {
                    let result = draft.show(ctx, settings);
                    if result == Some(false) && draft.diagram.as_ref()?.return_to_table() {
                        *chart = None;
                        ctx.memory_mut(|m| m.stop_text_input());
                        ctx.request_repaint();
                        return None;
                    }
                    return result;
                }
                let result = t.show(ctx);
                if std::mem::take(&mut t.chart_requested) && result.is_none() {
                    match diagram::from_table(t, true) {
                        Ok(draft) => {
                            *chart = Some(Box::new(draft));
                            ctx.memory_mut(|m| m.stop_text_input());
                        }
                        Err(message) => t.report(message),
                    }
                    ctx.request_repaint();
                }
                result
            }
            Self::Graphic(d) => d.show(ctx, settings),
        }
    }
    pub fn finish(self, text: &str) -> Option<Change> {
        let change = match self {
            Self::Simple(d) => return d.finish(text),
            Self::Image(d) => return d.finish(text),
            Self::Note(d) => return d.finish(text),
            Self::Structure(d) => return d.finish(text),
            Self::Table(t, Some(draft)) => {
                if !t.matches(text) || !draft.can_apply_chart() {
                    return None;
                }
                let replace = draft.diagram.as_ref()?.replace_table()?;
                let mut source = draft.markdown();
                let range = t.range.clone();
                if !replace {
                    let table = if !t.changed() {
                        text.get(range.clone()?)?.to_owned()
                    } else {
                        t.markdown()
                    };
                    let nl = if table.contains("\r\n") { "\r\n" } else { "\n" };
                    source = format!("{table}{nl}{nl}{source}");
                }
                Change {
                    title: None,
                    notes: None,
                    range,
                    source,
                    block: true,
                }
            }
            Self::Table(t, None) => {
                if !t.changed() {
                    return None;
                }
                Change {
                    title: None,
                    notes: None,
                    source: t.markdown(),
                    range: t.range,
                    block: true,
                }
            }
            Self::Graphic(d) if !d.can_apply_chart() => return None,
            Self::Graphic(d) => {
                let mut source = d.markdown();
                let mut range = d.range;
                if let Some(r) = &mut range
                    && d.kind != Element::Diagram
                {
                    formula::place(text, r, &mut source)?;
                }
                Change {
                    title: None,
                    notes: None,
                    source,
                    range,
                    block: d.kind != Element::InlineMath,
                }
            }
        };
        if let Some(range) = &change.range
            && text.get(range.clone())? == change.source
        {
            return None;
        }
        Some(change)
    }
}

pub struct Draft {
    kind: Element,
    range: Option<Range<usize>>,
    prefix: String,
    body: String,
    suffix: String,
    initial: Option<Range<usize>>,
    formula: Option<Box<formula::Tools>>,
    diagram: Option<Box<diagram::Tools>>,
    preview: Option<Result<egui::TextureHandle, String>>,
}

fn continuation(body: &str) -> Option<(&'static str, String, &'static str)> {
    use crate::mermaid::{self, Kind, xy};
    let scene = mermaid::cached(body).ok()?;
    let ids = &scene.identifiers;
    Some(match scene.kind {
        Kind::XY => {
            let chart = xy::Chart::read(body)?;
            if chart.series.len() >= xy::MAX_SERIES {
                return None;
            }
            let title = tr("Series", "Serie");
            let values = chart.series.first()?.values.join(", ");
            (
                tr("Add line", "Legg til linje"),
                format!("\n    line \"{title}\" [{values}]"),
                title,
            )
        }
        Kind::Pie => (
            tr("Add slice", "Legg til sektor"),
            tr("\n\"Category\": 1", "\n\"Kategori\": 1").into(),
            tr("Category", "Kategori"),
        ),
        Kind::Gantt => (
            tr("Add task", "Legg til oppgave"),
            tr("\nTask :1d", "\nOppgave :1d").into(),
            tr("Task", "Oppgave"),
        ),
        Kind::Sequence => {
            let from = &ids[0];
            let to = ids.get(1).unwrap_or(from);
            (
                tr("Add message", "Legg til melding"),
                tr_format!("\n{from}->>{to}: Message", "\n{from}->>{to}: Melding"),
                tr("Message", "Melding"),
            )
        }
        Kind::Flow => {
            let from = ids
                .last()
                .expect("a parsed flowchart has at least one node");
            let mut n = 1;
            while ids.contains(&format!("N{n}")) {
                n += 1
            }
            (
                tr("Add step", "Legg til trinn"),
                tr_format!("\n{from} --> N{n}[Step]", "\n{from} --> N{n}[Trinn]"),
                tr("Step", "Trinn"),
            )
        }
    })
}

impl Draft {
    fn new(
        kind: Element,
        raw: &str,
        range: Option<Range<usize>>,
        example: Option<Range<usize>>,
    ) -> Result<Self, &'static str> {
        let invalid = tr(
            "This structure needs to be edited directly in Markdown.",
            "Denne strukturen må redigeres direkte i Markdown.",
        );
        let (start, end) = match kind {
            Element::Diagram => {
                let first = raw.find('\n').ok_or(invalid)? + 1;
                let last = raw.rfind('\n').ok_or(invalid)?;
                if last < first {
                    return Err(invalid);
                }
                (first, last)
            }
            Element::DisplayMath => (2, raw.len().saturating_sub(2)),
            Element::InlineMath => (1, raw.len().saturating_sub(1)),
            Element::Code
            | Element::Link
            | Element::Callout
            | Element::Table
            | Element::Contents
            | Element::TitlePage
            | Element::Image => {
                return Err(invalid);
            }
        };
        let inner = raw.get(start..end).ok_or(invalid)?;
        let body = inner.trim();
        if body.is_empty() && (range.is_some() || kind == Element::Diagram) {
            return Err(invalid);
        }
        let start = start + inner.len() - inner.trim_start().len();
        let end = start + body.len();
        let initial = if let Some(sample) = example {
            raw.get(start..sample.start).ok_or(invalid)?.chars().count()
                ..raw.get(start..sample.end).ok_or(invalid)?.chars().count()
        } else {
            0..0
        };
        Ok(Self {
            kind,
            range,
            prefix: raw[..start].into(),
            suffix: raw[end..].into(),
            body: body.into(),
            diagram: (kind == Element::Diagram).then(|| Box::new(diagram::Tools::new(body))),
            formula: (kind != Element::Diagram)
                .then(|| Box::new(formula::Tools::new(body, initial.clone(), kind))),
            initial: Some(initial),
            preview: None,
        })
    }
    fn can_apply_chart(&self) -> bool {
        self.diagram
            .as_ref()
            .is_none_or(|tools| tools.can_apply_chart(&self.body))
    }
    fn markdown(&self) -> String {
        // Keep the original delimiters so switching back before Update
        // also restores the author's spacing and line breaks.
        match self.kind {
            Element::DisplayMath if !self.prefix.starts_with("$$") => {
                // At the start of a line, e.g. >0 looks like a new Markdown
                // block to the display scanner. Keep its delimiters alongside.
                if self.body.trim_start().starts_with(['#', '>', '~', '`'])
                    && !self.body.contains('\n')
                {
                    return format!("$${}$$", self.body);
                }
                return format!("$$\n{}\n$$", self.body);
            }
            Element::InlineMath if self.prefix.starts_with("$$") || self.body.contains('\n') => {
                // Inline math must fit on one physical Markdown line.
                let body = self
                    .body
                    .trim()
                    .replace("\r\n", " ")
                    .replace(['\r', '\n'], " ");
                return format!("${body}$");
            }
            _ => {}
        }
        let linked = self
            .diagram
            .as_ref()
            .and_then(|tools| tools.linked_source());
        let body = linked.as_deref().unwrap_or(&self.body);
        format!("{}{body}{}", self.prefix, self.suffix)
    }
    fn render(&self, settings: &Settings) -> Result<egui::ColorImage, String> {
        let diagram = self.kind == Element::Diagram;
        if diagram
            && self
                .body
                .lines()
                .any(|s| s.trim_start().starts_with("```") || s.trim_start().starts_with("~~~"))
        {
            return Err(tr(
                "Enter only the Mermaid content. Linje Writer adds the code fences.",
                "Skriv bare Mermaid-innholdet. Linje Writer legger til kodegjerdet.",
            )
            .into());
        }
        let source = if diagram {
            self.body.clone()
        } else {
            self.markdown()
        };
        paper::editor_preview(settings, self.kind, &source)
    }
    fn diagram_tools(&mut self, ui: &mut Ui, id: Id) {
        let Some((name, sample, placeholder)) = continuation(&self.body) else {
            return;
        };
        if ui.button(name).on_hover_text(sample.trim()).clicked() {
            writing::edit_with_undo(ui.ctx(), id, &mut self.body, |body, _| {
                let i = sample.rfind(placeholder).unwrap();
                let at = body.chars().count() + sample[..i].chars().count();
                body.push_str(&sample);
                writing::cursors(at..at + placeholder.chars().count())
            });
            self.preview = None;
            ui.memory_mut(|m| m.request_focus(id));
        }
    }
    fn show(&mut self, ctx: &egui::Context, settings: &Settings) -> Option<bool> {
        if let Some(mut tools) = self.formula.take() {
            let done = tools.show(ctx, self, settings);
            self.formula = Some(tools);
            return done;
        }
        let mut tools = self
            .diagram
            .take()
            .expect("graphic draft has a diagram or formula");
        let done = tools.show(ctx, self, settings);
        self.diagram = Some(tools);
        done
    }
    fn actions(&self, ui: &mut Ui, hint: &str, error: bool) -> Option<bool> {
        let label = match (self.kind == Element::Diagram, self.range.is_some()) {
            (true, true) => tr("Update Diagram", "Oppdater diagram"),
            (true, false) => tr("Insert Diagram", "Sett inn diagram"),
            (false, true) => tr("Update Formula", "Oppdater formel"),
            (false, false) => tr("Insert Formula", "Sett inn formel"),
        };
        let valid = matches!(self.preview, Some(Ok(_)));
        crate::dialog::editor_actions_with_status(ui, label, valid, hint, error)
    }
    fn source(&mut self, ui: &mut Ui, h: f32, id: Id) {
        let ctx = ui.ctx().clone();
        let frame = egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .stroke(ui.visuals().window_stroke)
            .corner_radius(4)
            .inner_margin(9);
        frame.show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("draft-text")
                .auto_shrink([false, false])
                .max_height(h - 20.)
                .show(ui, |ui| {
                    // A new floating window gets a hidden sizing pass. Request
                    // focus on the first interactive frame so typing replaces the sample.
                    if !ui.is_sizing_pass()
                        && let Some(initial) = self.initial.take()
                    {
                        let mut state = TextEditState::default();
                        writing::set_selection(&mut state, initial);
                        state.store(&ctx, id);
                        ctx.memory_mut(|m| m.request_focus(id));
                    }
                    let input = TextEdit::multiline(&mut self.body)
                        .id(id)
                        .frame(egui::Frame::NONE)
                        .font(chrome::theme(ui).source_font(14.))
                        .desired_width(f32::INFINITY)
                        .desired_rows(1)
                        .min_size(vec2(0., h - 20.));
                    if ui.add(input).changed() {
                        self.preview = None;
                    }
                });
        });
    }
    fn show_preview(
        &mut self,
        ui: &mut Ui,
        h: f32,
        settings: &Settings,
        fallback: Option<&egui::TextureHandle>,
    ) {
        if self.preview.is_none() {
            self.preview = Some(self.render(settings).map(|image| {
                ui.ctx()
                    .load_texture("draft-preview", image, egui::TextureOptions::LINEAR)
            }));
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4, egui::Color32::WHITE);
        ui.painter().rect_stroke(
            rect,
            4,
            ui.visuals().window_stroke,
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink(12.);
        // A fallback is only for painting. Actions always check the current draft.
        if let Some(texture) = self
            .preview
            .as_ref()
            .and_then(|p| p.as_ref().ok())
            .or(fallback)
        {
            let original = texture.resolution_vec2();
            let scale = (inner.width() / original.x)
                .min(inner.height() / original.y)
                .min(0.56);
            ui.put(inner, egui::Image::new((texture.id(), original * scale)));
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                tr("Preview unavailable", "Ingen forhåndsvisning"),
                egui::FontId::proportional(13.),
                chrome::color("muted", false),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_targets_and_updates() {
        let text = "🌿 `$code$`  $x+1$\n\n$$\n\\sqrt{x}\n$$\n\n~~~mermaid\nflowchart TD\nA --> B\n~~~\n\nA|B\n---|---\n1|2\n\n```text\n```mermaid\nA|B\n---|---\n```\n";
        let blocks = markdown::parse(text, None);
        let targets = markdown::editor_targets(text, &blocks);
        let pieces = targets
            .iter()
            .map(|t| &text[t.bytes.clone()])
            .collect::<Vec<_>>();
        assert_eq!(
            pieces,
            [
                "$x+1$",
                "$$\n\\sqrt{x}\n$$",
                "~~~mermaid\nflowchart TD\nA --> B\n~~~",
                "A|B\n---|---\n1|2",
                "```text\n```mermaid\nA|B\n---|---\n```"
            ]
        );
        for target in &targets {
            let caret = text[..target.bytes.start].chars().count();
            assert!(target.contains(caret));
            assert!(target.contains(caret + text[target.bytes.clone()].chars().count()));
            assert!(!target.contains(caret - 1));
            if target.kind == Element::Code {
                let draft = simple::Draft::new(
                    target.kind,
                    text,
                    writing::cursors(caret..caret),
                    Some(target),
                    (0, 0),
                )
                .unwrap();
                assert!(draft.finish(text).is_none());
                continue;
            }
            let editor = Editor::open(
                target.kind,
                None,
                &crate::document::Document::from_markdown(text),
                &blocks,
                caret,
                Some(target),
            )
            .unwrap();
            assert!(editor.finish(text).is_none());
            if target.kind == Element::Table {
                continue;
            }
            let mut editor = Editor::open(
                target.kind,
                None,
                &crate::document::Document::from_markdown(text),
                &blocks,
                caret,
                Some(target),
            )
            .unwrap();
            let Editor::Graphic(d) = &mut editor else {
                panic!()
            };
            let image = d.render(&Settings::default()).unwrap();
            assert_eq!(image.pixels()[0], egui::Color32::WHITE);
            assert!(image.pixels().iter().any(|p| *p != image.pixels()[0]));
            d.body = d.body.replace("x", "y").replace("A --> B", "A --> C");
            let mut updated = text.to_owned();
            editor
                .finish(text)
                .unwrap()
                .apply(&mut updated, writing::cursors(0..0));
            assert_eq!(
                updated,
                text.replacen(
                    &text[target.bytes.clone()],
                    &text[target.bytes.clone()]
                        .replace("x", "y")
                        .replace("A --> B", "A --> C"),
                    1
                )
            );
        }
    }
    #[test]
    fn templates_focus_the_placeholder_and_extend_existing_diagrams() {
        let ctx = egui::Context::default();
        let settings = Settings::default();
        let mut editor = Editor::open(
            Element::InlineMath,
            Some(Insertion::Inline(r"$\frac{", "a", "}{b}$")),
            &crate::document::Document::default(),
            &[],
            0,
            None,
        )
        .unwrap();
        for events in [vec![], vec![], vec![egui::Event::Text("12".into())]] {
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |root| {
                    let ctx = &root.ctx().clone();
                    editor.show(ctx, &settings);
                },
            );
        }
        let Editor::Graphic(draft) = &mut editor else {
            panic!()
        };
        assert_eq!(draft.body, r"\frac{12}{b}");
        assert!(draft.render(&settings).is_ok());
        let mut text = "Ø ".to_owned();
        editor
            .finish(&text)
            .unwrap()
            .apply(&mut text, writing::cursors(2..2));
        assert_eq!(text, r"Ø $\frac{12}{b}$");
        for (source, expected) in [
            ("flowchart LR\nN1[Here] --> next[Next]", "next --> N2[Step]"),
            (
                "sequenceDiagram\nparticipant Person as Anna\nPerson->>Service: Hello",
                "Person->>Service: Message",
            ),
            ("gantt\nJob :2026-12-01, 3d", "Task :1d"),
            (
                "xychart\ny-axis 10 --> 30\nbar [12, 18]",
                "line \"Series\" [12, 18]",
            ),
            ("pie title Example\n\"One\": 3", "\"Category\": 1"),
        ] {
            let (_, part, _) = continuation(source).unwrap();
            assert_eq!(part.trim(), expected);
            assert!(crate::mermaid::cached(&format!("{source}{part}")).is_ok());
        }
    }

    #[test]
    fn window_moves_resizes_and_preserves_draft() {
        use egui::{Event, PointerButton, Pos2, Rect};
        let ctx = egui::Context::default();
        chrome::install(&ctx, false);
        crate::fonts::install_fonts(&ctx);
        let mut editor = TableEditor::new(None);
        let mut frame = |events| {
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 960.))),
                    ..Default::default()
                },
                |root| {
                    let ctx = &root.ctx().clone();
                    editor.show(ctx);
                },
            );
            ctx.memory(|m| m.area_rect(Id::unique("Table Editor")).unwrap())
        };
        frame(vec![]);
        let first = frame(vec![Event::Paste("Saved draft".into())]);
        let mut drag = |p: Pos2, q: Pos2| {
            let button = |pos, pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Default::default(),
            };
            frame(vec![Event::PointerMoved(p)]);
            frame(vec![button(p, true)]);
            frame(vec![Event::PointerMoved(q)]);
            frame(vec![button(q, false)]);
            frame(vec![])
        };
        let title = first.center_top() + vec2(0., 22.);
        let moved = drag(title, title + vec2(90., 50.));
        assert!(
            moved.left() > first.left() + 70. && moved.top() > first.top() + 30.,
            "{first:?} -> {moved:?}"
        );
        let corner = moved.right_bottom() - vec2(4., 4.);
        let resized = drag(corner, corner - vec2(130., 100.));
        assert!(
            resized.width() < moved.width() - 105. && resized.height() < moved.height() - 70.,
            "{moved:?} -> {resized:?}"
        );
        assert!(editor.markdown().contains("Saved draft"));
    }
}
