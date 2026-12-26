use crate::document::NotePlacement;
use crate::locale::pick as tr;
use crate::markdown::Element;
use crate::writing::Insertion::{self, Block, Inline};
use ark_desktop::sidebar::{self, Icon, Mark};
pub use ark_desktop::toolbar::*;
use eframe::egui;

#[derive(Clone, Copy)]
pub enum InsertAction {
    Editor(Element, Option<Insertion>),
    Markdown(Insertion),
    Link,
    LocalImage { copy: bool },
    Note(NotePlacement),
    NoteSettings,
    List(bool),
}

const PAGE_BREAK: Insertion = Block("<!-- linje:pagebreak -->\n\n", "", "");
fn math() -> [(&'static str, Insertion); 9] {
    [
        (
            tr("Inline mathematics", "Formel i tekst"),
            Inline("$", "x", "$"),
        ),
        (
            tr("Display equation", "Frittstående formel"),
            Block("$$\n", "x", "\n$$"),
        ),
        (tr("Fraction", "Brøk"), Inline(r"$\frac{", "a", "}{b}$")),
        (
            tr("Square root", "Kvadratrot"),
            Inline(r"$\sqrt{", "x", "}$"),
        ),
        (tr("Superscript", "Hevet skrift"), Inline("$", "x", "^{2}$")),
        (tr("Subscript", "Senket skrift"), Inline("$", "x", "_{1}$")),
        (
            tr("Summation", "Summering"),
            Inline(r"$\sum_{i=1}^{n} ", "x_i", "$"),
        ),
        ("Integral", Inline(r"$\int_{a}^{b} ", "f(x)", r"\,dx$")),
        (
            tr("Matrix", "Matrise"),
            Block(
                "$$\n\\begin{pmatrix}",
                "a",
                " & b \\\\ c & d\\end{pmatrix}\n$$",
            ),
        ),
    ]
}

fn diagrams() -> [(&'static str, Insertion); 4] {
    [
        (
            tr("Flowchart", "Flytskjema"),
            Block(
                "```mermaid\nflowchart TD\nA[",
                "Start",
                tr("] --> B[Done]\n```", "] --> B[Ferdig]\n```"),
            ),
        ),
        (
            tr("Sequence diagram", "Sekvensdiagram"),
            Block(
                "```mermaid\nsequenceDiagram\nA->>B: ",
                tr("Hello", "Hei"),
                tr("\nB-->>A: Reply\n```", "\nB-->>A: Svar\n```"),
            ),
        ),
        (
            tr("Pie chart", "Sektordiagram"),
            Block(
                "```mermaid\npie showData title ",
                tr("Resources", "Ressurser"),
                tr(
                    "\n\"One\": 3\n\"Two\": 2\n```",
                    "\n\"Én\": 3\n\"To\": 2\n```",
                ),
            ),
        ),
        (
            tr("Gantt chart", "Gantt-diagram"),
            Block(
                tr(
                    "```mermaid\ngantt\ndateFormat YYYY-MM-DD\naxisFormat %d.%m\nsection Work\n",
                    "```mermaid\ngantt\ndateFormat YYYY-MM-DD\naxisFormat %d.%m\nsection Arbeid\n",
                ),
                tr("First task", "Første oppgave"),
                tr(
                    " :done, draft, 2026-01-05, 3d\nReview :active, review, after draft, 1w\nPublish :crit, milestone, after review, 0d\n```",
                    " :done, draft, 2026-01-05, 3d\nGjennomgang :active, review, after draft, 1w\nPublisering :crit, milestone, after review, 0d\n```",
                ),
            ),
        ),
    ]
}

fn callouts() -> [(&'static str, Insertion); 5] {
    [
        (
            tr("Note", "Merknad"),
            Block("> [!NOTE]\n> ", tr("Note text", "Merknad"), ""),
        ),
        (
            tr("Tip", "Tips"),
            Block("> [!TIP]\n> ", tr("Tip text", "Tips"), ""),
        ),
        (
            tr("Important", "Viktig"),
            Block("> [!IMPORTANT]\n> ", tr("Important text", "Viktig"), ""),
        ),
        (
            tr("Warning", "Advarsel"),
            Block("> [!WARNING]\n> ", tr("Warning text", "Advarsel"), ""),
        ),
        (
            tr("Caution", "Forsiktig"),
            Block("> [!CAUTION]\n> ", tr("Caution text", "Forsiktig"), ""),
        ),
    ]
}

pub fn insert_panel(
    root: &mut eframe::egui::Ui,
    active: Option<Element>,
    default_note: NotePlacement,
) -> Option<InsertAction> {
    sidebar::editor_rail(root, "markdown-tools")
        .show(root, |ui| {
            let mut choice = None;
            let tools = [
                (
                    Icon::Footnote,
                    tr("Notes", "Noter"),
                    tr(
                        "Insert a footnote or endnote, or open note settings",
                        "Sett inn en fotnote eller sluttnote, eller åpne noteinnstillingene",
                    ),
                    None,
                    &[][..],
                ),
                (
                    Icon::Code,
                    tr("Code block", "Kodeblokk"),
                    tr("Insert a code block", "Sett inn en kodeblokk"),
                    Some(Block("```\n", "", "\n```")),
                    &[][..],
                ),
                (
                    Icon::Task,
                    tr("Lists", "Lister"),
                    tr(
                        "Insert a bullet or task list, or format selected lines",
                        "Sett inn en punktliste eller oppgaveliste, eller gjør merkede linjer om til en liste",
                    ),
                    None,
                    &[][..],
                ),
                (
                    Icon::Callout,
                    tr("Callouts", "Merknader"),
                    tr(
                        "Insert a callout such as a tip or warning",
                        "Sett inn en merknad, for eksempel et tips eller en advarsel",
                    ),
                    None,
                    &callouts()[..],
                ),
                (
                    Icon::Table,
                    tr("Table", "Tabell"),
                    tr("Insert a table", "Sett inn en tabell"),
                    None,
                    &[][..],
                ),
                (
                    Icon::Math,
                    tr("Equations", "Formler"),
                    tr(
                        "Choose a template and insert an equation",
                        "Velg en mal og sett inn en formel",
                    ),
                    None,
                    &math()[..],
                ),
                (
                    Icon::Diagram,
                    tr("Diagrams", "Diagrammer"),
                    tr(
                        "Choose a diagram type and insert a Mermaid diagram",
                        "Velg diagramtype og sett inn et Mermaid-diagram",
                    ),
                    None,
                    &diagrams()[..],
                ),
                (
                    Icon::Image,
                    tr("Images", "Bilder"),
                    tr(
                        "Insert an image from a file or HTTPS address",
                        "Sett inn et bilde fra en fil eller en HTTPS-adresse",
                    ),
                    None,
                    &[][..],
                ),
                (
                    Icon::Link,
                    tr("Link", "Lenke"),
                    tr(
                        "Insert a link using the selected text or a placeholder",
                        "Sett inn en lenke med merket tekst eller en plassholder",
                    ),
                    None,
                    &[][..],
                ),
                (
                    Icon::TitlePage,
                    tr("Title page", "Tittelside"),
                    tr("Insert a title page", "Sett inn en tittelside"),
                    None,
                    &[][..],
                ),
                (
                    Icon::Contents,
                    tr("Contents","Innhold"),
                    tr("Insert a table of contents here","Sett inn en innholdsfortegnelse her"),
                    None,
                    &[][..],
                ),
                (
                    Icon::PageBreak,
                    tr("Page break", "Sideskift"),
                    tr("Insert a page break", "Sett inn et sideskift"),
                    Some(PAGE_BREAK),
                    &[][..],
                ),
            ];
            let size = sidebar::rail_buttons(ui, tools.len());
            for (tool, caption, hint, insertion, menu) in tools {
                if matches!(tool, Icon::Table | Icon::TitlePage) {
                    sidebar::group(ui);
                }
                let edit = match (tool, active) {
                    (Icon::TitlePage, Some(Element::TitlePage)) => Some(tr("Edit Title Page", "Rediger tittelside")),
                    (Icon::Contents, Some(Element::Contents)) => Some(tr("Edit Table of Contents", "Rediger innholdsfortegnelse")),
                    (Icon::Table, Some(Element::Table)) => Some(tr("Edit Table", "Rediger tabell")),
                    (Icon::Math, Some(Element::InlineMath | Element::DisplayMath)) => {
                        Some(tr("Edit Equation", "Rediger formel"))
                    }
                    (Icon::Diagram, Some(Element::Diagram)) => {
                        Some(tr("Edit Diagram", "Rediger diagram"))
                    }
                    _ => None,
                };
                let hint = edit.unwrap_or(hint);
                let button = egui::Button::new("").frame(false).min_size(size);
                let direct = match tool {
                    Icon::Link => Some(InsertAction::Link),
                    Icon::TitlePage => Some(InsertAction::Editor(Element::TitlePage,None)),
                    Icon::Contents => Some(InsertAction::Editor(Element::Contents,None)),
                    Icon::Table => Some(InsertAction::Editor(Element::Table, None)),
                    _ if edit.is_some() => active.map(|kind| InsertAction::Editor(kind, None)),
                    _ => insertion.map(InsertAction::Markdown),
                };
                let response = if let Some(action) = direct {
                    let response = ui.add(button);
                    if response.clicked() {
                        choice = Some(action);
                    }
                    response
                } else {
                    ark_desktop::toolbar::menu_button(ui, button, |ui| {
                        if matches!(tool, Icon::Task) {
                            for (label, task) in [
                                (tr("Bullet list", "Punktliste"), false),
                                (tr("Task list", "Oppgaveliste"), true),
                            ] {
                                if ui.button(label).clicked() {
                                    choice = Some(InsertAction::List(task));
                                    ui.close();
                                }
                            }
                        } else if matches!(tool, Icon::Footnote) {
                            for pos in std::iter::once(default_note).chain(
                                NotePlacement::ALL
                                    .into_iter()
                                    .filter(|p| *p != default_note),
                            ) {
                                let title = match pos {
                                    NotePlacement::Page => tr("Footnote", "Fotnote"),
                                    NotePlacement::Chapter => {
                                        tr("Endnote · Chapter", "Sluttnote · kapittel")
                                    }
                                    NotePlacement::Document => {
                                        tr("Endnote · Document", "Sluttnote · dokument")
                                    }
                                };
                                if ui.button(title).clicked() {
                                    choice = Some(InsertAction::Note(pos));
                                    ui.close();
                                }
                            }
                            ui.separator();
                            if ui
                                .button(tr("Note Settings…", "Noteinnstillinger…"))
                                .clicked()
                            {
                                choice = Some(InsertAction::NoteSettings);
                                ui.close();
                            }
                            ui.separator();
                            let example = tr(
                                "Choose a name in Markdown\nText[^source]\n[^source]: Note text\nKeep the name when editing.",
                                "Velg et navn i Markdown\nTekst[^kilde]\n[^kilde]: Notetekst\nBehold navnet når du redigerer.",
                            );
                            ui.add(egui::Label::new(egui::RichText::new(example).size(12.).weak()).extend());
                        } else if matches!(tool, Icon::Image) {
                            if ui.button(tr("Choose Image…", "Velg bilde…")).clicked() {
                                choice = Some(InsertAction::LocalImage { copy: false });
                                ui.close();
                            }
                            if ui
                                .button(tr(
                                    "Copy to images/ and insert…",
                                    "Kopier til images/ og sett inn…",
                                ))
                                .clicked()
                            {
                                choice = Some(InsertAction::LocalImage { copy: true });
                                ui.close();
                            }
                            if ui.button(tr("HTTPS Image", "HTTPS-bilde")).clicked() {
                                choice = Some(InsertAction::Markdown(Inline(
                                    tr("![Image description](", "![Bildebeskrivelse]("),
                                    "https://example.com/image.png",
                                    ")",
                                )));
                                ui.close();
                            }
                        } else {
                            for &(label, insertion) in menu {
                                if ui.button(label).clicked() {
                                    choice = Some(match tool {
                                        Icon::Diagram => {
                                            InsertAction::Editor(Element::Diagram, Some(insertion))
                                        }
                                        Icon::Math => InsertAction::Editor(
                                            if matches!(insertion, Block(..)) {
                                                Element::DisplayMath
                                            } else {
                                                Element::InlineMath
                                            },
                                            Some(insertion),
                                        ),
                                        _ => InsertAction::Markdown(insertion),
                                    });
                                    ui.close();
                                }
                            }
                        }
                    })
                    .response
                };
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), hint)
                });
                let mark = if edit.is_some() {
                    Mark::Edit
                } else if matches!(
                    tool,
                    Icon::Table
                        | Icon::TitlePage
                        | Icon::Contents
                        | Icon::Image
                        | Icon::Link
                        | Icon::Diagram
                        | Icon::Task
                        | Icon::Callout
                        | Icon::Footnote
                ) {
                    Mark::Add
                } else {
                    Mark::None
                };
                sidebar::paint_button(ui, &response, tool, mark, if matches!(tool, Icon::TitlePage | Icon::Contents) { caption } else { edit.unwrap_or(caption) });
                response.on_hover_text(hint);
            }
            choice
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{markdown, writing::cursors};
    use egui::{Pos2, Rect, vec2};
    #[test]
    fn inserted_templates_are_supported_by_the_document_parser() {
        let parse = |insertion: Insertion| {
            let mut source = String::new();
            insertion.apply(&mut source, cursors(0..0));
            markdown::parse(&source, None)
        };
        assert!(matches!(
            parse(PAGE_BREAK)[0].kind,
            markdown::BlockKind::PageBreak
        ));
        let table = markdown::parse(&crate::sheet::Sheet::blank().markdown(), None);
        assert_eq!(table.len(), 3);
        assert!(
            matches!(&table[0].kind, markdown::BlockKind::TableRow { header: true, cells, .. } if cells.len() == 2)
        );
        assert!(table[1..].iter().all(|row| matches!(&row.kind,
            markdown::BlockKind::TableRow { header: false, cells, .. } if cells.len() == 2
        )));
        for &(name, insertion) in &math()[..] {
            assert!(
                parse(insertion)
                    .iter()
                    .flat_map(|block| &block.spans)
                    .any(|span| span.math.is_some()),
                "{name}"
            );
        }
        for &(name, insertion) in &diagrams()[..] {
            assert!(parse(insertion)[0].diagram().is_some(), "{name}");
        }
        for &(name, insertion) in &callouts()[..] {
            assert_eq!(parse(insertion)[0].alert, Some(name));
        }
    }

    #[test]
    fn editor_templates_round_trip_as_editable_elements() {
        for &(name, template) in math().iter().chain(&diagrams()[..]) {
            let mut expected = String::new();
            template.apply(&mut expected, cursors(0..0));
            let kind = if expected.starts_with("```") {
                Element::Diagram
            } else if expected.starts_with("$$") {
                Element::DisplayMath
            } else {
                Element::InlineMath
            };
            let mut editor = crate::element_editor::Editor::open(
                kind,
                Some(template),
                &Default::default(),
                &[],
                0,
                None,
            )
            .unwrap();
            let ctx = egui::Context::default();
            let _ = ark_desktop::desktop::test_frame(&ctx, Default::default(), |root| {
                let ctx = &root.ctx().clone();
                editor.show(ctx, &Default::default());
            });
            let mut text = String::new();
            editor.finish("").unwrap().apply(&mut text, cursors(0..0));
            assert_eq!(text, expected, "{name}");
            let blocks = markdown::parse(&text, None);
            let targets = markdown::editor_targets(&text, &blocks);
            assert_eq!(targets.len(), 1, "{name}");
            assert_eq!(targets[0].kind, kind);
            assert!(targets[0].contains(1));
        }
    }

    #[test]
    fn active_buttons_open_editors_directly() {
        for (row, kind) in [
            (4, Element::Table),
            (5, Element::InlineMath),
            (5, Element::DisplayMath),
            (6, Element::Diagram),
            (9, Element::TitlePage),
            (10, Element::Contents),
        ] {
            let ctx = egui::Context::default();
            let pos = egui::pos2(24., 29. + 42. * row as f32);
            let mut action = None;
            for pressed in [None, Some(true), Some(false)] {
                let mut events = vec![egui::Event::PointerMoved(pos)];
                if let Some(pressed) = pressed {
                    events.push(egui::Event::PointerButton {
                        pos,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: Default::default(),
                    });
                }
                let _ = ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |root| action = insert_panel(root, Some(kind), NotePlacement::Page),
                );
            }
            assert!(
                matches!(action,Some(InsertAction::Editor(k,None)) if k==kind),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn compact_note_menu_shows_an_example_and_keeps_the_default_first() {
        for dark in [false, true] {
            let ctx = egui::Context::default();
            crate::chrome::install(&ctx, dark);
            crate::fonts::install_fonts(&ctx);
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(690., 460.));
            let frame = |events| {
                let mut action = None;
                let output = ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        events,
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |root| action = insert_panel(root, None, NotePlacement::Chapter),
                );
                (output, action)
            };
            let click = |pos| {
                let button = |pressed| egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                };
                frame(vec![egui::Event::PointerMoved(pos), button(true)]);
                frame(vec![button(false)]).1
            };
            frame(vec![]);
            click(egui::pos2(22., 29.));
            frame(vec![]);
            let output = frame(vec![]).0;
            let bounds = |text: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| {
                        let egui::Shape::Text(label) = &shape.shape else {
                            return None;
                        };
                        label
                            .galley
                            .text()
                            .contains(text)
                            .then(|| Rect::from_min_size(label.pos, label.galley.size()))
                    })
                    .unwrap()
            };
            let first = bounds("Endnote · Chapter");
            assert!(first.top() < bounds("Footnote").top());
            let hint = bounds("[^source]:");
            assert!(hint.top() > bounds("Note Settings…").bottom());
            assert!(screen.contains_rect(hint));
            assert!(matches!(
                click(first.center()),
                Some(InsertAction::Note(NotePlacement::Chapter))
            ));
        }
    }

    #[test]
    fn insertion_panel_reserves_the_same_width_in_both_themes() {
        for dark in [false, true] {
            let ctx = egui::Context::default();
            crate::chrome::install(&ctx, dark);
            crate::fonts::install_fonts(&ctx);
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(690.0, 460.0))),
                    ..egui::RawInput::default()
                },
                |root| {
                    assert!(insert_panel(root, None, NotePlacement::Page).is_none());
                    assert_eq!(root.available_rect_before_wrap().left(), 38.);
                },
            );
        }
    }
}
