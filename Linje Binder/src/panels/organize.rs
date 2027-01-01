use super::*;
use crate::locale::{pick as tr, tr_format};

impl Studio {
    pub(super) fn categories_dialog(
        &mut self,
        ctx: &Context,
        editor: &mut categories::Editor,
        outcome: &mut DialogResult,
    ) {
        use categories::Action;
        let (heading, button) = match editor.action {
            Action::New => (
                tr("New Category", "Ny kategori"),
                tr("Create Category", "Opprett kategori"),
            ),
            Action::Assign => (
                tr("Assign Category", "Tilordne kategori"),
                tr("Assign", "Tilordne"),
            ),
            Action::Edit(_) => (
                tr("Edit Category", "Rediger kategori"),
                tr("Save Category", "Lagre kategori"),
            ),
        };
        let with_name = !matches!(editor.action, Action::Assign);
        let can_assign = self.selection.current.is_some();
        let selected = self.target_entries();
        let description = if selected.len() == 1 {
            tr_format!("Assign “{}”", "Tilordne «{}»", selected[0].title)
        } else {
            tr_format!(
                "Assign {} selected documents",
                "Tilordne {} valgte dokumenter",
                selected.len()
            )
        };
        let r = dialog::show(
            ctx,
            ("categories", heading),
            dialog::Size::Small,
            |ui| {
                ui.weak(tr("Categories group documents without moving files. Selecting a parent includes all its subcategories.", "Kategorier grupperer dokumenter uten å flytte filer. Valg av en overordnet kategori inkluderer alle underkategorier."));
            },
            0,
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    if !with_name {
                        ui.add(egui::Label::new(&description).truncate());
                    }
                    let empty = if with_name {
                        tr("Top level", "Øverste nivå")
                    } else if editor.data.rules.categories.follow_folders {
                        tr("Use folder name", "Bruk mappenavn")
                    } else {
                        tr("Uncategorized", "Uten kategori")
                    };
                    ui.label(if with_name {
                        tr("Parent category", "Overordnet kategori")
                    } else {
                        tr("Category", "Kategori")
                    });
                    egui::ComboBox::from_id_salt("category-path")
                        .width(ui.available_width())
                        .truncate()
                        .selected_text(if editor.selected.is_empty() {
                            empty
                        } else {
                            &editor.selected
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut editor.selected, String::new(), empty);
                            for (path, _) in &self.tree.rows {
                                if let Action::Edit(from) = &editor.action
                                    && categories::below(path, from)
                                {
                                    continue;
                                }
                                ui.selectable_value(&mut editor.selected, path.clone(), path);
                            }
                        });
                    if with_name {
                        ui.label(tr("Name", "Navn"));
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut editor.name)
                                    .desired_width(f32::INFINITY),
                            )
                            .changed()
                        {
                            editor.error.clear();
                        }
                        if can_assign && matches!(editor.action, Action::New) {
                            ui.checkbox(&mut editor.assign, &description);
                        }
                    }
                });
                editor.error.clone()
            },
            |ui, error| {
                let actions = (
                    ui.add(chrome::primary(button)).clicked(),
                    ui.button(tr("Cancel", "Avbryt")).clicked(),
                );
                self.drafts.footer_status(ui, &error, !error.is_empty());
                actions
            },
        );
        if r.inner.0 {
            match editor.save(&selected) {
                Ok(target) => {
                    if let Some(target) = target {
                        // A category may already contain other documents. Keep the
                        // assigned subset selected, including when it now spans folders.
                        if editor.assign && self.group_active() {
                            self.selection.marked.extend(&self.visible);
                            self.selection.collective = false;
                        }
                        self.category =
                            if target.is_empty() && editor.data.rules.categories.follow_folders {
                                None
                            } else {
                                Some(target)
                            };
                    }
                    self.desk.categories = true;
                    self.desk.flat = false;
                    self.desk.folder = None;
                    self.desk.collapsed.clear();
                    self.refresh(ctx);
                    outcome.done = true;
                }
                Err(e) => editor.error = e.to_string(),
            }
        } else {
            outcome.cancel = r.inner.1 || r.should_close();
        }
    }

    pub(super) fn folder_dialog(
        &mut self,
        ctx: &Context,
        name: &mut String,
        error: &mut String,
        outcome: &mut DialogResult,
    ) {
        let r = dialog::show(
            ctx,
            ("new-folder", tr("New Folder", "Ny mappe")),
            dialog::Size::Small,
            |_| {},
            0,
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    ui.label(tr(
                        "Name the new folder, then choose where to create it.",
                        "Gi den nye mappen et navn og velg hvor den skal opprettes.",
                    ));
                    if ui
                        .add(
                            egui::TextEdit::singleline(name)
                                .desired_width(f32::INFINITY)
                                .hint_text(tr("Folder name", "Mappenavn")),
                        )
                        .changed()
                    {
                        error.clear();
                    }
                });
                (!name.trim().is_empty(), error.clone())
            },
            |ui, (ok, error)| {
                let actions = (
                    ui.add_enabled(
                        ok,
                        chrome::primary(tr("Choose Location", "Velg plassering")),
                    )
                    .clicked(),
                    ui.button(tr("Cancel", "Avbryt")).clicked(),
                );
                self.drafts.footer_status(ui, &error, !error.is_empty());
                actions
            },
        );
        if r.inner.0 {
            if let Err(e) = template::safe_name(name) {
                *error = e.to_string()
            } else if let Some(parent) = native::batch_folder() {
                let folder = parent.join(name.as_str());
                match std::fs::create_dir(&folder) {
                    Ok(()) => {
                        self.open(ctx, folder);
                        outcome.done = true;
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                        *error = tr(
                            "That name is taken. Choose Open Project to open it.",
                            "Navnet er i bruk. Velg Åpne prosjekt for å åpne det.",
                        )
                        .into()
                    }
                    Err(e) => *error = e.to_string(),
                }
            }
        } else {
            outcome.cancel = r.inner.1 || r.should_close()
        }
    }

    pub(super) fn pick_dialog(
        &mut self,
        ctx: &Context,
        export: &mut bool,
        outcome: &mut DialogResult,
    ) {
        let batch = self.batch.as_mut().unwrap();
        let title = if *export {
            tr("Batch Export Files", "Eksporter flere filer")
        } else {
            tr("Batch Edit Files", "Rediger flere filer")
        };
        let mut add = vec![];
        let mut clear = false;
        let n = batch.entries.len();
        let r = dialog::show(
            ctx,
            ("pick", title),
            dialog::Size::Large,
            |ui| {
                if ui.button(tr("Add Files", "Legg til filer")).clicked() {
                    add = native::batch_files();
                }
                if ui
                    .button(tr("Add Folder", "Legg til mappe"))
                    .on_hover_text(tr(
                        "Include Markdown in all subfolders",
                        "Ta med Markdown i alle undermapper",
                    ))
                    .clicked()
                    && let Some(path) = native::existing_folder()
                {
                    add.push(path)
                }
                if ui
                    .add_enabled(
                        n > 0,
                        egui::Button::new(tr("Clear list", "Tøm listen")).frame(false),
                    )
                    .clicked()
                {
                    clear = true;
                }
                ui.label(crate::locale::tr_format!("{n} documents", "{n} dokumenter"));
            },
            0,
            |ui| {
                if batch.entries.is_empty() {
                    dialog::body_frame().show(ui, |ui| {
                ui.label(tr("Choose Markdown files from one or more folders, or drop them here.", "Velg Markdown-filer fra én eller flere mapper, eller slipp dem her."));
                ui.weak(tr("Folders include subfolders. This list is temporary and leaves recent projects unchanged.", "Mapper inkluderer undermapper. Listen er midlertidig og endrer ikke nylige prosjekter."));
            });
                }
                let mut remove = None;
                egui::ScrollArea::vertical()
                    .max_height(ui.clip_rect().height().max(160.))
                    .auto_shrink([false, true])
                    .show_rows(ui, 28., batch.entries.len(), |ui, range| {
                        for i in range {
                            let entry = &batch.entries[i];
                            ui.horizontal(|ui| {
                                if ui
                                    .small_button("×")
                                    .on_hover_text(tr("Remove from list", "Fjern fra listen"))
                                    .clicked()
                                {
                                    remove = Some(i)
                                }
                                let path = entry.source.path.display().to_string();
                                ui.add(
                                    egui::Label::new(format!(
                                        "{}  ·  {}",
                                        entry.source.path.file_name().unwrap().to_string_lossy(),
                                        path
                                    ))
                                    .truncate(),
                                )
                                .on_hover_text(path);
                            });
                        }
                    });
                if let Some(i) = remove {
                    batch.entries.remove(i);
                }
                for error in &batch.errors {
                    ui.label(error);
                }
                !batch.entries.is_empty()
            },
            |ui, ok| {
                let next = ui
                    .add_enabled(
                        ok,
                        chrome::primary(if *export {
                            tr("Export Options", "Eksportvalg")
                        } else {
                            tr("Properties", "Egenskaper")
                        }),
                    )
                    .clicked();
                let cancel = ui.button(tr("Cancel", "Avbryt")).clicked();
                if ui
                    .button(if *export {
                        tr("Switch to Editing", "Bytt til redigering")
                    } else {
                        tr("Switch to Export", "Bytt til eksport")
                    })
                    .clicked()
                {
                    *export = !*export;
                }
                (next, cancel)
            },
        );
        if clear {
            *batch = Library::default();
        } else if !add.is_empty() {
            self.begin(ctx, Work::Collect(add, *export));
            outcome.done = true;
        } else if r.inner.0 {
            self.panel = Some(if *export {
                Panel::export(None)
            } else {
                Panel::Properties(Box::default())
            });
            outcome.done = true;
        } else {
            outcome.cancel = r.inner.1 || r.should_close()
        }
    }
}
