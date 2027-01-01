use crate::locale::{pick as tr, tr_format};
use ark_desktop::diagnostics::{self, Kind, Row};
mod browser;
mod compare;
mod gallery;
mod source_compare;
mod thumbnails;
pub(crate) use browser::{Browser, View};
mod controls;
mod inspector;
mod order;
mod structure;
pub(crate) use structure::Workspace;
mod welcome;
use super::*;
use ark_desktop::{secondary_ink, toolbar};
use controls::{Icon, utility};
use egui::{Align, Button, Frame, Id, Label, Layout, RichText, Ui, vec2};

pub fn search_id() -> Id {
    Id::unique("library-search")
}

fn line(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.add(Label::new(text).truncate().selectable(false))
}

// Document titles can repeat in different folders. Keep the relative path
// available even when the visible row has to truncate it.
pub(super) fn document_row(
    ui: &Ui,
    row: &egui::Response,
    entry: &Entry,
    active: bool,
    detail: &str,
) {
    row.widget_info(|| {
        let mut label = format!("{} · {}", entry.title, entry.source.relative.display());
        if !detail.is_empty() {
            label.push_str(" · ");
            label.push_str(detail);
        }
        egui::WidgetInfo::selected(egui::Role::Button, row.enabled(), active, label)
    });
    if row.has_focus() {
        ui.painter().rect_stroke(
            row.rect,
            4,
            ui.visuals().selection.stroke,
            egui::StrokeKind::Inside,
        );
    }
}

// Keep scrolling local to each list and move only as far as needed to
// reveal the active row, even if less than one full row fits.
fn row_offset(ui: &Ui, list: &str, index: usize, row: f32) -> f32 {
    let top = index as f32 * (row + ui.spacing().item_spacing.y);
    let prior =
        egui::scroll_area::State::load(ui.ctx(), ui.make_persistent_id(egui::IdSalt::new(list)))
            .unwrap_or_default()
            .clamped_offset()
            .y;
    let first = (top - (ui.available_height() - row).max(0.)).max(0.);
    prior.clamp(first, top)
}

fn folder_name(path: &Path) -> String {
    if path.as_os_str().is_empty() {
        tr("Top level", "Øverste nivå").into()
    } else {
        path.display().to_string()
    }
}

fn preview_warnings(
    preview: Option<&Result<Preview, String>>,
    book: bool,
) -> impl Iterator<Item = Row<'_>> {
    preview
        .and_then(|p| p.as_ref().ok())
        .into_iter()
        .flat_map(|p| &p.issues)
        // The chapter already offers a separate action to load external images.
        .filter(move |s| {
            book || s.as_str() != tr("External images are blocked", "Eksterne bilder er blokkert")
        })
        .chain(preview.and_then(|p| p.as_ref().err()))
        .map(|s| Row {
            line: None,
            message: s,
        })
}

impl Studio {
    fn panels(&self, wide: bool) -> (bool, bool) {
        if self.active_view() != View::Document {
            return (false, false);
        }
        let properties = matches!(
            self.panel,
            Some(Panel::Properties(_) | Panel::Task(..) | Panel::Review { project: None, .. })
        ) || self.desk.properties.unwrap_or(wide);
        (self.desk.navigation && (!properties || wide), properties)
    }

    fn project_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        let wide = ctx.content_rect().width() >= 990.;
        let enabled = !self.busy();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                controls::export_menu(ui, |ui| self.export_choices(ui, ctx));
                ui.separator();
                let (_, properties) = self.panels(wide);
                if toolbar::Button::side_panel(ui, tr("Properties", "Egenskaper"), true, properties)
                    .clicked()
                {
                    self.switch_view(View::Document);
                    self.desk.properties = Some(!properties);
                    if !wide && !properties {
                        self.desk.navigation = false;
                    }
                }
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let (navigation, _) = self.panels(wide);
                ui.add_enabled_ui(enabled, |ui| {
                    if toolbar::Button::side_panel(
                        ui,
                        tr("Documents", "Dokumenter"),
                        false,
                        navigation,
                    )
                    .clicked()
                    {
                        self.switch_view(View::Document);
                        self.desk.navigation = !navigation;
                        if !wide && self.desk.navigation {
                            self.desk.properties = Some(false);
                        }
                    }
                });
                ui.separator();
                let width = (ui.available_width() - 98.).max(40.);
                ui.add_enabled_ui(enabled, |ui| self.project_actions(ui, ctx, width));
                let can_pause = matches!(&self.panel, Some(Panel::Properties(c))
                    if self.can_edit_project_fields(c.batch.scope));
                ui.add_enabled_ui(enabled || can_pause, |ui| {
                    self.project_settings_button(ui, ctx)
                });
            });
        });
    }

    fn project_actions(&mut self, ui: &mut Ui, ctx: &Context, width: f32) {
        let Some(root) = self.root.as_deref() else {
            return;
        };
        let name = recent::name(root, self.library.project.as_deref()).into_owned();
        let mut open = None;
        let mut create = false;
        controls::project_menu(ui, &name, width, |ui| {
            controls::menu_style(ui, 244.);
            if controls::menu_item(
                ui,
                tr(
                    "Close Project and Show Library",
                    "Lukk prosjekt og vis bibliotek",
                ),
                true,
                tr("Switch projects", "Bytt prosjekt"),
            ) {
                open = Some(native::STUDIO_LIBRARY);
            }
            if controls::menu_item(ui, reveal_label(), true, &root.display().to_string()) {
                show_file(root);
            }
            if self.library.project.is_none()
                && !self.library.inventory.unsafe_project
                && root.is_dir()
                && controls::menu_item(
                    ui,
                    tr("Create Project Here…", "Opprett prosjekt her…"),
                    true,
                    "",
                )
            {
                create = true;
            }
            ui.separator();
            for (label, action) in [
                (tr("New Project…", "Nytt prosjekt…"), Action::New),
                (tr("Open Project…", "Åpne prosjekt…"), Action::Open),
                (
                    tr("Create Project from Folder…", "Opprett prosjekt fra mappe…"),
                    native::STUDIO_PROJECT_FROM_FOLDER,
                ),
            ] {
                if controls::menu_item(ui, label, true, "") {
                    open = Some(action);
                }
            }
        })
        .on_hover_text(root.display().to_string());
        if create {
            self.create_from_open_folder();
        }
        if let Some(action) = open {
            self.action(ctx, action);
        }
        ui.separator();
        if utility(
            ui,
            Icon::Refresh,
            ark_desktop::platform::shortcut(
                tr(
                    "Refresh the document list  ⌘R",
                    "Oppdater dokumentlisten  ⌘R",
                ),
                tr(
                    "Refresh the document list  Ctrl+R",
                    "Oppdater dokumentlisten  Ctrl+R",
                ),
            ),
        )
        .clicked()
        {
            self.refresh(ctx)
        }
    }

    fn project_settings_button(&mut self, ui: &mut Ui, ctx: &Context) {
        let Some(root) = self.root.as_deref().filter(|p| p.is_dir()) else {
            return;
        };
        let name = recent::name(root, self.library.project.as_deref());
        if utility(
            ui,
            Icon::Settings,
            &tr_format!(
                "Open project settings for {name}",
                "Åpne prosjektinnstillingene for {name}"
            ),
        )
        .clicked()
        {
            if let Some(panel) = self.panel.take() {
                self.edit_project_fields(ctx, panel);
            } else if self.library.project.is_none() && !self.library.inventory.unsafe_project {
                self.create_from_open_folder();
            } else {
                self.edit_project(None);
            }
        }
    }

    fn export_choices(&mut self, ui: &mut Ui, ctx: &Context) {
        use panels::ExportFormat;
        controls::menu_style(ui, 213.);
        let count = self.selection_indices().count();
        line(ui, RichText::new(self.scope_caption()).strong()).on_hover_text(self.scope_caption());
        ui.separator();
        let heading = |ui: &mut Ui, text: &str| {
            ui.label(
                RichText::new(text)
                    .heading()
                    .size(12.)
                    .color(secondary_ink(ui)),
            );
        };
        heading(ui, tr("Document exports", "Dokumenteksport"));
        for format in ExportFormat::ALL {
            let visible = matches!(format, ExportFormat::Combined)
                && !self.has_marks()
                && !self.group_active();
            let count = if visible { self.visible.len() } else { count };
            let available = format.available(count, self.library.project.as_deref());
            let hint = match format {
                ExportFormat::Individual => tr(
                    "Save a separate PDF for each selected document",
                    "Lagre en egen PDF for hvert valgte dokument",
                ),
                ExportFormat::Combined if !available => tr(
                    "Check at least two documents to combine them",
                    "Merk minst to dokumenter for å slå dem sammen",
                ),
                ExportFormat::Combined if visible => tr(
                    "Combine all visible documents. Check files first for a smaller selection.",
                    "Slå sammen alle synlige dokumenter. Merk filer først for å velge færre.",
                ),
                ExportFormat::Combined => tr(
                    "Arrange the selected documents as chapters in one PDF",
                    "Ordne valgte dokumenter som kapitler i én PDF",
                ),
                ExportFormat::Markdown => tr(
                    "Copy the original Markdown files and their metadata",
                    "Kopier opprinnelige Markdown-filer og metadata",
                ),
            };
            if visible && count > 1 {
                ui.weak(tr_format!(
                    "All visible chapters · {count}",
                    "Alle synlige kapitler · {count}"
                ));
            }
            if controls::menu_item(ui, &format!("{}…", format.label()), available, hint) {
                if matches!(format, ExportFormat::Combined) && self.library.fixed().is_none() {
                    self.suggest_list = true;
                }
                self.action(ctx, native::STUDIO_EXPORT_SELECTION);
                if let Some(Panel::Export {
                    options, beside, ..
                }) = self.panel.as_mut()
                {
                    options.visible = visible;
                    format.select(options, beside);
                }
            }
        }
        ui.separator();
        if controls::menu_item(
            ui,
            tr("Insert pages…", "Sett inn sider…"),
            !self.library.entries.is_empty(),
            tr(
                "Add Linje Solve, Linje Layout or PDF pages to a combined book",
                "Legg til sider fra Linje Solve, Linje Layout eller PDF i en samlet bok",
            ),
        ) {
            self.edit_inserts();
        }
        heading(ui, tr("Project exports", "Prosjekteksport"));
        if controls::menu_item(
            ui,
            tr("Project Overview…", "Prosjektoversikt…"),
            !self.library.entries.is_empty() || !self.library.inventory.gaps.is_empty(),
            tr(
                "Preview and export a project overview as PDF",
                "Forhåndsvis og eksporter en prosjektoversikt som PDF",
            ),
        ) {
            self.panel = Some(Panel::Overview(Box::new(overview::Editor::new(self))));
        }
        if controls::menu_item(
            ui,
            tr("Project Package…", "Prosjektpakke…"),
            count > 0,
            tr(
                "Create a dated folder of PDFs with a linked Markdown index",
                "Opprett en datert mappe med PDF-er og lenket Markdown-indeks",
            ),
        ) {
            self.action(ctx, native::STUDIO_PUBLISH);
        }
    }

    fn document_bar(&mut self, ui: &mut Ui) {
        let active = self.selection.current.is_some();
        let can_create = self.root.as_ref().is_some_and(|p| p.is_dir());
        let mut edit = false;
        let mut create = false;
        let new_label = tr("New document", "Nytt dokument");
        let edit_label = tr("Edit in Linje Writer", "Rediger i Linje Writer");
        let hint = self.selected().map_or_else(
            || tr("Select a document", "Velg et dokument").to_owned(),
            |e| format!("{edit_label} · {}", e.source.relative.display()),
        );
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 28.),
            Layout::right_to_left(Align::Center),
            |ui| {
                const TITLE_GAP: f32 = 12.;
                const MIN_TITLE: f32 = 144.;
                ui.add_enabled_ui(!self.busy(), |ui| {
                    ui.add_enabled_ui(active, |ui| {
                        let label = reveal_label();
                        if utility(ui, Icon::Folder, label).clicked()
                            && let Some(e) = self.selected()
                        {
                            show_file(&e.source.path);
                        }
                    });
                    let new_hint = tr(
                        "Create a Markdown file and open it in Linje Writer",
                        "Opprett en Markdown-fil og åpne den i Linje Writer",
                    );
                    // Measure the actual localized buttons, including arrows and padding.
                    // Reserve the same title space regardless of which file is selected.
                    let compact = can_create && {
                        let mut measure =
                            ui.new_child(egui::UiBuilder::new().sizing_pass().invisible());
                        measure.add(controls::external(edit_label));
                        measure.add(controls::external(new_label));
                        ui.available_width() < measure.min_size().x + TITLE_GAP + MIN_TITLE
                    };
                    if compact {
                        let response = ark_desktop::toolbar::menu_button(
                            ui,
                            Button::new("Linje Writer ↗     ").min_size(vec2(83., 27.)),
                            |ui| {
                                controls::menu_style(ui, 188.);
                                create = controls::menu_item(ui, new_label, true, new_hint);
                                edit = controls::menu_item(ui, edit_label, active, &hint);
                            },
                        )
                        .response;
                        Icon::Down.draw(
                            ui,
                            response.rect.right_center() - vec2(12., 0.),
                            ui.style().interact(&response).text_color(),
                        );
                    } else {
                        edit = ui
                            .add_enabled(active, controls::external(edit_label))
                            .on_hover_text(&hint)
                            .on_disabled_hover_text(&hint)
                            .clicked();
                        if can_create {
                            create = ui
                                .add(controls::external(new_label))
                                .on_hover_text(new_hint)
                                .clicked();
                        }
                    }
                });
                // Lay out actions first so a long title cannot push them off the bar.
                ui.add_space((TITLE_GAP - ui.spacing().item_spacing.x).max(0.));
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 28.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let title = self
                            .selected()
                            .map_or(tr("No document selected", "Ingen dokumenter valgt"), |e| {
                                e.title.as_str()
                            });
                        let details = self.selected().map_or_else(
                            || title.to_owned(),
                            |entry| format!("{title}\n{}", entry.source.path.display()),
                        );
                        line(ui, RichText::new(title).heading().size(17.)).on_hover_text(details);
                    },
                );
            },
        );
        if create {
            self.new_markdown(ui.ctx());
        }
        if edit {
            self.edit()
        }
        if let Some(entry) = self.selected() {
            let p = &entry.fields;
            let revision = p.revision_label();
            let description = [
                if p.managed() { entry.status() } else { "" },
                p.author_name(),
                &p.number,
                &revision,
                entry.style.label(),
                entry.size.label(),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
            let muted = secondary_ink(ui);
            let due = entry.due(&self.day);
            let mut details = vec![];
            if !p.review_date.is_empty() {
                let label = if due {
                    tr("Review due", "Tid for gjennomgang")
                } else {
                    tr("Next review", "Neste gjennomgang")
                };
                details.push(format!("{label} {}", library::display_date(&p.review_date)));
            }
            if !p.valid_from.is_empty() {
                details.push(tr_format!(
                    "Valid from {}",
                    "Gyldig fra {}",
                    library::display_date(&p.valid_from)
                ));
            }
            if !p.owner.is_empty() {
                details.push(tr_format!("Owner · {}", "Eier · {}", p.owner));
            }
            if let Some(path) = entry.category() {
                details.push(path.replace('/', " › "));
            }
            if !p.tags.is_empty() {
                details.push(p.tags.clone());
            }
            details.insert(0, entry.source.relative.display().to_string());
            let format = egui::TextFormat::simple(egui::FontId::proportional(12.), muted);
            let mut metadata = egui::text::LayoutJob::default();
            let full = format!("{description}  ·  {}", details.join("  ·  "));
            // Keep the two groups together and only use a second line when needed.
            if ui
                .painter()
                .layout_no_wrap(full.clone(), format.font_id.clone(), muted)
                .size()
                .x
                > ui.available_width()
            {
                // On narrow previews keep the status visible and the full details together.
                let summary = if p.managed() {
                    entry.status()
                } else {
                    &description
                };
                line(ui, RichText::new(summary).size(12.).color(muted)).on_hover_text(&full);
            } else {
                metadata.append(&description, 0., format.clone());
            }
            for (i, field) in details.iter().enumerate() {
                if !metadata.is_empty() {
                    metadata.append("  ·  ", 0., format.clone());
                }
                let mut style = format.clone();
                if due && i == 1 {
                    style.color = chrome::ink(ui, "error");
                }
                metadata.append(field, 0., style);
            }
            // Keep the same number of lines above the preview throughout editing.
            let state = if self.desk.preview_error.is_some() {
                Some(tr("Last valid preview", "Siste gyldige visning"))
            } else if self.desk.proposed.is_some() {
                Some(tr("Proposed changes", "Foreslåtte endringer"))
            } else if self.current_outside_selection() {
                Some(tr("Outside selection", "Utenfor utvalget"))
            } else {
                None
            };
            if let Some(state) = state {
                metadata = egui::text::LayoutJob::default();
                metadata.append(
                    &format!("{state}  ·  {}", entry.source.relative.display()),
                    0.,
                    format,
                );
            }
            ark_desktop::toolbar::menu_button(
                ui,
                Button::new(metadata).small().frame(false).truncate(),
                |ui| {
                    ui.set_max_width(380.);
                    ui.strong(&entry.title);
                    if let Some(error) = &self.desk.preview_error {
                        ui.label(error);
                    }
                    ui.label(&description);
                    for item in &details {
                        ui.add(egui::Label::new(item).wrap().selectable(true));
                    }
                },
            )
            .response
            .on_hover_text(self.desk.preview_error.clone().unwrap_or_else(|| {
                format!(
                    "{}\n{full}",
                    tr("Show document details", "Vis dokumentopplysninger")
                )
            }));
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let document = self.active_view() == View::Document;
        let preview = if document {
            self.preview.as_ref()
        } else {
            self.book_preview.as_ref()
        };
        let mut issues = preview_warnings(preview, self.book_preview.is_some());
        let first = issues
            .next()
            .map(|row| (row.message.to_owned(), 1 + issues.count()));
        let show = |ui: &mut Ui, panel: &mut diagnostics::Panel| {
            if let Some((message, n)) = &first {
                panel.status(
                    ui,
                    Kind::Preview,
                    *n,
                    Row {
                        line: None,
                        message,
                    },
                );
            }
        };
        let separate = first.is_some()
            && (ui.available_width() < 980.
                || self.inventory_warning().is_some()
                || !self.notice.is_empty()
                || !self.library.errors.is_empty());
        if separate {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    show(ui, &mut self.warnings)
                })
            });
        }
        use toolbar::status_text;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_height(chrome::CONTROL_HEIGHT);
            if (document && self.selection.current.is_some()) || self.book_preview.is_some() {
                let (ready, view) = if let Some(book) = &self.book_preview {
                    (book.as_ref().ok(), &mut self.book_view)
                } else {
                    (
                        self.preview.as_ref().and_then(|p| p.as_ref().ok()),
                        &mut self.view,
                    )
                };
                // The page count may appear during a click. Keep the IDs of
                // the remaining status actions stable across preview updates.
                ui.scope(|ui| {
                    ui.scope(|ui| toolbar::zoom_controls(ui, &mut view.zoom, ready.is_some()));
                    ui.separator();
                    if let Some(preview) = ready {
                        let n = preview.paper.page_count();
                        let unit = if n == 1 {
                            tr("page", "side")
                        } else {
                            tr("pages", "sider")
                        };
                        ui.label(status_text(ui, format!("{n} {unit}")));
                        ui.separator();
                    }
                });
            }
            if self.has_marks() {
                ui.label(status_text(ui, self.scope_caption()));
                ui.separator();
            }
            let n = self.library.entries.len();
            let visible = self.visible.len();
            let count = if document && n != visible {
                tr_format!("{visible} of {n} documents", "{visible} av {n} dokumenter")
            } else if n == 1 {
                tr("1 document", "1 dokument").to_owned()
            } else {
                tr_format!("{n} documents", "{n} dokumenter")
            };
            ui.label(status_text(ui, count));
            if !separate && first.is_some() {
                show(ui, &mut self.warnings);
                return;
            }
            let warning = self.inventory_warning();
            let more = !self.notice.is_empty() || !self.library.errors.is_empty();
            if warning.is_none() && !more {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if self.library.project.is_some() {
                        let saved = if self.has_form_changes() {
                            tr("Unsaved changes", "Ulagrede endringer")
                        } else {
                            tr("Project saved", "Prosjekt lagret")
                        };
                        let mode = if self.library.fixed().is_some() {
                            tr("Fixed document list", "Fast dokumentliste")
                        } else {
                            tr("Following folder", "Følger mappen")
                        };
                        let text = if self.library.fixed().is_some() && n > 0 {
                            tr_format!(
                                "{saved}  ·  {mode}  ·  All documents available",
                                "{saved}  ·  {mode}  ·  Alle dokumenter tilgjengelige"
                            )
                        } else {
                            format!("{saved}  ·  {mode}")
                        };
                        line(ui, status_text(ui, &text)).on_hover_text(text);
                    } else if self.library.inventory.read.contains(Path::new("")) {
                        let label = tr(
                            "Folder only · Create project…",
                            "Vanlig mappe · Opprett prosjekt…",
                        );
                        if ui
                            .add_enabled(
                                !self.busy(),
                                Label::new(status_text(ui, label).underline())
                                    .truncate()
                                    .selectable(false)
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_text(label)
                            .clicked()
                        {
                            self.create_from_open_folder();
                        }
                    }
                });
                return;
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if let Some(message) = warning {
                    let width = ui.available_width() * if more { 0.5 } else { 1. };
                    let response = ui
                        .scope(|ui| {
                            ui.set_max_width(width);
                            ui.add_enabled(
                                !self.busy(),
                                Label::new(
                                    RichText::new(&message).color(ui.visuals().error_fg_color),
                                )
                                .truncate()
                                .selectable(false)
                                .sense(egui::Sense::click()),
                            )
                        })
                        .inner;
                    if response
                        .on_hover_text(tr_format!(
                            "{message}\nClick to review project documents.",
                            "{message}\nKlikk for å gå gjennom prosjektdokumentene."
                        ))
                        .clicked()
                    {
                        self.panel = Some(Panel::Documents(Default::default()));
                    }
                    if more {
                        ui.separator();
                    }
                }
                if !self.library.errors.is_empty() {
                    let skipped =
                        tr_format!("{} skipped", "{} hoppet over", self.library.errors.len());
                    if ui
                        .add_enabled(
                            !self.busy(),
                            Label::new(status_text(ui, skipped).underline())
                                .selectable(false)
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr(
                            "Show skipped files and folders",
                            "Vis filer og mapper som ble hoppet over",
                        ))
                        .clicked()
                    {
                        self.panel = Some(Panel::Report(Report {
                            title: tr(
                                "Files and folders skipped",
                                "Filer og mapper som ble hoppet over",
                            )
                            .into(),
                            messages: self.library.errors.clone(),
                            ..Default::default()
                        }));
                    }
                }
                if !self.notice.is_empty() {
                    if !self.library.errors.is_empty() {
                        ui.separator();
                    }
                    if ui
                        .add(Button::new(status_text(ui, "×")).frame(false))
                        .on_hover_text(tr("Dismiss message", "Lukk melding"))
                        .clicked()
                    {
                        self.notice.clear();
                    }
                    line(
                        ui,
                        status_text(ui, self.notice.lines().next().unwrap_or_default()),
                    )
                    .on_hover_text(&self.notice);
                }
            });
        });
    }

    fn properties_panel(&mut self, root: &mut eframe::egui::Ui, enabled: bool) {
        let ctx = &root.ctx().clone();
        egui::Panel::right("property-inspector")
            .size_range(
                264.0..=(root.available_rect_before_wrap().width() - 318.).clamp(264., 390.),
            )
            .default_size(295.)
            .frame(toolbar::bar_frame(ctx, 11))
            .show(root, |ui| {
                ui.add_enabled_ui(enabled, |ui| self.inspector(ui));
            });
    }
    pub fn workspace(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        let busy = self.busy();
        let editing = self.editing_properties();
        if self.batch.is_some()
            && matches!(
                self.panel,
                Some(Panel::Properties(_) | Panel::Task(..) | Panel::Review { .. })
            )
        {
            self.properties_panel(root, editing);
            let mut open_path = None;
            egui::CentralPanel::default().show(root, |ui| {
                let entries = &self.batch.as_ref().unwrap().entries;
                ui.horizontal_wrapped(|ui| {
                    ui.heading(tr("Temporary batch", "Engangsjobb"));
                    if editing
                        && ui
                            .button(tr("Find & replace…", "Søk og erstatt…"))
                            .clicked()
                        && let Some(Panel::Properties(c)) = self.panel.take()
                    {
                        self.panel = Some(Panel::Task(c, panels::Task::Search));
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show_rows(ui, 55., entries.len(), |ui, range| {
                    for i in range {
                        let entry = &entries[i];
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2((ui.available_width() - 138.).max(45.), 25.),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    line(ui, RichText::new(&entry.title).strong())
                                        .on_hover_text(&entry.title);
                                },
                            );
                            if ui
                                .add_enabled(
                                    editing,
                                    controls::external(tr(
                                        "Edit in Linje Writer",
                                        "Rediger i Linje Writer",
                                    )),
                                )
                                .clicked()
                            {
                                open_path = Some(entry.source.path.clone());
                            }
                        });
                        let path = entry.source.path.display().to_string();
                        line(ui, &path).on_hover_text(path);
                        ui.add_space(6.);
                    }
                });
            });
            if let Some(path) = open_path {
                self.edit_path(path);
            }
            return;
        }
        if self.root.is_none() {
            egui::CentralPanel::default().show(root, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_enabled_ui(!busy, |ui| self.welcome(ui));
                });
            });
            return;
        }
        if matches!(
            self.panel,
            Some(Panel::Properties(_) | Panel::Task(..) | Panel::Review { project: None, .. })
        ) {
            self.switch_view(View::Document);
        }
        toolbar::top_panel(ctx, "tools").show(root, |ui| self.project_bar(ui, ctx));
        if self.root.is_none() {
            ctx.request_repaint();
            return;
        }
        self.mode_bar(root, !busy);
        let book = self.book_preview.is_some();
        toolbar::status_panel(ctx, "status").show(root, |ui| {
            ui.add_enabled_ui(!busy || editing, |ui| self.status_bar(ui));
        });
        if matches!(
            self.active_view(),
            View::Dashboard | View::Gallery | View::Compare
        ) {
            egui::CentralPanel::default()
                .frame(
                    Frame::central_panel(&ctx.global_style())
                        .inner_margin(16)
                        .fill(chrome::ink(root, "dialog")),
                )
                .show(root, |ui| {
                    ui.add_enabled_ui(!busy, |ui| self.browser_view(ui));
                });
            return;
        }
        if self.warnings.open {
            let preview = self.book_preview.as_ref().or(self.preview.as_ref());
            let pending = preview.is_none() && self.selection.current.is_some();
            let rows = preview_warnings(preview, book)
                .map(|mut row| {
                    let index = if book {
                        self.library.entries.iter().position(|e| {
                            row.message
                                .starts_with(&format!("{} · ", e.source.relative.display()))
                        })
                    } else {
                        self.selection.current
                    };
                    row.line = index;
                    row
                })
                .collect::<Vec<_>>();
            let title = if book {
                tr("Book", "Bok").into()
            } else {
                self.selection
                    .current
                    .and_then(|i| self.library.entries.get(i))
                    .and_then(|e| e.source.path.file_name())
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_else(|| tr("Preview", "Forhåndsvisning").into())
            };
            let action = self.warnings.show(
                root,
                Kind::Preview,
                (self.selection.current, book),
                &title,
                (!pending).then_some(&rows),
            );
            if let Some(diagnostics::Action::Jump(i)) = action
                && let Some(target) = rows
                    .get(i)
                    .and_then(|r| r.line)
                    .and_then(|j| self.library.entries.get(j))
            {
                self.edit_path(target.source.path.clone());
            } else if let Some(diagnostics::Action::Save(report)) = action {
                self.warnings.save(
                    ctx,
                    Kind::Preview,
                    &title,
                    self.root.clone(),
                    self.library
                        .entries
                        .iter()
                        .map(|e| e.source.path.clone())
                        .collect(),
                    report,
                );
            }
        }
        let w = root.available_rect_before_wrap().width();
        let (navigation, properties) = self.panels(w >= 990.);
        if navigation {
            egui::Panel::left("project-tree")
                .size_range(
                    280.0..=if properties {
                        (w - 660.).clamp(280., 450.)
                    } else {
                        (w * 0.52).max(280.)
                    },
                )
                .default_size((w * 0.28).clamp(288., 340.))
                .frame(toolbar::bar_frame(ctx, 11))
                .show(root, |ui| {
                    if !busy
                        && self.search.open
                        && self.search.query.is_empty()
                        && !self.search.focus
                        && ui.input(|i| {
                            i.pointer.primary_pressed()
                                && i.pointer
                                    .interact_pos()
                                    .is_some_and(|p| !ui.max_rect().expand(10.).contains(p))
                        })
                        && !egui::Popup::is_any_open(ui.ctx())
                    {
                        self.close_search();
                        ui.memory_mut(|m| m.surrender_focus(search_id()));
                    }
                    ui.add_enabled_ui(!busy, |ui| self.list(ui));
                });
        }
        if properties {
            self.properties_panel(root, !self.busy() || self.editing_properties());
        }
        // Book has its own paper and scroll position. Leave pending chapter
        // work and search navigation for the next Document frame.
        if !book {
            self.update_proposal(ctx);
            self.reveal_hit();
        }
        // The highlighted file remains available independently of the editing scope.
        egui::Panel::top("active-document")
            .frame(toolbar::bar_frame(ctx, 9))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                if !book {
                    if !navigation {
                        ui.add_enabled_ui(!busy, |ui| self.inventory_bar(ui));
                    }
                    self.document_bar(ui);
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(tr(
                            "All saved chapters in reading order",
                            "Alle lagrede kapitler i leserekkefølge",
                        ));
                        if let Some(Ok(book)) = &self.book_preview
                            && let Some((path, summary)) = &book.pagination_source
                        {
                            let file = path.clone();
                            if ui
                                .add(egui::Button::new(summary).small().truncate())
                                .on_hover_text(format!(
                                    "{summary}\n{}",
                                    tr("Open in Linje Writer", "Åpne i Linje Writer")
                                ))
                                .clicked()
                            {
                                self.edit_path(file);
                            }
                        }
                    });
                }
            });
        let mut load = vec![];
        egui::CentralPanel::default()
            .frame(
                Frame::central_panel(&ctx.global_style())
                    .inner_margin(16)
                    .fill(chrome::ink(root, "workspace")),
            )
            .show(root, |ui| {
                if let Some(book) = &self.book_preview {
                    match book {
                        Ok(p) => {
                            self.book_view
                                .show(ui, &p.paper, &mut self.book_sync, !busy, true);
                        }
                        Err(error) => {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                    }
                    return;
                }
                match &self.preview {
                    Some(Ok(p)) => {
                        if !busy && !p.urls.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                load = images::notice(ui, &self.images, p.urls.iter());
                            });
                        }
                        self.view
                            .show(ui, &p.paper, &mut self.sync, !busy || editing, true);
                    }
                    Some(Err(e)) => {
                        if self.desk.proposed.is_some() {
                            ui.label(e);
                        } else {
                            ui.label(tr_format!(
                                "{e} Refresh the folder to try again.",
                                "{e} Oppdater mappen for å prøve på nytt."
                            ));
                        }
                    }
                    None if self.library.entries.is_empty() && self.library.project.is_some() => {
                        self.empty_project(ui);
                    }
                    None => {
                        ui.centered_and_justified(|ui| {
                            ui.weak(if self.selection.current.is_none() {
                                tr(
                                    "Select a document to preview its pages",
                                    "Velg et dokument for å forhåndsvise sidene",
                                )
                            } else {
                                tr("Preparing preview…", "Klargjør forhåndsvisning…")
                            })
                        });
                    }
                }
            });
        self.request_images(ctx, load);
    }

    fn empty_project(&mut self, ui: &mut Ui) {
        let Some(root) = self.root.as_deref() else {
            return;
        };
        let mut review = false;
        ui.vertical_centered(|ui| {
            ui.add_space(((ui.available_height() - 116.) * 0.42).max(0.));
            let name = recent::name(root, self.library.project.as_deref());
            ui.add(Label::new(RichText::new(name.as_ref()).heading()).truncate())
                .on_hover_text(name.as_ref());
            let path = root.display().to_string();
            ui.add(Label::new(RichText::new(&path).weak()).truncate())
                .on_hover_text(&path);
            ui.add_space(8.);
            ui.add_enabled_ui(!self.busy(), |ui| {
                if self.inventory_warning().is_some() || !self.library.inventory.others.is_empty() {
                    if ui
                        .button(tr(
                            "Review project documents…",
                            "Se gjennom prosjektdokumenter…",
                        ))
                        .clicked()
                    {
                        review = true;
                    }
                } else {
                    ui.weak(tr(
                        "Add the first document to start the preview.",
                        "Legg til det første dokumentet for å se forhåndsvisningen.",
                    ));
                    if ui.link(reveal_label()).clicked() {
                        show_file(root);
                    }
                }
            });
        });
        if review {
            self.panel = Some(Panel::Documents(Default::default()));
        }
    }

    pub(crate) fn edit_inserts(&mut self) {
        self.edit_project(None);
        if let Some(Panel::Project(editor)) = &mut self.panel {
            editor.tab = options::ProjectTab::Book;
            editor.organizer = Some(crate::inserts::Organizer::new(&editor.data));
        }
    }
    pub(crate) fn edit_project(&mut self, category_action: Option<categories::Action>) {
        if self.library.inventory.unsafe_project {
            self.panel = Some(Panel::Documents(Default::default()));
            return;
        }
        let Some(root) = self.root.as_deref() else {
            return;
        };
        let data = self
            .library
            .project
            .as_deref()
            .cloned()
            .map_or_else(|| project::Project::open(root), Ok);
        self.panel = Some(match data {
            Err(e) => Panel::Report(Report {
                title: tr(
                    "Cannot open project settings",
                    "Kan ikke åpne prosjektinnstillinger",
                )
                .into(),
                messages: vec![e.to_string()],
                ..Default::default()
            }),
            Ok(mut data) => {
                if let Some(action) = category_action {
                    let data = data.for_categories();
                    let mut selected = self.category.clone().unwrap_or_default();
                    let mut name = String::new();
                    let assign = match &action {
                        categories::Action::New => self.has_marks(),
                        categories::Action::Assign => {
                            if let Some(file) = self.first_target() {
                                selected = data
                                    .rules
                                    .categories
                                    .get(&file.source.relative)
                                    .unwrap_or_default()
                                    .into();
                            }
                            true
                        }
                        categories::Action::Edit(path) => {
                            selected = categories::parent(path).to_owned();
                            name = categories::leaf(path).to_owned();
                            false
                        }
                    };
                    Panel::Categories(Box::new(categories::Editor {
                        data,
                        action,
                        selected,
                        name,
                        assign,
                        error: String::new(),
                    }))
                } else {
                    if !data.saved() {
                        data.values.on_pages = false;
                        if self.library.entries.is_empty() {
                            data.start_empty();
                        }
                    }
                    data.rules.categories_only = false;
                    Panel::Project(Box::new(panels::ProjectEditor::new(
                        data,
                        options::ProjectTab::Details,
                    )))
                }
            }
        });
    }

    fn sort_menu(&mut self, ui: &mut Ui) {
        let previous = self.order;
        controls::icon_menu(
            ui,
            Icon::Sort,
            &tr_format!(
                "Change sort order · Current order: {}",
                "Endre sortering · Sortert etter {}",
                previous.label()
            ),
            |ui| {
                controls::menu_style(ui, 200.);
                ui.weak(tr("Sort by", "Sorter etter"));
                for order in [
                    Sort::Reading,
                    Sort::Path,
                    Sort::Title,
                    Sort::Number,
                    Sort::Category,
                    Sort::Owner,
                    Sort::ValidFrom,
                    Sort::Review,
                ] {
                    if ui
                        .selectable_value(&mut self.order, order, order.label())
                        .clicked()
                    {
                        ui.close();
                    }
                }
                ui.weak(tr(
                    "Sorting only changes this view. Drag in Reading order.",
                    "Sortering endrer bare denne visningen. Dra i Leserekkefølge.",
                ));
                ui.separator();
                if ui
                    .button(tr(
                        "Copy Register as Markdown",
                        "Kopier register som Markdown",
                    ))
                    .on_hover_text(tr(
                        "Copy all visible rows in this order",
                        "Kopier alle synlige rader i denne rekkefølgen",
                    ))
                    .clicked()
                {
                    ui.ctx().copy_text(publish::register(
                        self.visible.iter().map(|&i| &self.library.entries[i]),
                    ));
                    self.notice =
                        tr_format!("Copied {} rows", "Kopierte {} rader", self.visible.len());
                    ui.close();
                }
            },
        );
        if self.order != previous {
            self.sort();
        }
    }

    fn search(&mut self, ui: &mut Ui) -> bool {
        let width = ui.available_width() - 31.;
        let field = egui::TextEdit::singleline(&mut self.search.query)
            .id(search_id())
            .hint_text(tr("Search text and documents", "Søk i tekst og dokumenter"))
            .margin(egui::Margin {
                left: 32,
                right: 8,
                top: 6,
                bottom: 6,
            })
            .desired_width(f32::INFINITY);
        let response = ui.add_sized(vec2(width, 30.), field).on_hover_text(tr(
            "Search document text and names",
            "Søk i dokumenttekst og navn",
        ));
        Icon::Search.draw(
            ui,
            response.rect.left_center() + vec2(16., 0.),
            secondary_ink(ui),
        );
        if std::mem::take(&mut self.search.focus) {
            response.request_focus()
        }
        let mut changed = response.changed();
        if !self.search.open && (response.has_focus() || changed || response.gained_focus()) {
            self.start_search();
            changed |= !self.search.query.is_empty();
        }
        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.close_search();
            response.surrender_focus();
            return false;
        }
        if self.search.open && changed && self.search.query.is_empty() {
            self.clear_results();
            changed = false;
        }
        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.step(!ui.input(|i| i.modifiers.shift));
            response.request_focus()
        }
        changed
    }

    fn filters(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        ui.spacing_mut().item_spacing.x = 5.;
        ui.spacing_mut().button_padding.x = 5.;
        // Reserve the filter icon before splitting the remaining label space.
        let leading = 30.;
        let width = ((ui.available_width() - 37. - leading) * 0.5).min(242.);
        ui.visuals_mut().widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::NONE;
        let managed = self.library.entries.iter().any(|e| e.fields.managed());
        let caption = |filter: Filter| filter.caption(&self.library);
        let mut status = egui::text::LayoutJob::default();
        status.append(
            caption(self.filter),
            27.,
            egui::TextFormat::simple(
                egui::TextStyle::Button.resolve(ui.style()),
                egui::Color32::PLACEHOLDER,
            ),
        );
        let response = ui
            .allocate_ui(vec2(width + leading, 24.), |ui| {
                egui::ComboBox::from_id_salt("status-filter")
                    .width(width + leading)
                    .icon(|ui, rect, _, _| Icon::Down.draw(ui, rect.center(), secondary_ink(ui)))
                    .truncate()
                    .selected_text(status)
                    .show_ui(ui, |ui| {
                        for f in [
                            Filter::All,
                            Filter::Due,
                            Filter::Changed,
                            Filter::Unassigned,
                            Filter::Overrides,
                            Filter::Labels,
                        ]
                        .into_iter()
                        .chain(Stage::ALL.map(Filter::Stage))
                        .filter(|f| managed || !matches!(f, Filter::Stage(_) | Filter::Changed))
                        {
                            changed |= ui
                                .selectable_value(&mut self.filter, f, caption(f))
                                .changed();
                        }
                    })
                    .response
            })
            .inner;
        Icon::Filter.draw(
            ui,
            response.rect.left_center() + vec2(16., 0.),
            secondary_ink(ui),
        );
        response.on_hover_text(tr_format!(
            "Filter documents · {}",
            "Filtrer dokumenter · {}",
            caption(self.filter)
        ));
        ui.allocate_ui(vec2(width, 24.), |ui| {
            egui::ComboBox::from_id_salt("folder-filter")
                .width(width)
                .icon(|ui, rect, _, _| Icon::Down.draw(ui, rect.center(), secondary_ink(ui)))
                .truncate()
                .selected_text(
                    self.folder
                        .as_deref()
                        .map(folder_name)
                        .unwrap_or(tr("All folders", "Alle mapper").into()),
                )
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut self.folder, None, tr("All folders", "Alle mapper"))
                        .changed();
                    for path in &self.folders {
                        changed |= ui
                            .selectable_value(
                                &mut self.folder,
                                Some(path.clone()),
                                folder_name(path),
                            )
                            .changed();
                    }
                })
                .response
                .on_hover_text(tr(
                    "Filter documents by folder",
                    "Filtrer dokumenter etter mappe",
                ));
        });
        self.sort_menu(ui);
        changed
    }

    fn list(&mut self, ui: &mut Ui) {
        let folder = self.root.as_ref().is_some_and(|path| path.is_dir());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if self.search.open {
                    tr("Search", "Søk")
                } else {
                    tr("Documents", "Dokumenter")
                })
                .heading()
                .size(17.),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.search.open
                    && ui
                        .button(tr("Back to list", "Tilbake til listen"))
                        .on_hover_text(tr("Close search (Esc)", "Avslutt søk (Esc)"))
                        .clicked()
                {
                    self.close_search();
                    ui.memory_mut(|m| m.surrender_focus(search_id()));
                }
            });
        });
        ui.add_space(3.);
        self.inventory_bar(ui);
        let search_changed = ui.horizontal(|ui| self.search(ui)).inner;
        if self.search.open {
            self.search_tools(ui, search_changed);
            return;
        }
        if ui.horizontal(|ui| self.filters(ui)).inner || search_changed {
            self.filter();
        }
        if folder {
            self.structure_tools(ui);
        }
        ui.separator();
        self.selection_tools(ui);
        self.document_rows(ui);
    }

    fn selection_tools(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let gaps = self.gaps(batch::Scope::Visible, false);
            let count = self.visible.len() + gaps.len();
            let mut all = count > 0
                && self.selection.marked.len() == self.visible.len()
                && gaps.iter().all(|g| g.marked);
            let partial = self.has_marks() && !all;
            if ui
                .add(
                    egui::Checkbox::new(
                        &mut all,
                        RichText::new(if !self.has_marks() {
                            tr_format!("Select all · {}", "Velg alle · {}", count)
                        } else {
                            crate::locale::tr_format!(
                                "{} selected",
                                "{} valgt",
                                self.checked_count()
                            )
                        })
                        .size(13.),
                    )
                    .indeterminate(partial),
                )
                .on_hover_text(tr(
                    "Select all visible documents",
                    "Velg alle synlige dokumenter",
                ))
                .changed()
            {
                self.clear_marks();
                if all {
                    self.mark_visible()
                }
            }
            if self.has_marks()
                && ui
                    .add(
                        Button::new(
                            RichText::new(tr("Clear", "Tøm"))
                                .color(secondary_ink(ui))
                                .size(12.),
                        )
                        .frame(false),
                    )
                    .on_hover_text(tr("Clear selection", "Fjern markering"))
                    .clicked()
            {
                self.clear_marks();
            }
        });
        ui.add_space(4.);
    }

    fn document_rows(&mut self, ui: &mut Ui) {
        if self.matches.is_empty()
            && self.library.inventory.gaps.is_empty()
            && (!self.desk.categories
                || self.tree.rows.is_empty()
                || !self.library.entries.is_empty())
        {
            ui.add_space(14.);
            if self.library.fixed().is_some() && self.library.entries.is_empty() {
                ui.label(tr(
                    "Choose New document, or add files to the folder and refresh. Click the count above to include them.",
                    "Velg Nytt dokument eller legg filer i mappen og oppdater. Klikk på antallet over for å ta dem med.",
                ));
            } else if self.library.entries.is_empty() {
                ui.label(tr("Create a Markdown document in Linje Writer, or add .md files to this folder and refresh.", "Opprett et Markdown-dokument i Linje Writer, eller legg til .md-filer i denne mappen og oppdater."));
            } else {
                ui.label(tr(
                    "No matching documents.",
                    "Ingen samsvarende dokumenter.",
                ));
                if ui.button(tr("Clear filters", "Tøm filtre")).clicked() {
                    self.search.query.clear();
                    self.filter = Filter::All;
                    self.folder = None;
                    self.category = None;
                    self.desk.folder = None;
                    self.filter()
                }
            }
            return;
        }
        let pending = self.pending_approvals();
        if pending > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.label(if pending == 1 {
                    tr("Needs approval", "Krever godkjenning").into()
                } else {
                    tr_format!("{pending} need approval", "{pending} krever godkjenning")
                });
                if ui
                    .button(tr("Review & Approve", "Gjennomgå og godkjenn"))
                    .on_hover_text(tr(
                        "Review the saved version before approving it for publication",
                        "Gjennomgå lagret versjon før du godkjenner den for publisering",
                    ))
                    .clicked()
                {
                    self.review_approvals(ui.ctx());
                }
            });
            ui.separator();
        }
        let nodes = self.tree_nodes();
        let row = 43.;
        let grouped = nodes.iter().any(|n| n.branch.is_some() || n.gap.is_some());
        let height = ui.available_height().max(row);
        let mut area = egui::ScrollArea::vertical()
            .id_salt("docs")
            .min_scrolled_height(row)
            .max_height(height)
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reveal)
            && let Some(index) = nodes
                .iter()
                .position(|n| n.file == self.selection.current && n.file.is_some())
        {
            area = area.vertical_scroll_offset(row_offset(ui, "docs", index, row));
        }
        let mut movement = None;
        let mut settings = None;
        area.show_rows(ui, row, nodes.len(), |ui, range| {
            let stride = row + ui.spacing().item_spacing.y;
            let top = ui.cursor().top() - range.start as f32 * stride;
            for pos in range {
                let node = &nodes[pos];
                if let Some(branch) = &node.branch {
                    self.branch_row(ui, branch, node.depth, row, &nodes);
                    continue;
                }
                if let Some(k) = node.gap {
                    let gap = &mut self.library.inventory.gaps[k];
                    ui.allocate_ui(egui::vec2(ui.available_width(), row), |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(node.depth as f32 * 10.);
                            let mark = ui.checkbox(&mut gap.marked, "");
                            let label = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "⚠ {} · {}",
                                            gap.problem.label(),
                                            gap.path.display()
                                        ))
                                        .color(chrome::ink(ui, "error")),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(gap.path.display().to_string());
                            mark.labelled_by(label.id);
                        });
                    });
                    continue;
                }
                let i = node.file.unwrap();
                let mut mark = self.selection.marked.contains(&i);
                let mut select = false;
                ui.push_id(i, |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), row),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add_space((node.depth as f32 * 14.).min(65.));
                            let hint = tr(
                                "Include in edits and exports",
                                "Ta med i redigering og eksport",
                            );
                            let include = ui.checkbox(&mut mark, "").on_hover_text(hint);
                            if include.changed() {
                                if mark {
                                    self.include_branch(i);
                                    self.selection.marked.insert(i);
                                } else {
                                    self.selection.marked.remove(&i);
                                }
                            }
                            let entry = &self.library.entries[i];
                            include.accessible_name(format!(
                                "{hint} · {} · {}",
                                entry.title,
                                entry.source.relative.display()
                            ));
                            let (rect, r) = ui.allocate_exact_size(
                                vec2(ui.available_width(), row),
                                egui::Sense::click_and_drag(),
                            );
                            if self.order == Sort::Reading && self.visible.contains(&i) {
                                r.dnd_set_drag_payload(order::Row(i));
                            }
                            let theme = chrome::theme(ui);
                            let painter = ui.painter();
                            let active = self.selection.current == Some(i) && !self.group_active();
                            if active || r.hovered() || r.has_focus() {
                                painter.rect_filled(
                                    rect,
                                    3,
                                    theme.color(if active { "selected" } else { "over" }),
                                );
                            }
                            let status = entry.status();
                            let ink = if entry.changed {
                                "error"
                            } else {
                                match entry.fields.status {
                                    Stage::Approved => "value",
                                    Stage::Review => "reference",
                                    _ => "muted",
                                }
                            };
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                status.into(),
                                egui::FontId::proportional(12.),
                                theme.color(ink),
                            );
                            job.wrap.max_width = rect.width() * 0.42;
                            job.wrap.max_rows = 1;
                            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                            let tag = egui::Align2::RIGHT_CENTER
                                .anchor_size(rect.right_center() - vec2(9., 0.), galley.size());
                            painter.galley(tag.min, galley, theme.color(ink));
                            let mut bounds = rect.shrink2(vec2(9., 2.));
                            bounds.max.x = tag.left() - 12.;
                            let text = painter.with_clip_rect(bounds.intersect(ui.clip_rect()));
                            let mut subtitle = entry.source.relative.display().to_string();
                            if matches!(
                                self.order,
                                Sort::Owner | Sort::Review | Sort::ValidFrom | Sort::Number
                            ) {
                                let p = &entry.fields;
                                let mut pieces = vec![];
                                for (order, value) in [
                                    (Sort::ValidFrom, &p.valid_from),
                                    (Sort::Review, &p.review_date),
                                ] {
                                    if !value.is_empty() && self.order == order {
                                        let date = format!(
                                            "{} {}",
                                            order.label(),
                                            library::display_date(value)
                                        );
                                        pieces.push(date);
                                    }
                                }
                                match self.order {
                                    Sort::Number => pieces.push(p.number.clone()),
                                    Sort::Owner => pieces.push(p.owner.clone()),
                                    _ => {}
                                }
                                pieces.push(subtitle);
                                subtitle = pieces
                                    .into_iter()
                                    .filter(|s| !s.is_empty())
                                    .collect::<Vec<_>>()
                                    .join("   ·   ");
                            }
                            for (y, content, font, tint) in [
                                (
                                    13.,
                                    entry.title.as_str(),
                                    egui::FontId::proportional(14.),
                                    "text",
                                ),
                                (
                                    31.,
                                    subtitle.as_str(),
                                    egui::FontId::proportional(12.),
                                    "muted",
                                ),
                            ] {
                                let mut job = egui::text::LayoutJob::simple_singleline(
                                    content.to_string(),
                                    font,
                                    theme.color(tint),
                                );
                                job.wrap.max_width = bounds.width();
                                job.wrap.max_rows = 1;
                                let galley = text.layout_job(job);
                                text.galley(
                                    egui::pos2(
                                        bounds.left(),
                                        rect.top() + y - galley.size().y / 2.,
                                    ),
                                    galley,
                                    theme.color(tint),
                                );
                            }
                            document_row(ui, &r, entry, active, status);
                            let on_status = entry.fields.managed()
                                && r.hover_pos()
                                    .is_some_and(|pos| tag.expand(5.).contains(pos));
                            select = r.clicked();
                            if r.double_clicked() || (select && on_status) {
                                settings =
                                    Some((on_status || entry.changed, on_status && entry.changed));
                            }
                            let hint = if on_status {
                                tr(
                                    "Click to review status and approval",
                                    "Klikk for å gjennomgå status og godkjenning",
                                )
                            } else {
                                tr(
                                    "Double-click for Properties · Drag in Reading order",
                                    "Dobbeltklikk for Egenskaper · Dra i Leserekkefølge",
                                )
                            };
                            r.on_hover_cursor(if on_status {
                                egui::CursorIcon::PointingHand
                            } else {
                                egui::CursorIcon::Grab
                            })
                            .on_hover_text(format!("{}\n{hint}", entry.source.path.display()));
                        },
                    )
                });
                if select {
                    self.include_branch(i);
                    self.selection.collective = false;
                    if self.selection.current != Some(i) {
                        self.select(Some(i));
                    }
                }
            }
            if self.order == Sort::Reading {
                movement = if grouped {
                    self.tree_drop(ui, top, stride, &nodes)
                } else {
                    order::drop_target(ui, top, stride, &self.visible)
                };
            }
        });
        if let Some((from, to)) = movement {
            if let Err(err) = self.move_document(from, to) {
                self.notice = tr_format!(
                    "Could not save reading order · {err}",
                    "Kunne ikke lagre leserekkefølgen · {err}"
                );
            }
        } else if let Some((_status, approve)) = settings {
            self.desk.properties = Some(true);
            self.desk.sections = options::Sections::with_open(3);
            // Keep other checkmarks intact when inspecting just the highlighted row.
            let mut c = Box::<update::Changes>::default();
            if self.selection_indices().ne(self.selection.current) {
                c.batch.scope = batch::Scope::Current;
            }
            if approve {
                c.status = Some(Stage::Approved);
                c.approval_date = Some(library::today());
            }
            if approve || c.batch.scope == batch::Scope::Current {
                self.panel = Some(Panel::Properties(c));
            }
        }
    }
}

fn reveal_label() -> &'static str {
    if cfg!(windows) {
        tr("Reveal in File Explorer", "Vis i Filutforsker")
    } else {
        tr("Reveal in Finder", "Vis i Finder")
    }
}

pub fn show_file(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("/usr/bin/open");
        if path.is_file() {
            cmd.arg("-R");
        }
        let _ = cmd.arg(path).status();
    }
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("explorer.exe");
        if path.is_file() {
            cmd.arg("/select,");
        }
        let _ = cmd.arg(path).spawn();
    }
}

#[cfg(test)]
mod project_tests {
    use super::*;
    use crate::tests::Folder;

    #[test]
    fn document_bar_leaves_space_between_titles_and_actions() {
        let folder = Folder::new("Document bar");
        folder.put("01.md", "# Document control");
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), Default::default());
        app.root = Some(folder.0.clone());
        app.library = folder.scan();
        app.filter();
        for (scale, dark) in [(1., false), (1.25, true), (1.5, false), (2., true)] {
            chrome::install(&ctx, dark);
            for title in [
                "Document control",
                "A very long document title with more words than fit in this toolbar",
            ] {
                app.library.entries[0].title = title.into();
                for width in [280., 407., 440., 490., 760.] {
                    let mut input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(width, 140.),
                        )),
                        ..Default::default()
                    };
                    input
                        .viewports
                        .entry(egui::ViewportId::ROOT)
                        .or_default()
                        .native_pixels_per_point = Some(scale);
                    let output =
                        ark_desktop::desktop::test_frame(&ctx, input, |ui| app.document_bar(ui));
                    assert_eq!(output.pixels_per_point, scale);
                    let find = |label: &str| {
                        output.shapes.iter().find_map(|s| {
                            let egui::Shape::Text(t) = &s.shape else {
                                return None;
                            };
                            t.galley
                                .text()
                                .starts_with(label)
                                .then(|| egui::Rect::from_min_size(t.pos, t.galley.size()))
                        })
                    };
                    let heading = find(title).expect("title");
                    let full = find("New document");
                    if width == 280. {
                        assert!(full.is_none(), "{scale} {width} {full:?}");
                    }
                    if width == 760. {
                        assert!(full.is_some());
                    }
                    let action = full
                        .or_else(|| find("Linje Writer"))
                        .expect("Writer actions");
                    assert!(
                        action.left() - heading.right() >= 14.,
                        "width {width}, scale {scale}, title {heading:?}, action {action:?}"
                    );
                    assert!(action.right() <= width);
                }
            }
        }
    }

    #[test]
    fn one_chapter_can_be_combined_with_inserted_pages() {
        let root = Folder::new("Book with inserts");
        let mut p = project::Project::open(&root.0).unwrap();
        assert!(!panels::ExportFormat::Combined.available(1, Some(&p)));
        p.rules.inserts.push(crate::inserts::Insert {
            path: "Budget.solve".into(),
            ..Default::default()
        });
        assert!(panels::ExportFormat::Combined.available(1, Some(&p)));
        assert!(!panels::ExportFormat::Combined.available(0, Some(&p)));
    }
    #[test]
    fn new_project_and_publication_only_changes_do_not_need_file_review() {
        let root = Folder::new("Empty project");
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), Default::default());
        app.root = Some(root.0.clone());
        app.edit_project(None);
        let Some(Panel::Project(mut editor)) = app.panel.take() else {
            panic!()
        };
        assert_eq!(
            editor.data.rules.style,
            Some(ark_desktop::document::DocumentStyle::Contemporary)
        );
        assert!(editor.data.rules.paper.is_some());
        assert_eq!(editor.data.rules.contents, Some(false));
        assert!(!editor.data.values.on_pages);
        editor.data.values.name = "Første bok".into();
        editor.data.rules.overview_title = "Register".into();
        editor.data.rules.landscape = Some(true);
        editor.prepare(&app.library).unwrap();
        assert!(editor.plan.is_none());
        editor.data.save().unwrap();
        let path = root.0.join("Kapittel én.md");
        library::create_markdown(&path, Some(&editor.data)).unwrap();
        let original = std::fs::read(&path).unwrap();
        app.library = root.scan();
        app.filter();
        assert!(app.selected().unwrap().layout.landscape);
        app.edit_project(None);
        let Some(Panel::Project(mut editor)) = app.panel.take() else {
            panic!()
        };
        editor.data.rules.publication.as_mut().unwrap().contents = true;
        editor.prepare(&app.library).unwrap();
        assert!(editor.plan.is_none());
        editor.data.save().unwrap();
        assert_eq!(std::fs::read(path).unwrap(), original);
        let reopened = root.scan();
        assert_eq!(reopened.project.unwrap().rules.overview_title, "Register");
        assert!(!reopened.entries[0].front.contents);
    }
}
