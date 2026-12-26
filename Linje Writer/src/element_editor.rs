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
    self, Id, Key, Layout, RichText, TextEdit, Ui,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use std::ops::Range;

pub mod note;
mod structure;

pub enum Editor {
    Note(Box<note::Draft>),
    Structure(Box<structure::Draft>),
    Table(Box<TableEditor>),
    Graphic(Draft),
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
            text.replace_range(range, &self.source);
            CCursorRange::one(CCursor::new(at))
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
        if kind == Element::Table {
            return Ok(Self::Table(Box::new(TableEditor::new(markdown::table_at(
                source, blocks, caret,
            )?))));
        }
        let equation = matches!(kind, Element::InlineMath | Element::DisplayMath);
        if let Some(target) = target.filter(|t| {
            t.kind == kind
                || (equation && matches!(t.kind, Element::InlineMath | Element::DisplayMath))
        }) {
            let range = target.bytes.clone();
            let raw = &source[range.clone()];
            return Ok(Self::Graphic(Draft::new(
                target.kind,
                raw,
                Some(range),
                None,
            )?));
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
            Self::Note(d) => d.show(ctx),
            Self::Structure(d) => d.show(ctx, settings),
            Self::Table(t) => t.show(ctx),
            Self::Graphic(d) => d.show(ctx, settings),
        }
    }
    pub fn finish(self, text: &str) -> Option<Change> {
        let change = match self {
            Self::Note(d) => return d.finish(text),
            Self::Structure(d) => return d.finish(text),
            Self::Table(t) => {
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
            Self::Graphic(d) => Change {
                title: None,
                notes: None,
                source: d.markdown(),
                range: d.range,
                block: d.kind != Element::InlineMath,
            },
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
    preview: Option<Result<egui::TextureHandle, String>>,
}

fn continuation(scene: &crate::mermaid::Scene) -> (&'static str, String, &'static str) {
    use crate::mermaid::Kind;
    let ids = &scene.identifiers;
    match scene.kind {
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
    }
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
            Element::Table | Element::Contents | Element::TitlePage => return Err(invalid),
        };
        let inner = raw.get(start..end).ok_or(invalid)?;
        let body = inner.trim();
        if body.is_empty() {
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
            initial: Some(initial),
            preview: None,
        })
    }
    fn markdown(&self) -> String {
        format!("{}{}{}", self.prefix, self.body, self.suffix)
    }
    fn render(&self, settings: &Settings, dark: bool) -> Result<egui::ColorImage, String> {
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
        paper::editor_preview(settings, dark, self.kind, &source)
    }
    fn insert_part(&mut self, ctx: &egui::Context, id: Id, part: &str, placeholder: &str) {
        let diagram = self.kind == Element::Diagram;
        writing::edit_with_undo(ctx, id, &mut self.body, |body, before| {
            let [a, b] = before.sorted_cursors();
            let byte = |i| body.char_indices().nth(i).map_or(body.len(), |(at, _)| at);
            let (range, offset) = if diagram {
                (body.len()..body.len(), body.chars().count())
            } else {
                (byte(a.index.0)..byte(b.index.0), a.index.0)
            };
            let i = part.rfind(placeholder).unwrap();
            let at = offset + part[..i].chars().count();
            let selected = if range.is_empty() {
                placeholder
            } else {
                &body[range.clone()]
            };
            let end = at + selected.chars().count();
            let addition = format!(
                "{}{}{}",
                &part[..i],
                selected,
                &part[i + placeholder.len()..]
            );
            body.replace_range(range, &addition);
            writing::cursors(at..end)
        });
        self.preview = None;
        ctx.memory_mut(|m| m.request_focus(id));
    }
    fn tools(&mut self, ui: &mut Ui, id: Id) {
        if self.kind != Element::Diagram {
            for (name, sample, placeholder) in [
                (tr("Fraction", "Brøk"), r"\frac{a}{b}", "a"),
                (tr("Root", "Rot"), r"\sqrt{x}", "x"),
                (tr("Power", "Potens"), "x^{2}", "x"),
                (tr("Index", "Indeks"), "x_{1}", "x"),
                ("Sum", r"\sum_{i=1}^{n} x_i", "x_i"),
                ("Integral", r"\int_{a}^{b} f(x)\,dx", "f(x)"),
            ] {
                if ui
                    .button(name)
                    .on_hover_text(tr_format!("Insert {sample}", "Sett inn {sample}"))
                    .clicked()
                {
                    self.insert_part(ui.ctx(), id, sample, placeholder);
                }
            }
            return;
        }
        let Ok(scene) = crate::mermaid::cached(&self.body) else {
            return;
        };
        let (name, sample, placeholder) = continuation(&scene);
        if ui.button(name).on_hover_text(sample.trim()).clicked() {
            self.insert_part(ui.ctx(), id, &sample, placeholder)
        }
    }
    fn show(&mut self, ctx: &egui::Context, settings: &Settings) -> Option<bool> {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            return Some(false);
        }
        let diagram = self.kind == Element::Diagram;
        let (title, detail) = match self.kind {
            Element::Diagram => (tr("Diagram Editor", "Diagramredigering"), "Mermaid"),
            Element::DisplayMath => (
                tr("Equation Editor", "Formelredigering"),
                tr("Display equation", "Frittstående formel"),
            ),
            _ => (
                tr("Equation Editor", "Formelredigering"),
                tr("Inline mathematics", "Formel i tekst"),
            ),
        };
        let id = Id::unique(title).with("source");
        let mut done = None;
        dialog::editor(
            ctx,
            title,
            if diagram {
                vec2(850., 446.)
            } else {
                vec2(660., 336.)
            },
            |ui| {
                dialog::editor_title(ui, title, detail);
                let dark = ui.visuals().dark_mode;
                ui.horizontal(|ui| {
                    ui.set_min_height(ui.spacing().interact_size.y);
                    self.tools(ui, id);
                    if diagram {
                        ui.label(
                            RichText::new(tr(
                                "Edit the Mermaid source to update the preview.",
                                "Rediger Mermaid-koden for å oppdatere forhåndsvisningen.",
                            ))
                            .color(crate::secondary_ink(ui))
                            .size(12.),
                        );
                    }
                });
                ui.add_space(4.);
                let height = (ui.available_height() - ui.spacing().interact_size.y - 26.).max(112.);
                if diagram {
                    ui.columns(2, |columns| {
                        self.source(&mut columns[0], height, id);
                        self.show_preview(&mut columns[1], height, settings, dark);
                    });
                } else {
                    let input_height = (height * 0.36).max(62.);
                    self.source(ui, input_height, id);
                    self.show_preview(
                        ui,
                        height - input_height - ui.spacing().item_spacing.y,
                        settings,
                        dark,
                    );
                }
                ui.add_space(6.);
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let action = if self.range.is_some() {
                        tr("Update", "Oppdater")
                    } else {
                        tr("Insert", "Sett inn")
                    };
                    let noun = if diagram {
                        "Diagram"
                    } else {
                        tr("Equation", "Formel")
                    };
                    let valid = matches!(self.preview, Some(Ok(_)));
                    if ui
                        .add_enabled(valid, chrome::primary(&format!("{action} {noun}")))
                        .clicked()
                    {
                        done = Some(true)
                    }
                    if ui.button(tr("Cancel", "Avbryt")).clicked() {
                        done = Some(false)
                    }
                    let hint = if diagram {
                        tr(
                            "Linje Writer adds the Mermaid code fences.",
                            "Linje Writer legger til kodegjerdet rundt Mermaid-koden.",
                        )
                    } else {
                        tr(
                            "Select text to wrap it. Linje Writer adds the dollar signs.",
                            "Merk tekst for å omslutte den. Linje Writer legger til dollartegnene.",
                        )
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(hint)
                                .size(12.)
                                .color(crate::secondary_ink(ui)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(hint);
                });
            },
        );
        done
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
                        .font(egui::FontId::monospace(14.))
                        .desired_width(f32::INFINITY)
                        .desired_rows(1)
                        .min_size(vec2(0., h - 20.));
                    if ui.add(input).changed() {
                        self.preview = None;
                    }
                });
        });
    }
    fn show_preview(&mut self, ui: &mut Ui, h: f32, settings: &Settings, dark: bool) {
        if self.preview.is_none() {
            self.preview = Some(self.render(settings, dark).map(|image| {
                ui.ctx()
                    .load_texture("draft-preview", image, egui::TextureOptions::LINEAR)
            }));
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 4, paper::paper_color(settings, dark));
        ui.painter().rect_stroke(
            rect,
            4,
            ui.visuals().window_stroke,
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink(12.);
        match self.preview.as_ref().unwrap() {
            Ok(texture) => {
                let original = texture.resolution_vec2();
                let scale = (inner.width() / original.x)
                    .min(inner.height() / original.y)
                    .min(0.56);
                ui.put(inner, egui::Image::new((texture.id(), original * scale)));
            }
            Err(message) => {
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                    ui.set_clip_rect(inner);
                    ui.label(RichText::new(tr("Check the source", "Kontroller koden")).strong());
                    ui.label(message);
                });
            }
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
                "A|B\n---|---\n1|2"
            ]
        );
        for target in &targets {
            let caret = text[..target.bytes.start].chars().count();
            assert!(target.contains(caret));
            assert!(target.contains(caret + text[target.bytes.clone()].chars().count()));
            assert!(!target.contains(caret - 1));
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
            for dark in [true, false] {
                let image = d.render(&Settings::default(), dark).unwrap();
                assert!(image.pixels().iter().any(|p| *p != image.pixels()[0]));
            }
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
        assert!(draft.render(&settings, false).is_ok());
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
            ("pie title Example\n\"One\": 3", "\"Category\": 1"),
        ] {
            let scene = crate::mermaid::cached(source).unwrap();
            let (_, part, _) = continuation(&scene);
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
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1300., 850.))),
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
