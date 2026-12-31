use super::*;
use crate::locale::{pick as tr, tr_format};

impl Studio {
    pub(super) fn review_dialog(
        &mut self,
        ctx: &Context,
        panel: &mut Panel,
        outcome: &mut DialogResult,
    ) {
        let Panel::Review {
            pending,
            renew,
            renewal_day,
            renewal_name,
            project,
            ready,
            changes,
            messages,
            page,
            preview,
        } = panel
        else {
            unreachable!()
        };
        let visible = *page;
        let showing = preview.is_some();
        let mut toggle = false;
        let mut use_project = false;
        let approval_only = changes.batch.scope == batch::Scope::Pending;
        let approvals = ready
            .iter()
            .filter(|source| changes.batch.status(&source.path, changes) == Some(Stage::Approved))
            .count();
        let confirm_renew = *renew;
        let mut preview_changes = changes.clone();
        let old_name = renewal_name.clone();
        if confirm_renew && library::valid_approver(renewal_name) {
            preview_changes.renew = Some((renewal_day.clone(), renewal_name.clone()));
        }
        let project_hint = if project.is_none()
            && !showing
            && (changes.header.is_some() || changes.footer.is_some())
        {
            let entries = self.edit_entries(changes.batch.scope);
            changes
                .header
                .iter()
                .chain(&changes.footer)
                .find_map(|margin| {
                    template::empty_project_field(margin, changes, &entries, self.batch.is_some())
                })
        } else {
            None
        };
        let offer_settings =
            project_hint.is_some() && self.can_edit_project_fields(changes.batch.scope);
        let can_approve = project_hint.is_none()
            && !approval_only
            && project.is_none()
            && ready.is_empty()
            && changes.status.is_none()
            && changes.batch.scope == batch::Scope::Selection
            && changes.batch.rows.is_empty()
            && self.pending_approvals() > 0;
        let label_conflicts = if !approval_only
            && project.is_none()
            && !changes.project_labels
            && changes.labels.is_none()
        {
            let only_rows = changes.batch.only_rows(&changes.shared());
            self.edit_entries(changes.batch.scope)
                .into_iter()
                .filter(|e| {
                    (!only_rows || changes.batch.rows.contains_key(&e.source.path))
                        && e.has_different_labels()
                })
                .count()
        } else {
            0
        };
        let r = dialog::show(
            ctx,
            (
                "review",
                if approval_only {
                    tr("Review for Approval", "Gjennomgå for godkjenning")
                } else if project.is_some() {
                    tr("Review Markdown Changes", "Gjennomgå Markdown-endringer")
                } else {
                    tr("Review Changes", "Se gjennom endringer")
                },
            ),
            if messages.len() <= 2 {
                dialog::Size::Small
            } else {
                dialog::Size::Large
            },
            |ui| {
                let omitted = self.gaps(changes.batch.scope, project.is_some()).len();
                if omitted > 0 {
                    ui.label(tr_format!(
                        "{} expected · {} available · {omitted} omitted",
                        "{} forventet · {} tilgjengelige · {omitted} utelatt",
                        messages.len(),
                        messages.len().saturating_sub(omitted)
                    ));
                }
                if ready.is_empty() {
                    ui.strong(tr("No files to update", "Ingen filer å oppdatere"));
                } else {
                    let caption = if messages.len() == 1 {
                        tr("1 file ready", "1 fil klar").to_owned()
                    } else {
                        tr_format!(
                            "{} of {} ready",
                            "{} av {} klare",
                            ready.len(),
                            messages.len()
                        )
                    };
                    Self::file_scope_menu(ui, &caption, ready.len(), |i| &ready[i]).on_hover_text(
                        tr(
                            "Show all files ready to update across all pages",
                            "Vis alle filer som er klare til oppdatering på tvers av sider",
                        ),
                    );
                    toggle = ui
                        .button(if showing {
                            tr("Show Changes", "Vis endringer")
                        } else {
                            tr("Preview Pages", "Forhåndsvis sider")
                        })
                        .clicked();
                }
                if !showing {
                    page_buttons(ui, messages.len(), page);
                }
                if *pending > 0 {
                    ui.end_row();
                    let label = if *pending == 1 {
                        tr(
                            "Renew approval for the changed file",
                            "Godkjenn den endrede filen på nytt",
                        )
                        .into()
                    } else {
                        tr_format!(
                            "Renew approval for {pending} changed files",
                            "Godkjenn {pending} endrede filer på nytt"
                        )
                    };
                    ui.checkbox(renew, label);
                    if *renew {
                        ui.label(tr_format!(
                            "Approval date · {renewal_day}",
                            "Godkjenningsdato · {renewal_day}"
                        ));
                        ui.end_row();
                        ui.label(tr("Approved by", "Godkjent av"));
                        ui.add(
                            egui::TextEdit::singleline(renewal_name)
                                .desired_width(240.)
                                .hint_text(tr(
                                    "Approver’s name (required)",
                                    "Navn på den som godkjenner (påkrevd)",
                                )),
                        );
                    } else {
                        ui.weak(
                            tr("Saving without renewal removes the previous approval name and date.", "Lagring uten ny godkjenning fjerner tidligere navn og godkjenningsdato."),
                        );
                    }
                } else if approval_only && !ready.is_empty() {
                    ui.end_row();
                    ui.label(tr_format!(
                        "Approved by · {}    Approval date · {}",
                        "Godkjent av · {}    Godkjenningsdato · {}",
                        changes.approved_by.as_deref().unwrap_or_default(),
                        changes.approval_date.as_deref().unwrap_or_default()
                    ));
                }
            },
            (visible, showing),
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    if let Some(pages) = preview {
                        let load = |source: &Source| {
                            Preview::proposed(source, &preview_changes, &self.date)
                        };
                        if pages.reload {
                            **pages = ReviewPages::load(pages.index, load(&ready[pages.index]));
                        }
                        if let Ok(p) = &pages.result {
                            ui.horizontal_wrapped(|ui| {
                                outcome.load =
                                    images::notice(ui, self.image_session(), p.urls.iter());
                            });
                        }
                        pages.show(ui, ready, load);
                        return;
                    }
                    use_project = review_labels(ui, label_conflicts);
                    if ready.is_empty() {
                        if can_approve {
                            ui.label(tr("This version needs a dated approval before publishing.", "Denne versjonen krever datert godkjenning før publisering."));
                            outcome.review_approvals = ui.button(tr("Review & Approve", "Gjennomgå og godkjenn")).clicked();
                        } else if offer_settings {
                            ui.label(tr(
                                "No files have been changed. Open Project Settings to fill in missing values, or choose Back to edit the document.",
                                "Ingen filer er endret. Åpne Prosjektinnstillinger for å fylle inn manglende verdier, eller velg Tilbake for å redigere dokumentet."
                            ));
                        } else if approval_only {
                            ui.label(tr("No files were approved. Check the messages below.", "Ingen filer ble godkjent. Sjekk meldingene nedenfor."));
                        } else {
                            ui.label(
                                tr("No files have been changed. Choose Back to edit your settings.", "Ingen filer er endret. Velg Tilbake for å redigere innstillingene."),
                            );
                        }
                    } else {
                        let count = approvals + if confirm_renew { *pending } else { 0 };
                        review_notice(
                            ui,
                            project.is_some(),
                            ready.len(),
                            (approvals > 0).then_some(count),
                        );
                    }
                    if let Some(hint) = &project_hint {
                        if !ready.is_empty() || self.batch.is_some() {
                            ui.weak(hint);
                        }
                        if offer_settings {
                            outcome.project_settings = project_fields_button(ui);
                        }
                    }
                    ui.separator();
                    messages_ui(ui, messages, visible);
                });
            },
            |ui, ()| {
                let actions = (
                    !ready.is_empty()
                        && ui
                            .add_enabled(
                                !confirm_renew || library::valid_approver(&old_name),
                                chrome::primary(&format!(
                                    "{} · {}",
                                    if approval_only {
                                        if ready.len() == 1 {
                                            tr("Approve", "Godkjenn")
                                        } else {
                                            tr(
                                                "Approve All Ready Files",
                                                "Godkjenn alle som er klare",
                                            )
                                        }
                                    } else if project.is_some() {
                                        if confirm_renew {
                                            tr(
                                                "Save Project, Update & Approve",
                                                "Lagre prosjekt, oppdater og godkjenn",
                                            )
                                        } else {
                                            tr(
                                                "Save Project & Update Files",
                                                "Lagre prosjekt og oppdater filer",
                                            )
                                        }
                                    } else if confirm_renew || approvals > 0 {
                                        tr("Update & Approve", "Oppdater og godkjenn")
                                    } else {
                                        tr("Update Files", "Oppdater filer")
                                    },
                                    ready.len()
                                )),
                            )
                            .clicked(),
                    ui.button(tr("Back", "Tilbake")).clicked(),
                    project.is_none() && ui.button(tr("Cancel", "Avbryt")).clicked(),
                );
                let hint = if showing && self.image_session().loading() {
                    tr("Loading external images…", "Laster eksterne bilder…")
                } else if ready.is_empty() {
                    tr("No changes saved", "Ingen endringer lagret")
                } else if project.is_some() {
                    tr("Project and Markdown files", "Prosjekt og Markdown-filer")
                } else {
                    tr("Markdown files only", "Bare Markdown-filer")
                };
                self.drafts.footer_status(ui, hint, false);
                actions
            },
        );
        if (confirm_renew != *renew || old_name != *renewal_name)
            && let Some(pages) = preview
        {
            pages.reload = true;
        }
        if showing && (r.should_close() || r.inner.1) {
            *preview = None;
            return;
        }
        if toggle {
            *preview = if showing {
                None
            } else {
                Some(Box::new(ReviewPages::load(
                    0,
                    Preview::proposed(&ready[0], &preview_changes, &self.date),
                )))
            };
        }
        if outcome.review_approvals {
            outcome.done = true;
        } else if use_project {
            let targets = self.edit_targets(changes);
            changes.project_labels = true;
            self.begin(ctx, Work::Review(targets, *changes.clone()));
        } else if r.inner.0 {
            let mut tx = match history::Transaction::update(
                ready,
                changes,
                project.as_ref().map(|e| &e.data),
            ) {
                Ok(t) => t,
                Err(e) => {
                    self.notice = e.to_string();
                    messages.insert(0, e.to_string());
                    *page = 0;
                    return;
                }
            };
            if let Some(editor) = project.as_mut()
                && let Err(e) = editor
                    .data
                    .save_in(Some(&mut tx))
                    .and_then(|_| editor.adopt(ready))
            {
                let _ = tx.finish();
                editor.error = e.to_string();
                self.panel = project.take().map(Panel::Project);
            } else {
                if *renew {
                    changes.renew = Some((renewal_day.clone(), renewal_name.clone()));
                }
                self.prepared = Some(tx);
                self.begin(ctx, Work::Update(std::mem::take(ready), *changes.clone()));
                if project.is_some() {
                    // Project settings were already saved, even if the file job fails.
                    self.drafts.finish(&mut self.notice);
                    if self.job.is_none() {
                        self.refresh(ctx);
                    }
                } else if self.job.is_none() && self.drafts.dirty() {
                    self.drafts.prompt = Some(drafts::Prompt::Resume);
                    self.drafts.error.clone_from(&self.notice);
                }
            }
            outcome.done = true;
        } else if project.is_some() && (r.inner.1 || r.should_close()) {
            self.panel = project.take().map(Panel::Project);
            outcome.done = true;
        } else if r.inner.1 {
            if label_conflicts > 0 {
                self.desk.sections = options::Sections::with_open(3);
            }
            self.panel = Some(if changes.batch.scope == batch::Scope::Search {
                Panel::Task(changes.clone(), Task::Search)
            } else {
                Panel::Properties(changes.clone())
            });
            outcome.done = true;
        } else {
            outcome.cancel = r.inner.2 || r.should_close();
        }
    }

    pub(super) fn report_dialog(
        &mut self,
        ctx: &Context,
        report: &mut Report,
        outcome: &mut DialogResult,
    ) {
        let visible = report.page;
        let r = dialog::show(
            ctx,
            ("results", &report.title),
            if report.messages.len() <= 5 {
                dialog::Size::Small
            } else {
                dialog::Size::Large
            },
            |ui| page_buttons(ui, report.messages.len(), &mut report.page),
            visible,
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    if report
                        .backups
                        .iter()
                        .any(|r| r.approval == update::Approval::Needed)
                    {
                        ui.label(
                            tr("Your changes are saved. Choose Done, then Review & Approve before publishing.", "Endringene er lagret. Velg Ferdig og deretter Gjennomgå og godkjenn før publisering."),
                        );
                        ui.separator();
                    }
                    message_rows(ui, &report.messages, visible, Some(&report.exports));
                });
            },
            |ui, ()| {
                let finish = ui.add(chrome::primary(tr("Done", "Ferdig"))).clicked();
                let restore = !report.backups.is_empty()
                    && ui
                        .add(
                            egui::Button::new(tr("Restore Originals…", "Gjenopprett originaler…"))
                                .frame(false),
                        )
                        .clicked();
                if let Some(folder) = &report.folder
                    && ui.button(tr("Show Folder", "Vis mappe")).clicked()
                {
                    ui::show_file(folder);
                }
                if ui.button(tr("Copy Report", "Kopier rapport")).clicked() {
                    ctx.copy_text(format!(
                        "{}\n\n{}",
                        report.title,
                        report.messages.join("\n\n")
                    ))
                }
                (
                    finish,
                    restore,
                    report.history && ui.button(tr("File History", "Filhistorikk")).clicked(),
                )
            },
        );
        if r.inner.2 {
            self.open_history(report.refresh);
            outcome.done = self.panel.is_some();
            return;
        }
        if r.inner.1
            && native::confirm_output(
                tr("Restore Originals?", "Gjenopprette originaler?"),
                tr(
                    "Restore the original Markdown for completed updates? Later edits and modified backups will be skipped.",
                    "Gjenopprette opprinnelig Markdown for fullførte oppdateringer? Senere endringer og endrede sikkerhetskopier hoppes over.",
                ),
            )
        {
            self.begin(ctx, Work::Restore(report.backups.clone()));
            outcome.done = self.job.is_some();
            if !outcome.done {
                report.messages.insert(0, self.notice.clone());
                report.page = 0;
            }
        } else if r.inner.0 || r.should_close() {
            if report.nothing_written && self.drafts.dirty() {
                self.drafts.prompt = Some(drafts::Prompt::Resume);
            } else if report.refresh {
                self.refresh(ctx)
            }
            outcome.done = true;
        }
    }
}

fn review_labels(ui: &mut Ui, conflicts: usize) -> bool {
    if conflicts == 0 {
        return false;
    }
    ui.label(if conflicts == 1 {
        tr(
            "One table uses different labels from the project.",
            "Én tabell har andre etiketter enn prosjektet.",
        )
        .to_owned()
    } else {
        tr_format!(
            "{conflicts} tables use different labels from the project.",
            "{conflicts} tabeller har andre etiketter enn prosjektet."
        )
    });
    let selected = ui
        .button(tr(
            "Review with Project Labels",
            "Gjennomgå med prosjektetiketter",
        ))
        .clicked();
    ui.weak(tr(
        "Compare the changes before updating files. Existing log entries stay intact.",
        "Sammenlign endringene før du oppdaterer filene. Eksisterende loggoppføringer beholdes.",
    ));
    selected
}

fn review_notice(ui: &mut Ui, project: bool, ready: usize, approved: Option<usize>) {
    if project {
        ui.label(tr(
            "Binder saves the project first. It then updates only the ready Markdown files.",
            "Binder lagrer prosjektet først. Deretter oppdateres bare Markdown-filene som er klare.",
        ));
    }
    ui.weak(tr("Binder backs up originals and skips files changed after review.", "Binder sikkerhetskopierer originalene og hopper over filer som er endret etter gjennomgangen."));
    ui.label(tr(
        "Save and close these files in other editors first.",
        "Lagre og lukk filene i andre redigeringsprogrammer først.",
    ));
    if let Some(count) = approved {
        ui.strong(tr_format!(
            "Approval selected for {count} of {ready} ready files.",
            "Godkjenning valgt for {count} av {ready} klare filer."
        ));
    }
}
