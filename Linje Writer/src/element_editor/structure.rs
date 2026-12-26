//! Structure elements use the same private draft and single Apply as tables.
use super::*;
use crate::{
    cover::folio,
    document::{ContentsDepth, Document, TitlePage},
    markdown::BlockKind,
    page_layout,
};
use std::path::PathBuf;

enum Fields {
    Title {
        number: u32,
        page: TitlePage,
        repeated: bool,
    },
    Contents {
        local: bool,
        title: String,
        depth: ContentsDepth,
        default_depth: ContentsDepth,
    },
}

pub struct Draft {
    range: Option<Range<usize>>,
    fields: Fields,
    owner: Option<PathBuf>,
    initial: bool,
    error: Option<String>,
}

impl Draft {
    pub(super) fn new(
        kind: Element,
        doc: &Document,
        blocks: &[Block],
        target: Option<&EditTarget>,
    ) -> Result<Self, &'static str> {
        let settings = &doc.settings;
        let existing =
            target.and_then(|t| blocks.iter().find(|b| b.source_start == Some(t.start())));
        let fields = match (kind, existing.map(|b| &b.kind)) {
            (Element::TitlePage, Some(BlockKind::Title(n))) => Fields::Title {
                number: *n,
                page: settings.title(*n).clone(),
                repeated: blocks
                    .iter()
                    .filter(|b| b.title_number() == Some(*n))
                    .nth(1)
                    .is_some(),
            },
            (Element::TitlePage, None) if target.is_none() => {
                let used: std::collections::BTreeSet<_> =
                    blocks.iter().filter_map(Block::title_number).collect();
                let number = (1..)
                    .find(|n| !used.contains(n) && !settings.title_pages.contains_key(n))
                    .unwrap();
                Fields::Title {
                    number,
                    page: TitlePage::default(),
                    repeated: false,
                }
            }
            (
                Element::Contents,
                Some(BlockKind::Contents {
                    local,
                    title,
                    depth,
                }),
            ) => Fields::Contents {
                local: *local,
                title: title.clone(),
                depth: depth.unwrap_or(settings.contents_depth),
                default_depth: settings.contents_depth,
            },
            (Element::Contents, None) if target.is_none() => Fields::Contents {
                local: false,
                title: String::new(),
                depth: settings.contents_depth,
                default_depth: settings.contents_depth,
            },
            _ => return Err(tr("Select the line again.", "Velg linjen på nytt.")),
        };
        Ok(Self {
            range: target.map(|t| t.bytes.clone()),
            fields,
            owner: doc.path.clone(),
            initial: true,
            error: None,
        })
    }

    pub(super) fn finish(self, text: &str) -> Option<Change> {
        let (mut source, title) = match self.fields {
            Fields::Title { number, page, .. } => {
                let marker = match &self.range {
                    Some(range) => text.get(range.clone())?.to_owned(),
                    None => format!("<!-- linje:title {number} -->"),
                };
                (marker, Some((number, page)))
            }
            Fields::Contents {
                local,
                title,
                depth,
                default_depth,
            } => {
                let mut marker = String::from("<!-- linje:contents");
                if local {
                    marker.push_str(" local");
                }
                if depth != default_depth {
                    marker.push_str(&format!(" {}", depth.level()));
                }
                if !title.trim().is_empty() {
                    marker.push_str(" | ");
                    marker.push_str(title.trim());
                }
                marker.push_str(" -->");
                (marker, None)
            }
        };
        if self.range.is_none() {
            source.push_str("\n\n");
        }
        let change = Change {
            notes: None,
            range: self.range,
            source,
            block: true,
            title,
        };
        (change.title.is_some() || change.changes_text(text)).then_some(change)
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, settings: &Settings) -> Option<bool> {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            return Some(false);
        }
        let (heading, detail, size) = match self.fields {
            Fields::Title { repeated, .. } => (
                tr("Title page", "Tittelside"),
                if repeated {
                    tr("Used more than once", "Brukt flere steder")
                } else {
                    ""
                },
                vec2(486., 446.),
            ),
            Fields::Contents { .. } => (
                tr("Table of contents", "Innholdsfortegnelse"),
                "",
                vec2(430., 294.),
            ),
        };
        let mut done = None;
        dialog::editor(ctx, heading, size, |ui| {
            let caption = if let Fields::Title { number, .. } = self.fields {
                format!("{heading} {number}")
            } else {
                heading.to_owned()
            };
            dialog::editor_title(ui, &caption, detail);
            ui.add_space(4.);
            let height = (ui.available_height() - ui.spacing().interact_size.y - 30.).max(50.);
            let mut valid = true;
            let mut reveal_error = false;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(height)
                .id_salt(("structure-draft", self.range.as_ref().map(|r| r.start)))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 7.;
                    match &mut self.fields {
                        Fields::Title { number, page, .. } => {
                            if let Some(result) = folio::linje_return(
                                ctx,
                                *number,
                                page,
                                self.owner.as_deref(),
                                &settings.layout,
                            ) {
                                match result {
                                    Ok(pdf) => {
                                        page.pdf = Some(pdf);
                                        page.enabled = true;
                                        self.error = None;
                                    }
                                    Err(e) => {
                                        self.error = Some(e.to_string());
                                        reveal_error = true;
                                    }
                                }
                            }
                            if page.pdf.is_none() {
                                field(ui, tr("Title", "Tittel"), &mut page.title, "", self.initial);
                                field(
                                    ui,
                                    tr("Subtitle", "Undertittel"),
                                    &mut page.subtitle,
                                    "",
                                    false,
                                );
                                let label = ui.label(tr("Details", "Tilleggstekst"));
                                ui.add(
                                    TextEdit::multiline(&mut page.details)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(4),
                                )
                                .labelled_by(label.id);
                                ui.add_space(3.);
                                ui.separator();
                            }
                            if page_layout::cover_picker(
                                folio::Target::Linje(*number),
                                ui,
                                page,
                                self.owner.as_deref(),
                                &settings.layout,
                                settings.style_id(),
                            ) {
                                page.enabled = page.pdf.is_some();
                                self.error = None;
                            }
                            valid = !folio::linje_pending(ctx);
                        }
                        Fields::Contents {
                            local,
                            title,
                            depth,
                            ..
                        } => {
                            field(
                                ui,
                                tr("Title", "Tittel"),
                                title,
                                settings.contents_label(),
                                self.initial,
                            );
                            ui.add_space(3.);
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    local,
                                    false,
                                    tr("Entire document", "Hele dokumentet"),
                                );
                                ui.selectable_value(local, true, tr("This section", "Denne delen"));
                            });
                            ui.add_space(3.);
                            ui.horizontal(|ui| {
                                ui.label(tr("Heading depth", "Overskriftsnivå"));
                                page_layout::contents_depth_picker(ui, depth);
                            });
                            valid = !title.contains("-->") && !title.contains(['\r', '\n']);
                            if valid {
                                page_layout::help(ui, tr(
                                    "End a heading with {-toc} to omit it from the list.",
                                    "Avslutt en overskrift med {-toc} for å utelate den fra listen.",
                                ));
                            } else {
                                ui.colored_label(
                                    ui.visuals().error_fg_color,
                                    tr("Use a single line without -->.", "Bruk én linje uten -->."),
                                );
                            }
                        }
                    }
                    if let Some(message) = &self.error {
                        let error = ui.colored_label(ui.visuals().error_fg_color, message);
                        if reveal_error {
                            error.scroll_to_me(Some(egui::Align::Max));
                        }
                    }
                });
            self.initial = false;
            ui.separator();
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let action = if self.range.is_some() {
                    tr("Update", "Oppdater")
                } else {
                    tr("Insert", "Sett inn")
                };
                if ui.add_enabled(valid, chrome::primary(action)).clicked() {
                    done = Some(true);
                }
                if ui.button(tr("Cancel", "Avbryt")).clicked() {
                    done = Some(false);
                }
            });
        });
        done
    }
}

fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str, focus: bool) {
    let label = ui.label(label);
    let response = ui
        .add(
            TextEdit::singleline(text)
                .desired_width(f32::INFINITY)
                .hint_text(hint),
        )
        .labelled_by(label.id);
    if focus {
        response.request_focus();
    }
}

#[test]
fn structure_dialogs_keep_the_last_controls_visible_in_both_themes() {
    let doc = Document::default();
    for dark in [false, true] {
        for (kind, labels) in [
            (
                Element::TitlePage,
                &["Details", "Design in Linje Layout"][..],
            ),
            (
                Element::Contents,
                &[
                    "This section",
                    "Heading depth",
                    "End a heading with {-toc} to omit it from the list.",
                ][..],
            ),
        ] {
            let ctx = egui::Context::default();
            crate::chrome::install(&ctx, dark);
            crate::fonts::install_fonts(&ctx);
            let mut draft = Draft::new(kind, &doc, &[], None).unwrap();
            let mut frame = || {
                ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(640., 540.),
                        )),
                        ..Default::default()
                    },
                    |root| {
                        draft.show(root.ctx(), &doc.settings);
                    },
                )
            };
            frame();
            frame();
            let output = frame();
            for name in labels.iter().copied().chain(["Insert", "Cancel"]) {
                assert!(
                    output.shapes.iter().any(|item| {
                        let egui::Shape::Text(text) = &item.shape else {
                            return false;
                        };
                        text.galley.text() == name
                            && item.clip_rect.contains_rect(egui::Rect::from_min_size(
                                text.pos,
                                text.galley.size(),
                            ))
                    }),
                    "{name} clipped in {kind:?}"
                );
            }
        }
    }
}
