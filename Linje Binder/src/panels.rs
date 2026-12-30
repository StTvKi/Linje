use super::*;
use crate::locale::{pick as tr, tr_format};
use ark_desktop::{dialog, guide, markdown};
use egui::{RichText, Ui};
use update::Changes;

mod export;
mod organize;
mod review;

// Track text input per form, independently of the current document or draft.
// Callers still check validity before enabling a write or review.
pub(super) fn editing(ui: &Ui, changed: bool) -> bool {
    let key = ui.layer_id().id.with("pending-validation");
    let mut pending = ui
        .data_mut(|d| d.remove_temp::<dialog::PendingEdit>(key))
        .unwrap_or_default();
    let active = pending.active(ui.ctx(), changed);
    if active {
        ui.data_mut(|d| d.insert_temp(key, pending));
    }
    active
}

pub struct ReviewPages {
    pub reload: bool,
    index: usize,
    result: Result<Preview, String>,
    view: PageView,
    sync: ScrollSync,
}
impl ReviewPages {
    pub(super) fn load(index: usize, result: io::Result<Preview>) -> Self {
        Self {
            index,
            reload: false,
            result: result.map_err(|e| e.to_string()),
            view: PageView::new("review-pages"),
            sync: ScrollSync::new(true),
        }
    }
    fn show(
        &mut self,
        ui: &mut Ui,
        ready: &[Source],
        load: impl Fn(&Source) -> io::Result<Preview>,
    ) {
        ui.horizontal(|ui| {
            if ready.len() > 1 {
                let mut index = self.index;
                if ui
                    .add_enabled(index > 0, egui::Button::new(tr("Previous", "Forrige")))
                    .clicked()
                {
                    index -= 1
                }
                ui.label(crate::locale::tr_format!(
                    "{} of {}",
                    "{} av {}",
                    self.index + 1,
                    ready.len()
                ));
                if ui
                    .add_enabled(
                        index + 1 < ready.len(),
                        egui::Button::new(tr("Next", "Neste")),
                    )
                    .clicked()
                {
                    index += 1
                }
                if index != self.index {
                    *self = Self::load(index, load(&ready[index]));
                }
            }
            ark_desktop::toolbar::zoom_controls(ui, &mut self.view.zoom, self.result.is_ok());
            let path = self
                .result
                .as_ref()
                .ok()
                .and_then(|p| p.combined_name.clone())
                .unwrap_or_else(|| ready[self.index].relative.display().to_string());
            ui.add(egui::Label::new(&path).truncate())
                .on_hover_text(path);
        });
        match &self.result {
            Err(message) => {
                dialog::report_error(ui, message);
                ui.weak(tr("Preview unavailable", "Forhåndsvisning utilgjengelig"));
            }
            Ok(preview) => {
                if let Some((_, summary)) = &preview.pagination_source {
                    ui.label(summary);
                }
                let added = preview.generated_titles.len();
                if added > 0 {
                    ui.collapsing(
                        tr_format!(
                            "Added chapter headings · {added}",
                            "Nye kapitteloverskrifter · {added}"
                        ),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("generated")
                                .max_height(80.)
                                .show_rows(ui, 20., added, |ui, range| {
                                    for title in &preview.generated_titles[range] {
                                        ui.add(egui::Label::new(title).truncate())
                                            .on_hover_text(title);
                                    }
                                });
                        },
                    );
                }
                if !preview.issues.is_empty() {
                    dialog::report_error(ui, &preview.problems());
                }
                let height = (ui.clip_rect().bottom() - ui.cursor().top() - 23.).max(140.);
                ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
                    self.view
                        .show(ui, &preview.paper, &mut self.sync, true, true)
                });
            }
        }
    }
}

mod project_editor;
pub use project_editor::ProjectEditor;

#[derive(Debug, Clone, Copy, PartialEq, Hash)]
pub enum Task {
    Search,
    Cells,
    Log,
    Table,
    Header,
    Footer,
}

pub enum Panel {
    Documents(Box<documents::Manager>),
    History(Box<history_ui::Browser>),
    Overview(Box<overview::Editor>),
    Settings,
    About(about::About),
    Help(Vec<markdown::Block>),
    NewFolder(String, String),
    NewProject(project_setup::NewProject, String),
    Project(Box<ProjectEditor>),
    Categories(Box<categories::Editor>),
    Pick(bool),
    Export {
        options: Box<publish::Export>,
        sections: options::Sections,
        beside: bool,
        order: Vec<usize>,
        preview: Option<Box<ReviewPages>>,
    },
    Properties(Box<Changes>),
    Task(Box<Changes>, Task),
    Review {
        pending: usize,
        renew: bool,
        renewal_day: String,
        renewal_name: String,
        project: Option<Box<ProjectEditor>>,
        ready: Vec<Source>,
        changes: Box<Changes>,
        messages: Vec<String>,
        page: usize,
        preview: Option<Box<ReviewPages>>,
    },
    Publish {
        drafts: bool,
        pattern: String,
        format: ark_desktop::pdf::Format,
    },
    Report(Report),
}
impl Panel {
    pub fn export(project: Option<&project::Project>) -> Self {
        let mut options = Box::<publish::Export>::default();
        if let Some(name) = project
            .map(|p| p.values.name.trim())
            .filter(|name| template::safe_name(name).is_ok())
        {
            options.alternate_pattern = name.replace('{', "{{");
        }
        Self::Export {
            options,
            sections: options::Sections::with_open(3),
            beside: false,
            order: vec![],
            preview: None,
        }
    }
    pub fn help() -> Self {
        let mut text = tr(
            include_str!("../help/user-guide.md"),
            include_str!("../help/user-guide-nb.md"),
        )
        .to_owned();
        if cfg!(windows) {
            text = text.replace("⇧⌘", "Ctrl+Shift+").replace('⌘', "Ctrl+");
        }
        Self::Help(markdown::parse(&text, None))
    }
}

const PER_PAGE: usize = 25;
fn page_buttons(ui: &mut Ui, count: usize, page: &mut usize) {
    if count <= PER_PAGE {
        return;
    }
    let pages = count.div_ceil(PER_PAGE);
    if ui
        .add_enabled(*page > 0, egui::Button::new(tr("Previous", "Forrige")))
        .clicked()
    {
        *page -= 1
    }
    ui.label(tr_format!(
        "Page {} of {pages}",
        "Side {} av {pages}",
        *page + 1
    ));
    if ui
        .add_enabled(*page + 1 < pages, egui::Button::new(tr("Next", "Neste")))
        .clicked()
    {
        *page += 1
    }
}

fn messages_ui(ui: &mut Ui, messages: &[String], page: usize) {
    message_rows(ui, messages, page, None);
}

fn message_rows(
    ui: &mut Ui,
    messages: &[String],
    page: usize,
    exports: Option<&std::collections::BTreeMap<usize, PathBuf>>,
) {
    for (i, message) in messages
        .iter()
        .enumerate()
        .skip(page * PER_PAGE)
        .take(PER_PAGE)
    {
        let (title, detail) = message.split_once('\n').unwrap_or((message, ""));
        if let Some(path) = exports.and_then(|paths| paths.get(&i)) {
            let filename = path.file_name().unwrap_or_default().to_string_lossy();
            ui.horizontal_wrapped(|ui| {
                if !detail.is_empty() {
                    ui.strong(title);
                    ui.weak("→");
                }
                if ui
                    .link(filename.as_ref())
                    .on_hover_text(tr_format!(
                        "Show in folder · {}",
                        "Vis i mappe · {}",
                        path.display()
                    ))
                    .clicked()
                {
                    ui::show_file(path);
                }
            });
            if let Some((_, warning)) = detail.split_once('\n') {
                ui.label(warning);
            }
            ui.separator();
            continue;
        }
        ui.add(egui::Label::new(RichText::new(title).strong()).wrap());
        if !detail.is_empty() {
            ui.indent(("report", ui.next_auto_id()), |ui| {
                for line in detail.lines() {
                    ui.add(egui::Label::new(line).wrap());
                }
            });
        }
        ui.separator();
    }
}

#[derive(Clone, Copy)]
pub(super) enum ExportFormat {
    Individual,
    Combined,
    Markdown,
}

impl ExportFormat {
    pub const ALL: [Self; 3] = [Self::Individual, Self::Combined, Self::Markdown];

    pub fn label(self) -> &'static str {
        match self {
            Self::Individual => tr("Individual PDFs", "Enkeltvise PDF-er"),
            Self::Combined => tr("Combined PDF", "Samlet PDF"),
            Self::Markdown => tr("Markdown Files", "Markdown-filer"),
        }
    }

    pub fn available(self, count: usize, project: Option<&project::Project>) -> bool {
        count > 0
            && (!matches!(self, Self::Combined)
                || count > 1
                || project.is_some_and(|p| !p.rules.inserts.is_empty()))
    }

    pub fn select(self, options: &mut publish::Export, beside: &mut bool) {
        options.markdown = matches!(self, Self::Markdown);
        let combined = matches!(self, Self::Combined);
        if options.combined != combined {
            std::mem::swap(&mut options.pattern, &mut options.alternate_pattern);
            options.combined = combined;
        }
        if options.combined {
            *beside = false;
        }
    }
}

#[derive(Default)]
struct DialogResult {
    project_settings: bool,
    done: bool,
    cancel: bool,
    review_approvals: bool,
    load: Vec<String>,
}

fn project_fields_button(ui: &mut egui::Ui) -> bool {
    ui.button(tr("Project Settings", "Prosjektinnstillinger"))
        .on_hover_text(tr(
            "Edit shared fields under General. Your document edits will be kept.",
            "Rediger felles felt under Generelt. Endringene i dokumentene beholdes som utkast.",
        ))
        .clicked()
}

fn job_dialog(ctx: &Context, job: &mut Job) {
    if let Some(warning) = &mut job.warning {
        use jobs::PdfKind;
        let batch = matches!(warning.kind, PdfKind::Batch | PdfKind::Package);
        let visible = warning.page;
        let response = dialog::show(
            ctx,
            (
                "pdf-warning",
                match warning.kind {
                    _ if warning.preflight => tr("PDF/X-4 preflight", "Trykkontroll for PDF/X-4"),
                    PdfKind::Combined => tr("Check the combined PDF", "Sjekk samlet PDF"),
                    PdfKind::Package => tr(
                        "Check this PDF before publishing",
                        "Sjekk denne PDF-en før publisering",
                    ),
                    _ => tr(
                        "Check this PDF before exporting",
                        "Sjekk denne PDF-en før eksport",
                    ),
                },
            ),
            dialog::Size::Small,
            |ui| {
                ui.add(egui::Label::new(&warning.name).truncate())
                    .on_hover_text(&warning.name);
                page_buttons(ui, warning.messages.len(), &mut warning.page);
            },
            visible,
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    if !warning.preflight || warning.messages.len() > 1 {
                        ui.label(tr(
                            "You can save the PDF as shown in the preview. Any missing images will be left out.",
                            "Du kan lagre PDF-en slik forhåndsvisningen viser. Manglende bilder utelates.",
                        ));
                    }
                    if warning.kind == PdfKind::Combined {
                        ui.weak(tr(
                            "This choice applies to all chapters in this PDF.",
                            "Valget gjelder alle kapitlene i denne PDF-en.",
                        ));
                    } else if batch {
                        ui.weak(tr(
                            "This choice applies to this file only. Files already saved will be kept.",
                            "Valget gjelder bare denne filen. Allerede lagrede filer beholdes.",
                        ));
                    }
                    ui.add_space(8.);
                    messages_ui(ui, &warning.messages, visible);
                });
            },
            |ui, ()| {
                let proceed = ui
                    .button(if warning.preflight && warning.messages.len() == 1 {
                        if warning.kind == PdfKind::Package {
                            tr("Publish", "Publiser")
                        } else {
                            tr("Export", "Eksporter")
                        }
                    } else if warning.kind == PdfKind::Package {
                        tr("Publish Anyway", "Publiser likevel")
                    } else {
                        tr("Export Anyway", "Eksporter likevel")
                    })
                    .clicked();
                let skip = batch && ui.button(tr("Skip File", "Hopp over fil")).clicked();
                let cancel = ui
                    .button(if batch {
                        tr("Stop", "Stopp")
                    } else {
                        tr("Back", "Tilbake")
                    })
                    .clicked();
                if ui.button(tr("Copy Report", "Kopier rapport")).clicked() {
                    ctx.copy_text(format!(
                        "{}\n\n{}",
                        warning.name,
                        warning.messages.join("\n")
                    ));
                }
                (proceed, skip, cancel)
            },
        );
        if response.should_close() || response.inner.2 {
            job.cancel();
        } else if response.inner.0 || response.inner.1 {
            job.answer(response.inner.0);
        }
        return;
    }
    let response = dialog::show(
        ctx,
        ("progress", job.title),
        dialog::Size::Small,
        |_| {},
        0,
        |ui| {
            dialog::body_frame().show(ui, |ui| {
                if job.total == 0 {
                    ui.label(tr_format!(
                        "{} documents found",
                        "Fant {} dokumenter",
                        job.progress()
                    ));
                } else {
                    ui.add(
                        egui::ProgressBar::new(job.progress() as f32 / job.total as f32).text(
                            crate::locale::tr_format!(
                                "{} of {} complete",
                                "{} av {} fullført",
                                job.progress(),
                                job.total
                            ),
                        ),
                    );
                }
                ui.weak(tr(
                    "Cancel stops after the current file.",
                    "Avbryt stopper etter gjeldende fil.",
                ));
            });
        },
        |ui, ()| ui.button(tr("Cancel", "Avbryt")).clicked(),
    );
    if response.inner || response.should_close() {
        job.cancel()
    }
}

impl Studio {
    pub fn dialog(&mut self, ctx: &Context) {
        if let Some(job) = &mut self.job {
            job_dialog(ctx, job);
            return;
        }
        if self.settings_over_form && self.drafts.prompt.is_none() && self.panel.is_some() {
            let mut result = DialogResult::default();
            self.settings_dialog(ctx, &mut result);
            self.settings_over_form = !result.done;
            return;
        }
        self.settings_over_form = false;
        if self.form_prompt(ctx) {
            return;
        }
        let Some(mut panel) = self.panel.take() else {
            return;
        };
        if let Panel::Export { options, order, .. } = &mut panel
            && order.is_empty()
        {
            let entries = if options.visible {
                self.edit_entries(batch::Scope::Visible)
            } else {
                self.target_entries()
            };
            *order = self.chapter_order(&entries);
        }
        self.drafts.start(&panel);
        let mut outcome = DialogResult::default();
        match &mut panel {
            Panel::Overview(editor) => (outcome.done, outcome.cancel) = editor.show(ctx, self),
            Panel::About(about) => outcome.done = about.show(ctx),
            Panel::Help(blocks) => {
                let r = dialog::show(
                    ctx,
                    (
                        "guide",
                        tr(
                            "Linje Binder User Guide",
                            "Brukerveiledning for Linje Binder",
                        ),
                    ),
                    dialog::Size::Large,
                    |_| {},
                    0,
                    |ui| guide::document(ui, blocks),
                    |ui, ()| ui.add(chrome::primary(tr("Done", "Ferdig"))).clicked(),
                );
                outcome.done = r.inner || r.should_close();
            }
            Panel::Documents(manager) => outcome.done = manager.show(ctx, self),
            Panel::History(browser) => outcome.done = browser.show(ctx, self),
            Panel::Settings => self.settings_dialog(ctx, &mut outcome),
            Panel::Categories(editor) => self.categories_dialog(ctx, editor, &mut outcome),
            Panel::Project(editor) => (outcome.done, outcome.cancel) = editor.show(ctx, self),
            Panel::NewProject(form, error) => {
                (outcome.done, outcome.cancel) = form.show(ctx, self, error)
            }
            Panel::NewFolder(name, error) => self.folder_dialog(ctx, name, error, &mut outcome),
            Panel::Pick(export) => self.pick_dialog(ctx, export, &mut outcome),
            Panel::Export { .. } => self.export_dialog(ctx, &mut panel, &mut outcome),
            Panel::Properties(_) => {
                self.panel = Some(panel);
                return;
            }
            Panel::Task(changes, task) => self.task_dialog(ctx, changes, task, &mut outcome),
            Panel::Review { .. } => self.review_dialog(ctx, &mut panel, &mut outcome),
            Panel::Publish {
                drafts,
                pattern,
                format,
            } => self.publish_dialog(ctx, drafts, pattern, format, &mut outcome),
            Panel::Report(report) => self.report_dialog(ctx, report, &mut outcome),
        }
        self.finish_dialog(ctx, panel, outcome);
    }
    fn finish_dialog(&mut self, ctx: &Context, panel: Panel, outcome: DialogResult) {
        let DialogResult {
            mut done,
            cancel,
            review_approvals,
            project_settings,
            load,
        } = outcome;
        if project_settings {
            self.edit_project_fields(ctx, panel);
            return;
        }
        self.request_images(ctx, load);
        self.checkpoint_form(&panel);
        use drafts::Prompt;
        let leave = if review_approvals {
            Some(Prompt::ReviewApprovals)
        } else if let Some(Panel::Pick(export)) = &self.panel {
            Some(Prompt::ChangeFiles(*export))
        } else {
            cancel.then_some(Prompt::Cancel)
        };
        if let Some(prompt) = leave {
            if self.drafts.dirty() {
                self.panel = None;
                self.drafts.prompt = Some(prompt);
                ctx.request_repaint();
                done = false;
            } else {
                self.drafts.finish(&mut self.notice);
                if review_approvals {
                    self.review_approvals(ctx)
                }
                done = true;
            }
        } else if done
            && matches!(
                panel,
                Panel::Overview(_)
                    | Panel::NewFolder(..)
                    | Panel::NewProject(..)
                    | Panel::Categories(_)
                    | Panel::Project(_)
            )
        {
            self.drafts.finish(&mut self.notice);
        }
        if !done {
            self.panel = Some(panel)
        } else {
            ctx.request_repaint();
        }
    }
    fn settings_dialog(&mut self, ctx: &Context, outcome: &mut DialogResult) {
        let before = (
            self.preferences.theme,
            self.preferences.locale,
            self.preferences.private_recent,
        );
        let r = dialog::show(
            ctx,
            (
                "settings",
                tr("Linje Binder Settings", "Innstillinger for Linje Binder"),
            ),
            dialog::Size::Large,
            |_| {},
            0,
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    use ark_desktop::preferences;
                    preferences::appearance(ui, &mut self.preferences.theme);
                    preferences::language_and_sharing(
                        ui,
                        &mut self.preferences.locale,
                        &mut self.live,
                        ark_desktop::native::Product::Studio,
                        self.root.as_deref(),
                    );
                    self.history_settings(ui);
                    preferences::section(ui, tr("Projects", "Prosjekter"));
                    let mut remember = !self.preferences.private_recent;
                    if ui
                        .checkbox(
                            &mut remember,
                            tr("Remember projects in the library", "Husk prosjekter i biblioteket"),
                        )
                        .changed()
                    {
                        self.preferences.private_recent = !remember;
                    }
                    if ui
                        .button(tr("Clear Project Library…", "Tøm prosjektbiblioteket…"))
                        .clicked() && native::studio_continue(
                            tr(
                                "Remove all shortcuts, including favorites and archived projects? Files stay on disk.",
                                "Fjerne alle snarveier, inkludert favoritter og arkiverte prosjekter? Filene blir liggende på disken.",
                            ),
                            tr("Clear Library","Tøm bibliotek"),
                        )
                    {
                        self.preferences.project_info.clear();
                        self.preferences.recent.clear();
                        self.preferences.project_names.clear();
                        self.recent = Default::default();
                        self.save_preferences();
                    }
                    #[cfg(windows)]
                    if ui
                        .button(tr("Forget Linje Writer Location", "Glem plassering av Linje Writer"))
                        .clicked()
                    {
                        self.preferences.linje = None;
                        self.save_preferences();
                    }
                });
            },
            |ui, ()| {
                let done = ui.add(chrome::primary(tr("Done", "Ferdig"))).clicked();
                dialog::footer_status(ui, "", false);
                done
            },
        );
        if before.1 != self.preferences.locale {
            self.preferences.locale.install();
            self.date = paper::today();
            self.refresh_preview();
            ctx.request_repaint();
        }
        if before.0 != self.preferences.theme {
            self.preferences.theme.apply(ctx);
        }
        if before
            != (
                self.preferences.theme,
                self.preferences.locale,
                self.preferences.private_recent,
            )
        {
            self.save_preferences();
        }
        outcome.done = r.inner || r.should_close() || matches!(self.panel, Some(Panel::History(_)));
        if outcome.done {
            ctx.data_mut(|d| d.remove::<(String, u64)>(egui::Id::unique("history-usage")));
        }
    }

    fn task_dialog(
        &mut self,
        ctx: &Context,
        changes: &mut Changes,
        task: &mut Task,
        outcome: &mut DialogResult,
    ) {
        if *task != Task::Search || changes.batch.scope != batch::Scope::Search {
            self.drafts.enter_task(changes);
        }
        let mut discard = false;
        let entries = self.edit_entries(changes.batch.scope);
        let can_edit_project = matches!(task, Task::Header | Task::Footer)
            && self.can_edit_project_fields(changes.batch.scope);
        let (id, title, size) = match task {
            Task::Search => (
                "search",
                tr("Find & replace", "Søk og erstatt"),
                dialog::Size::Small,
            ),
            Task::Cells => (
                "cells",
                tr("Edit by file", "Rediger per fil"),
                dialog::Size::Large,
            ),
            Task::Log => (
                "change-log",
                tr("Change log", "Endringslogg"),
                dialog::Size::Large,
            ),
            Task::Table => (
                "control-table",
                tr("Rows and labels", "Rader og etiketter"),
                dialog::Size::Large,
            ),
            Task::Header => (
                "document-header",
                tr("Header", "Topptekst"),
                dialog::Size::Small,
            ),
            Task::Footer => (
                "document-footer",
                tr("Footer", "Bunntekst"),
                dialog::Size::Small,
            ),
        };
        let managed = entries.iter().any(|e| changes.managed(&e.fields));
        if *task == Task::Cells {
            match (changes.batch.tab, managed) {
                (batch::Tab::Review, false) => changes.batch.switch(ctx, batch::Tab::Dates),
                (batch::Tab::Dates, true) => changes.batch.switch(ctx, batch::Tab::Review),
                _ => (),
            }
        }
        let mut tab = changes.batch.tab;
        let response = dialog::show(
            ctx,
            (id, title),
            size,
            |ui| {
                if entries.len() == 1 {
                    let path = entries[0].source.relative.display().to_string();
                    ui.add(egui::Label::new(&path).truncate())
                        .on_hover_text(path);
                } else {
                    ui.strong(crate::locale::tr_format!(
                        "{} files",
                        "{} filer",
                        entries.len()
                    ));
                }
                if *task == Task::Cells {
                    ui.separator();
                    batch::Editor::tabs(&mut tab, ui, managed);
                }
            },
            (changes.batch.tab, *task),
            |ui| {
                let mut ready = false;
                let mut hint = String::new();
                dialog::body_frame().show(ui, |ui| match task {
                    Task::Cells => {
                        let mut shared = changes.shared();
                        let library = self.batch.as_ref().unwrap_or(&self.library);
                        changes
                            .batch
                            .table(ui, &entries, &library.entries, &mut shared);
                        hint = tr(
                            "Cell edits take priority over shared values.",
                            "Celleendringer har prioritet over felles verdier.",
                        )
                        .into();
                    }
                    Task::Search => {
                        ready = search::replacement(ui, changes, &entries);
                        if !changes.find.is_empty() && changes.replacement.is_empty() {
                            hint = tr(
                                "An empty replacement deletes the matches.",
                                "Et tomt erstatningsfelt sletter treffene.",
                            )
                            .into();
                        }
                    }
                    Task::Log => {
                        if let Some(message) = change_log::show(ui, changes, &entries) {
                            dialog::report_error(ui, &message);
                        }
                    }
                    Task::Table => options::table_labels(ui, changes, &entries),
                    Task::Header | Task::Footer => {
                        let project = entries.first().is_some_and(|e| e.source.project.is_some());
                        options::edit_margin(
                            ui,
                            changes,
                            &entries,
                            *task == Task::Header,
                            project,
                            false,
                        );
                        let margin = if *task == Task::Header {
                            &changes.header
                        } else {
                            &changes.footer
                        };
                        if let Some(message) = margin.as_ref().and_then(|m| {
                            template::empty_project_field(
                                m,
                                changes,
                                &entries,
                                self.batch.is_some(),
                            )
                        }) {
                            hint = message;
                        }
                    }
                });
                (
                    (*task == Task::Search && changes.batch.scope == batch::Scope::Search)
                        .then_some(ready),
                    hint,
                )
            },
            |ui, (search, hint)| {
                if let Some(ready) = search {
                    let review = ui
                        .add_enabled(
                            ready,
                            chrome::primary(tr("Review Changes", "Se gjennom endringer")),
                        )
                        .clicked();
                    outcome.cancel = ui.button(tr("Cancel", "Avbryt")).clicked();
                    self.drafts.footer_status(ui, &hint, false);
                    return review;
                }
                let back = ui.add(chrome::primary(tr("Apply", "Bruk"))).clicked();
                discard = ui.button(tr("Cancel", "Avbryt")).clicked();
                if can_edit_project {
                    outcome.project_settings = project_fields_button(ui);
                }
                self.drafts.footer_status(ui, &hint, false);
                back
            },
        );
        changes.batch.switch(ctx, tab);
        if *task == Task::Search && changes.batch.scope == batch::Scope::Search {
            if response.inner {
                self.begin(
                    ctx,
                    Work::Review(self.edit_targets(changes), changes.clone()),
                );
            }
            outcome.cancel |= response.should_close();
            return;
        }
        if response.inner || discard || response.should_close() {
            self.drafts.leave_task(changes, response.inner);
            self.panel = Some(Panel::Properties(Box::new(changes.clone())));
            outcome.done = true;
        }
    }
}
