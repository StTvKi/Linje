use super::*;
use crate::locale::{pick as tr, tr_format};
fn resolve_format(format: ark_desktop::pdf::Format) -> Option<ark_desktop::pdf::Profile> {
    match format.resolve() {
        Ok(value) => value,
        Err(error) => {
            native::document_message(tr("PDF export", "PDF-eksport"), &error.to_string());
            None
        }
    }
}
fn export_options(
    ui: &mut Ui,
    options: &mut publish::Export,
    beside: &mut bool,
    order: &mut [usize],
    sections: &mut options::Sections,
    entries: &[&Entry],
    day: &str,
) {
    let formats = ui.horizontal_wrapped(|ui| {
        for format in ExportFormat::ALL {
            let selected = match format {
                ExportFormat::Individual => !options.markdown && !options.combined,
                ExportFormat::Combined => options.combined,
                ExportFormat::Markdown => options.markdown,
            };
            if format.available(
                entries.len(),
                entries.first().and_then(|e| e.source.project.as_deref()),
            ) && ui.selectable_label(selected, format.label()).clicked()
            {
                format.select(options, beside);
            }
        }
        if !options.markdown {
            ui.separator();
            options.format.choices(ui);
        }
    });
    if options.combined {
        chrome::section(
            ui,
            &tr_format!("Chapters · {}", "Kapitler · {}", order.len()),
        );
        ui.weak(tr(
            "Starts in reading order. Move chapters here for this PDF only.",
            "Starter i leserekkefølge. Flytt kapitler her bare for denne PDF-en.",
        ));
        if let Some(p) = entries.first().and_then(|e| e.source.project.as_deref()) {
            for item in &p.rules.inserts {
                if item.before.is_empty() {
                    ui.weak(tr_format!("End · {}", "Bakerst · {}", item.path));
                } else if entries
                    .iter()
                    .any(|e| e.source.relative == std::path::Path::new(&item.before))
                {
                    ui.weak(tr_format!(
                        "{} before {}",
                        "{} før {}",
                        item.path,
                        item.before
                    ));
                }
            }
        }
        egui::ScrollArea::vertical()
            .id_salt("chapter-order")
            // At compact widths the format choices wrap to a second line.
            // Keep the following document controls within reach.
            .max_height(
                (112. - (formats.response.rect.height() - ui.spacing().interact_size.y).max(0.))
                    .max(68.),
            )
            .show_rows(ui, 24., order.len(), |ui, rows| {
                for pos in rows {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(pos > 0, egui::Button::new("↑"))
                            .on_hover_text(tr("Move up", "Flytt opp"))
                            .clicked()
                        {
                            order.swap(pos, pos - 1);
                        }
                        if ui
                            .add_enabled(pos + 1 < order.len(), egui::Button::new("↓"))
                            .on_hover_text(tr("Move down", "Flytt ned"))
                            .clicked()
                        {
                            order.swap(pos, pos + 1);
                        }
                        let path = entries[order[pos]].source.relative.display().to_string();
                        ui.add(
                            egui::Label::new(format!(
                                "{}  ·  {}  ·  {path}",
                                pos + 1,
                                entries[order[pos]].title
                            ))
                            .truncate(),
                        )
                        .on_hover_text(format!("{}\n{path}", entries[order[pos]].title));
                    });
                }
            });
    }
    let extension = options.extension();
    let first = if options.combined {
        entries[order[0]]
    } else {
        entries[0]
    };
    options::filename(
        ui,
        &mut options.pattern,
        Some(first),
        extension,
        day,
        options.combined,
    );
    if !options.combined {
        ui.checkbox(
            beside,
            tr(
                "Save beside each original",
                "Lagre ved siden av hver original",
            ),
        );
    } else {
        ui.separator();
        let project = first.source.project.as_deref();
        let defaults = project.and_then(|p| p.rules.publication.as_ref());
        let initial = first.front.book_defaults();
        let mut front = options
            .front
            .as_ref()
            .or(defaults)
            .unwrap_or(&initial)
            .clone();
        if options.front.is_none() && defaults.is_none() {
            if let Some(contents) = options.layout.contents {
                front.contents = contents;
            }
            if let Some(depth) = options.layout.contents_depth {
                front.contents_depth = depth;
            }
        }
        ui.horizontal_wrapped(|ui| {
            chrome::section(
                ui,
                tr("Title page & contents", "Forside og innholdsfortegnelse"),
            );
            let origin = if defaults.is_some() {
                tr("project", "prosjektet")
            } else {
                tr("first chapter", "første kapittel")
            };
            if options.front.is_some() {
                if ui
                    .link(tr_format!("Reset to {origin}", "Tilbakestill til {origin}"))
                    .clicked()
                {
                    options.front = None;
                    front = defaults.unwrap_or(&initial).clone();
                    ui.ctx().request_repaint();
                }
            } else {
                ui.weak(tr_format!("From {origin}", "Fra {origin}"));
            }
        });
        let before = front.clone();
        let mut layout = first.layout.clone();
        layout.paper = options.layout.paper.unwrap_or(layout.paper);
        layout.landscape = options.layout.landscape.unwrap_or(layout.landscape);
        let scope = entries
            .iter()
            .map(|entry| &entry.source.path)
            .collect::<Vec<_>>();
        ui.push_id(("export-cover", scope), |ui| {
            front.show(
                ui,
                project.map(|p| &p.values),
                [
                    options
                        .layout
                        .header
                        .as_ref()
                        .or_else(|| {
                            project
                                .and_then(|p| p.rules.header.as_ref())
                                .filter(|m| publication::has_text(m))
                        })
                        .unwrap_or(&first.header),
                    options
                        .layout
                        .footer
                        .as_ref()
                        .or_else(|| {
                            project
                                .and_then(|p| p.rules.footer.as_ref())
                                .filter(|m| publication::has_text(m))
                        })
                        .unwrap_or(&first.footer),
                ],
                project.map(|p| p.path.as_path()),
                &layout,
                options.layout.style.unwrap_or(first.style),
            );
        });
        if front != before {
            options.front = Some(front);
        }
        ui.separator();
        ui.weak(tr_format!("Layout starts with {} · {}. Each chapter keeps its own header and footer.", "Sideoppsettet starter med {} · {}. Hvert kapittel beholder egen topptekst og bunntekst.",
            first.style.label(),
            first.size.label()
        ));
    }
    if options.markdown {
        ui.weak(tr("Copies include the original Markdown and metadata. Keep relative images and links beside the copies.", "Kopiene inneholder opprinnelig Markdown og metadata. Behold relative bilder og lenker ved kopiene."));
    } else {
        ui.weak(tr(
            "Layout changes apply only to this export.",
            "Endringer i oppsett gjelder bare denne eksporten.",
        ));
        options::layout(
            ui,
            &mut options.layout,
            sections,
            entries,
            options.combined.then_some(first),
        );
    }
    let display = if options.combined {
        std::slice::from_ref(&first)
    } else {
        entries
    };
    options::filename_preview(ui, &mut options.pattern, display, extension, day, *beside);
}

impl Studio {
    pub(super) fn export_dialog(
        &mut self,
        ctx: &Context,
        panel: &mut Panel,
        outcome: &mut DialogResult,
    ) {
        let Panel::Export {
            options,
            sections,
            beside,
            order,
            preview,
        } = panel
        else {
            unreachable!()
        };
        let entries = if options.visible {
            self.edit_entries(batch::Scope::Visible)
        } else {
            self.target_entries()
        };
        let count = entries.len();
        if count == 0 {
            self.notice = tr(
                "No available files in this selection.",
                "Ingen tilgjengelige filer i utvalget.",
            )
            .into();
            outcome.cancel = true;
            return;
        }
        if order.len() != entries.len() {
            *order = self.chapter_order(&entries);
        }
        let ordered = |sequence: &[usize]| {
            sequence
                .iter()
                .map(|&i| entries[i].source.clone())
                .collect::<Vec<_>>()
        };
        if let Some(p) = preview
            && p.reload
        {
            let result = if options.combined {
                options.book(&ordered(order), &self.date, |_| true)
            } else {
                options.preview(&entries[p.index].source, &self.date)
            };
            **p = ReviewPages::load(p.index, result);
        }
        let showing = preview.is_some();
        let pdf = !options.markdown;
        let scope = if self.batch.is_some() {
            crate::locale::tr_format!("{count} files", "{count} filer")
        } else if options.visible {
            tr_format!(
                "Visible documents · {count}",
                "Synlige dokumenter · {count}"
            )
        } else if self.has_marks() {
            tr_format!("Checked files · {count}", "Avkryssede filer · {count}")
        } else {
            self.scope_caption()
        };
        let missing = self.gaps(
            if options.visible {
                batch::Scope::Visible
            } else {
                batch::Scope::Selection
            },
            false,
        );
        let outside = if self.batch.is_none() {
            self.library.entries.len().saturating_sub(count)
        } else {
            0
        };
        let mut toggle = false;
        let r = dialog::show(
            ctx,
            ("export", tr("Export Files", "Eksporter filer")),
            dialog::Size::Large,
            |ui| {
                if entries.iter().any(|e| e.fields.managed()) {
                    ui.label(tr_format!(
                        "{scope}  ·  All statuses",
                        "{scope}  ·  Alle statuser"
                    ));
                } else {
                    ui.label(&scope);
                }
                if outside > 0 {
                    ui.weak(tr_format!(
                        "Outside this export · {outside}",
                        "Utenfor eksporten · {outside}"
                    ));
                }
                if pdf {
                    outcome.load = images::notice(
                        ui,
                        self.image_session(),
                        entries.iter().flat_map(|e| e.urls.iter()),
                    );
                    toggle = ui
                        .button(if showing {
                            tr("Show Settings", "Vis innstillinger")
                        } else {
                            tr("Preview Pages", "Forhåndsvis sider")
                        })
                        .clicked();
                }
            },
            showing,
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    if let Some(pages) = preview {
                        let sources = if options.combined {
                            vec![entries[order[0]].source.clone()]
                        } else {
                            entries.iter().map(|e| e.source.clone()).collect()
                        };
                        pages.show(ui, &sources, |source| options.preview(source, &self.date));
                    } else {
                        export_options(ui, options, beside, order, sections, &entries, &self.day);
                    }
                });
                (
                    (!pdf || !self.image_session().loading())
                        && !options.pattern.trim().is_empty()
                        && (!options.combined || preview.as_ref().is_none_or(|p| p.result.is_ok())),
                    *beside,
                    options.combined,
                )
            },
            |ui, (ok, save_beside, combined)| {
                let action = if combined {
                    if save_beside {
                        tr_format!("Combine {count} chapters", "Slå sammen {count} kapitler")
                    } else {
                        tr_format!(
                            "Choose Folder · {count} chapters",
                            "Velg mappe · {count} kapitler"
                        )
                    }
                } else if save_beside {
                    tr_format!("Export · {count}", "Eksporter · {count}")
                } else {
                    tr_format!("Choose Folder · {count}", "Velg mappe · {count}")
                };
                let actions = (
                    ui.add_enabled(ok, chrome::primary(&action)).clicked(),
                    ui.button(tr("Cancel", "Avbryt")).clicked(),
                    self.batch.is_some() && ui.button(tr("Change Files", "Bytt filer")).clicked(),
                );
                let mut message = String::new();
                if !missing.is_empty() {
                    message = tr_format!(
                        "Missing and excluded · {}",
                        "Mangler og utelates · {}",
                        missing.len()
                    );
                    for gap in &missing {
                        message.push('\n');
                        message.push_str(&gap.path.display().to_string());
                    }
                }
                let error = !message.is_empty();
                if !error && pdf && self.image_session().loading() {
                    message = tr("Loading external images…", "Laster eksterne bilder…").into();
                }
                self.drafts.footer_status(ui, &message, error);
                actions
            },
        );
        if showing && r.should_close() {
            *preview = None;
            return;
        }
        if toggle {
            *preview = if showing {
                None
            } else {
                let result = if options.combined {
                    options.book(&ordered(order), &self.date, |_| true)
                } else {
                    options.preview(&entries[0].source, &self.date)
                };
                Some(Box::new(ReviewPages::load(0, result)))
            };
        }
        if r.inner.0 {
            let Some(profile) = resolve_format(if pdf {
                options.format
            } else {
                Default::default()
            }) else {
                return;
            };
            let parent = if *beside {
                None
            } else {
                native::batch_folder()
            };
            if *beside || parent.is_some() {
                let targets = if options.combined {
                    ordered(order)
                } else {
                    entries.iter().map(|e| e.source.clone()).collect()
                };
                let single_pdf = pdf && (options.combined || targets.len() == 1);
                *preview = None;
                let mut job = options.clone();
                job.profile = profile;
                self.begin(ctx, Work::Export(targets, parent, job));
                // Keep the current settings and chapter order for Back.
                outcome.done = self.job.is_some() && !single_pdf;
            }
        } else if r.inner.2 {
            self.panel = Some(Panel::Pick(true));
            outcome.done = true;
        } else {
            outcome.cancel = r.inner.1 || r.should_close();
        }
    }

    pub(super) fn publish_dialog(
        &mut self,
        ctx: &Context,
        drafts: &mut bool,
        pattern: &mut String,
        format: &mut ark_desktop::pdf::Format,
        outcome: &mut DialogResult,
    ) {
        let pending = self.pending_approvals();
        let mut indices: Vec<_> = self.selection_indices().collect();
        let count = self
            .batch
            .as_ref()
            .map_or(indices.len(), |b| b.entries.len());
        self.sort_by(&mut indices, Sort::Reading);
        let r = dialog::show(
            ctx,
            ("publish", tr("Project Package", "Prosjektpakke")),
            dialog::Size::Large,
            |ui| {
                ui.label(tr_format!(
                    "{}  ·  Dated folder with PDFs and linked index in reading order",
                    "{}  ·  Datert mappe med PDF-er og lenket indeks i leserekkefølge",
                    self.scope_caption()
                ));
            },
            0,
            |ui| {
                let mut included = 0;
                dialog::body_frame().show(ui, |ui| {
                    format.show(ui);
                    included = self.package_files(ui, &indices, pattern, drafts, pending, outcome);
                });
                included
            },
            |ui, items| {
                let choose = ui
                    .add_enabled(
                        items > 0 && !self.images.loading(),
                        chrome::primary(tr("Choose Folder", "Velg mappe")),
                    )
                    .clicked();
                let cancel = ui.button(tr("Cancel", "Avbryt")).clicked();
                let included = crate::locale::tr_format!(
                    "{items} of {count} included",
                    "{items} av {count} inkludert"
                );
                let hint = if self.images.loading() {
                    tr("Loading external images…", "Laster eksterne bilder…")
                } else {
                    &included
                };
                self.drafts.footer_status(ui, hint, false);
                (choose, cancel)
            },
        );
        if outcome.review_approvals {
            outcome.done = true;
        } else if r.inner.0
            && let Some(profile) = resolve_format(*format)
            && let Some(parent) = native::batch_folder()
        {
            self.begin(
                ctx,
                Work::Publish(
                    indices
                        .into_iter()
                        .filter_map(|i| {
                            let e = &self.library.entries[i];
                            e.fields
                                .can_publish(e.changed, *drafts)
                                .then(|| e.source.clone())
                        })
                        .collect(),
                    parent,
                    *drafts,
                    pattern.clone(),
                    profile,
                ),
            );
            outcome.done = self.job.is_some();
        } else {
            outcome.cancel = r.should_close() || r.inner.1;
        }
    }

    fn package_files(
        &self,
        ui: &mut Ui,
        indices: &[usize],
        pattern: &mut String,
        drafts: &mut bool,
        pending: usize,
        outcome: &mut DialogResult,
    ) -> usize {
        let first = indices
            .iter()
            .map(|&i| &self.library.entries[i])
            .find(|e| e.fields.can_publish(e.changed, *drafts));
        options::filename(ui, pattern, first, "pdf", &self.day, false);
        let included = indices
            .iter()
            .map(|&i| &self.library.entries[i])
            .filter(|e| e.fields.can_publish(e.changed, *drafts))
            .collect::<Vec<_>>();
        options::filename_preview(ui, pattern, &included, "pdf", &self.day, false);
        if indices
            .iter()
            .any(|&i| self.library.entries[i].fields.managed())
        {
            ui.checkbox(
                drafts,
                tr(
                    "Include drafts and documents in review",
                    "Ta med utkast og dokumenter til gjennomgang",
                ),
            );
            if pending > 0 {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr_format!(
                        "Excluded until approved · {pending}",
                        "Utelatt frem til godkjenning · {pending}"
                    ));
                    outcome.review_approvals = ui
                        .button(tr("Review & Approve", "Gjennomgå og godkjenn"))
                        .clicked();
                });
            }
            ui.weak(tr("Approved files are included. Archived files and files awaiting renewed approval are excluded.", "Godkjente filer tas med. Arkiverte filer og filer som venter på ny godkjenning utelates."));
        }
        ui.horizontal_wrapped(|ui| {
            outcome.load = images::notice(
                ui,
                &self.images,
                indices
                    .iter()
                    .map(|&i| &self.library.entries[i])
                    .filter(|e| e.fields.can_publish(e.changed, *drafts))
                    .flat_map(|e| e.urls.iter()),
            );
        });
        ui.label(tr(
            "Binder checks images, calculations, diagrams and margins.",
            "Binder sjekker bilder, beregninger, diagrammer og marger.",
        ));
        ui.separator();
        let included = indices
            .iter()
            .filter(|&&i| {
                let e = &self.library.entries[i];
                e.fields.can_publish(e.changed, *drafts)
            })
            .count();
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .max_height((ui.clip_rect().bottom() - ui.cursor().top() - 16.).max(160.))
            .show_rows(ui, 21., indices.len(), |ui, range| {
                for pos in range {
                    let e = &self.library.entries[indices[pos]];
                    let eligible = e.fields.can_publish(e.changed, *drafts);
                    ui.horizontal(|ui| {
                        options::column(ui, 78., |ui| {
                            if eligible {
                                ui.label(tr("Included", "Inkludert"))
                            } else {
                                ui.weak(tr("Excluded", "Utelatt"))
                            }
                        });
                        let mut text = e.source.relative.display().to_string();
                        if e.fields.managed() {
                            text.push_str(&format!(" · {}", e.status()));
                        } else if !eligible {
                            text.push_str(tr(" · Archived", " · Arkivert"));
                        }
                        ui.add(egui::Label::new(&text).truncate())
                            .on_hover_text(text);
                    });
                }
            });

        included
    }
}
