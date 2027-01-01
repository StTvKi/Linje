//! Local form recovery. Only editable inputs and the selection travel across
//! launches. Jobs, approved results and permission to fetch images never do.
use super::*;
use crate::locale::{pick as tr, tr_format};
use ark_desktop::{dialog, document::Recovery, file_io::Revision};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Form {
    Edit(Box<update::Changes>),
    Project {
        data: Box<(project::Values, project::Rules)>,
        tab: options::ProjectTab,
    },
    Category {
        action: categories::Action,
        name: String,
        selected: String,
        assign: bool,
    },
    Export(Box<publish::Export>, bool, Vec<usize>),
    Package(
        bool,
        String,
        #[serde(default, deserialize_with = "publish::restore_format")] ark_desktop::pdf::Format,
    ),
    Overview(overview::Options),
    Folder(String),
    NewProject(project_setup::NewProject),
}

impl Form {
    fn capture(panel: &Panel) -> Option<Self> {
        Some(match panel {
            Panel::Task(c, _) | Panel::Properties(c) => {
                let mut input = c.clone();
                *input.batch = c.batch.draft();
                Self::Edit(input)
            }
            Panel::Project(e) => Self::Project {
                data: Box::new((e.data.values.clone(), e.data.rules.clone())),
                tab: e.tab,
            },
            Panel::Categories(e) => Self::Category {
                action: e.action.clone(),
                name: e.name.clone(),
                selected: e.selected.clone(),
                assign: e.assign,
            },
            Panel::Export {
                options,
                beside,
                order,
                ..
            } => {
                let sequence = if order.iter().copied().eq(0..order.len()) {
                    vec![]
                } else {
                    order.clone()
                };
                Self::Export(options.clone(), *beside, sequence)
            }
            Panel::Publish {
                drafts,
                pattern,
                format,
            } => Self::Package(*drafts, pattern.clone(), *format),
            Panel::Overview(e) => Self::Overview(e.options.clone()),
            Panel::NewProject(form, _) => Self::NewProject(form.clone()),
            Panel::NewFolder(name, _) => Self::Folder(name.clone()),
            _ => return None,
        })
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Edit(c) if c.batch.scope == batch::Scope::Pending => {
                tr("Review & Approve", "Gjennomgå og godkjenn")
            }
            Self::Edit(c) if c.batch.scope == batch::Scope::Search => {
                tr("Find & replace", "Søk og erstatt")
            }
            Self::Edit(_) => tr("Properties", "Egenskaper"),
            Self::Project { .. } => tr("Project Settings", "Prosjektinnstillinger"),
            Self::Category { .. } => tr("Categories", "Kategorier"),
            Self::Export(..) => tr("Export Files", "Eksporter filer"),
            Self::Package(..) => tr("Project Package", "Prosjektpakke"),
            Self::Overview(_) => tr("Project Overview", "Prosjektoversikt"),
            Self::NewProject(_) => tr("New Project", "Nytt prosjekt"),
            Self::Folder(_) => tr("New Folder", "Ny mappe"),
        }
    }

    fn scope(&self) -> batch::Scope {
        match self {
            Self::Edit(c) => c.batch.scope,
            Self::Export(options, ..) if options.visible => batch::Scope::Visible,
            _ => batch::Scope::Selection,
        }
    }

    fn panel(self, app: &Studio, view: &View) -> io::Result<Panel> {
        let project = || {
            let root = view.root.as_ref().ok_or_else(|| {
                io::Error::other(tr("Missing project folder.", "Prosjektmappen mangler."))
            })?;
            let project = project::Project::open(root)?;
            if !view.same_project(project.stamp.as_ref()) {
                return Err(io::Error::other(tr(
                    "The project settings have changed on disk. The draft is still saved.",
                    "Prosjektinnstillingene er endret på disken. Utkastet er fortsatt lagret.",
                )));
            }
            Ok(project)
        };
        Ok(match self {
            Self::Edit(mut c) => {
                c.renew = None;
                let paths: BTreeSet<_> = view.files.iter().collect();
                if c.batch.rows.keys().any(|path| !paths.contains(path)) {
                    return Err(io::Error::other(tr(
                        "Some edits refer to files outside the selection.",
                        "Noen endringer viser til filer utenfor utvalget.",
                    )));
                }
                if c.batch.scope == batch::Scope::Search
                    || !c.find.is_empty()
                    || !c.terms.is_empty()
                {
                    Panel::Task(c, panels::Task::Search)
                } else {
                    Panel::Properties(c)
                }
            }
            Self::Project { data, tab } => {
                let mut current = project()?;
                (current.values, current.rules) = *data;
                Panel::Project(Box::new(panels::ProjectEditor::new(current, tab)))
            }
            Self::Category {
                action,
                name,
                selected,
                assign,
            } => Panel::Categories(Box::new(categories::Editor {
                data: project()?.for_categories(),
                action,
                name,
                selected,
                assign,
                error: String::new(),
            })),
            Self::Export(options, beside, mut order) => {
                if order.is_empty() {
                    // An empty saved permutation encodes identity in the draft's view.
                    order.extend(0..view.files.len());
                } else {
                    let mut sorted = order.clone();
                    sorted.sort_unstable();
                    if !sorted.into_iter().eq(0..view.files.len()) {
                        return Err(io::Error::other(tr(
                            "Invalid chapter order.",
                            "Ugyldig kapittelrekkefølge.",
                        )));
                    }
                }
                Panel::Export {
                    options,
                    beside,
                    order,
                    sections: options::Sections::with_open(3),
                    preview: None,
                }
            }
            Self::Package(drafts, pattern, format) => Panel::Publish {
                drafts,
                pattern,
                format,
            },
            Self::Overview(o) => {
                let stamp = app.library.project.as_ref().and_then(|p| p.stamp.as_ref());
                Panel::Overview(Box::new(overview::Editor::restore(
                    app,
                    o,
                    view.same_project(stamp),
                )))
            }
            Self::NewProject(form) => Panel::NewProject(form, String::new()),
            Self::Folder(name) => Panel::NewFolder(name, String::new()),
        })
    }
}

#[derive(Serialize, Deserialize)]
struct View {
    root: Option<PathBuf>,
    project: Option<Revision>,
    current: Option<PathBuf>,
    marked: BTreeSet<PathBuf>,
    files: Vec<PathBuf>,
    folder: Option<PathBuf>,
    category: Option<String>,
    #[serde(default)]
    branch: Option<PathBuf>,
    #[serde(default)]
    collective: bool,
    filter: Filter,
    order: Sort,
    query: String,
}

impl View {
    fn same_project(&self, current: Option<&Revision>) -> bool {
        match (&self.project, current) {
            (Some(saved), Some(current)) => saved.matches_saved(current),
            (None, None) => true,
            _ => false,
        }
    }

    fn capture(app: &Studio, panel: &Panel, form: &Form) -> Self {
        let project = match panel {
            Panel::Project(e) => e.data.stamp.clone(),
            Panel::Categories(e) => e.data.stamp.clone(),
            Panel::Overview(_) => app.library.project.as_ref().and_then(|p| p.stamp.clone()),
            _ => None,
        };
        let temporary =
            app.batch.is_some() || matches!(form, Form::Folder(_) | Form::NewProject(_));
        Self {
            root: if temporary { None } else { app.root.clone() },
            project,
            current: app
                .selected()
                .filter(|_| !temporary)
                .map(|e| e.source.path.clone()),
            marked: app.checked_paths().filter(|_| !temporary).collect(),
            files: if matches!(
                form,
                Form::Folder(_) | Form::NewProject(_) | Form::Project { .. }
            ) {
                vec![]
            } else {
                app.edit_entries(form.scope())
                    .into_iter()
                    .map(|e| e.source.path.clone())
                    .collect()
            },
            folder: app.folder.clone(),
            category: app.category.clone(),
            branch: app.desk.folder.clone(),
            collective: app.desk.collective,
            filter: app.filter,
            order: app.order,
            query: app.search.query.clone(),
        }
    }

    fn restore(&mut self, app: &mut Studio, form: &mut Form) -> io::Result<()> {
        if matches!(form, Form::Folder(_) | Form::NewProject(_)) {
            return Ok(());
        }
        if self.files.is_empty()
            && matches!(form, Form::Edit(_) | Form::Export(..) | Form::Package(..))
        {
            return Err(io::Error::other(tr(
                "This draft has no document selection.",
                "Utkastet mangler dokumentutvalg.",
            )));
        }
        if self.root.is_some() {
            if form.scope() == batch::Scope::Search {
                app.start_search();
                app.search.targets = self
                    .files
                    .iter()
                    .filter_map(|path| {
                        app.library
                            .entries
                            .iter()
                            .position(|e| &e.source.path == path)
                    })
                    .collect();
                app.search.pin(&self.files);
            }
            app.search.query.clone_from(&self.query);
            app.folder.clone_from(&self.folder);
            app.category.clone_from(&self.category);
            app.desk.folder.clone_from(&self.branch);
            app.desk.collective = self.collective;
            if self.category.is_some() || self.branch.is_some() {
                app.desk.categories = self.category.is_some();
            }
            app.filter = self.filter;
            app.order = self.order;
            app.filter();
            if let Some(index) = app
                .visible
                .iter()
                .copied()
                .find(|&i| Some(&app.library.entries[i].source.path) == self.current.as_ref())
            {
                app.select_visible(index);
            }
            // If new documents appeared, keep the original visible batch as
            // an explicit selection. Never include new files by default.
            if !matches!(form, Form::Project { .. })
                && (form.scope() == batch::Scope::Visible
                    || (self.collective
                        && self.marked.is_empty()
                        && form.scope() == batch::Scope::Selection))
                && app.visible.len() > self.files.len()
            {
                self.marked = self.files.iter().cloned().collect();
                match form {
                    Form::Edit(c) => c.batch.scope = batch::Scope::Selection,
                    Form::Export(options, ..) => options.visible = false,
                    _ => {}
                }
            }
            if let Some(root) = &app.root {
                for g in &mut app.library.inventory.gaps {
                    g.marked = self.marked.contains(&root.join(&g.path));
                }
            }
            app.marked = app
                .visible
                .iter()
                .copied()
                .filter(|&i| self.marked.contains(&app.library.entries[i].source.path))
                .collect();
        }
        if matches!(form, Form::Project { .. }) {
            return Ok(());
        }
        // Do not silently widen a filtered batch, reassign edits to different
        // files, or apply a saved chapter permutation to a new sort order.
        if !app
            .edit_entries(form.scope())
            .iter()
            .map(|e| &e.source.path)
            .eq(&self.files)
        {
            return Err(io::Error::other(tr(
                "The file selection or order has changed. Restore the original files and try again. The draft is still saved.",
                "Filutvalget eller rekkefølgen er endret. Gjenopprett de opprinnelige filene og prøv igjen. Utkastet er fortsatt lagret.",
            )));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Draft {
    form: Form,
    view: View,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Prompt {
    Resume,
    DiscardDraft,
    Cancel,
    ChangeFiles(bool),
    ReviewApprovals,
    Quit,
}

// History is local to the open form. Only the current input is persisted.
#[derive(Default)]
struct FormHistory {
    undo: VecDeque<Form>,
    redo: Vec<Form>,
    typing: Option<(egui::Id, Instant)>,
    input: Option<egui::Id>,
    replay: bool,
}

impl FormHistory {
    fn record(&mut self, previous: &Form) {
        if self.replay {
            return;
        }
        let merge = self.typing.is_some_and(|(id, time)| {
            Some(id) == self.input && time.elapsed() < Duration::from_millis(800)
        });
        if !merge {
            if self.undo.len() >= 64 {
                self.undo.pop_front();
            }
            self.undo.push_back(previous.clone());
        }
        self.redo.clear();
        self.typing = self.input.map(|id| (id, Instant::now()));
    }
}

#[derive(Default)]
pub struct Session {
    store: Option<Recovery>,
    directory: Option<PathBuf>,
    baseline: Option<Form>,
    history: FormHistory,
    task: Option<(Box<update::Changes>, FormHistory)>,
    draft: Option<Draft>,
    pub prompt: Option<Prompt>,
    pub error: String,
    write_error: String,
    retry_at: Option<Instant>,
}

impl Session {
    pub fn open(directory: Option<&Path>, notice: &mut String) -> Self {
        let Some(dir) = directory else {
            return Self::default();
        };
        let path = dir.join("Recovery");
        let mut session = Self {
            directory: Some(path.clone()),
            ..Self::default()
        };
        match Recovery::session(&path) {
            Ok(store) => {
                match store.read_draft() {
                    Ok(Some(draft)) => {
                        session.draft = Some(draft);
                        session.prompt = Some(Prompt::Resume);
                    }
                    Ok(None) => (),
                    Err(err) => {
                        *notice = tr_format!(
                            "Could not read the form draft · {err}",
                            "Kunne ikke lese skjemautkastet · {err}"
                        );
                        if !store.can_start_fresh() {
                            session.store = Recovery::fresh(&path).ok();
                            return session;
                        }
                    }
                }
                session.store = Some(store);
            }
            Err(err) => {
                *notice = tr_format!(
                    "Form recovery unavailable · {err}",
                    "Gjenoppretting av skjema er utilgjengelig · {err}"
                )
            }
        }
        session
    }

    // The running form is still checkpointed for recovery. Only Apply merges
    // this dialog's edits into its parent's undo history.
    pub fn enter_task(&mut self, changes: &update::Changes) {
        if self.task.is_none() {
            self.task = Some((Box::new(changes.clone()), std::mem::take(&mut self.history)));
        }
    }
    pub fn leave_task(&mut self, changes: &mut update::Changes, apply: bool) {
        if let Some((mut original, mut parent)) = self.task.take() {
            if !apply {
                *changes = *original;
            } else if *original != *changes {
                *original.batch = original.batch.draft();
                parent.input = None;
                parent.typing = None;
                parent.replay = false;
                parent.record(&Form::Edit(original));
            }
            // finish_dialog checkpoints the result after this frame.
            parent.replay = true;
            self.history = parent;
        }
    }
    pub fn dirty(&self) -> bool {
        self.draft.is_some()
    }

    pub fn start(&mut self, panel: &Panel) {
        if self.baseline.is_none() && !self.dirty() {
            self.baseline = Form::capture(panel);
        }
    }

    fn clear(&mut self) -> io::Result<()> {
        if self.dirty()
            && let Some(store) = &self.store
        {
            store.clear()?;
        }
        self.draft = None;
        self.write_error.clear();
        self.retry_at = None;
        Ok(())
    }

    pub fn finish(&mut self, notice: &mut String) {
        if let Err(err) = self.clear() {
            *notice = tr_format!(
                "Could not remove the local draft · {err}",
                "Kunne ikke fjerne lokalt utkast · {err}"
            );
            self.draft = None;
        }
        self.baseline = None;
        self.history = FormHistory::default();
        self.task = None;
        self.prompt = None;
        self.error.clear();
    }

    fn save(&mut self) {
        if self.directory.is_none() {
            return;
        }
        self.write_error = self
            .persist()
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        self.retry_at =
            (!self.write_error.is_empty()).then(|| Instant::now() + Duration::from_secs(5));
    }

    pub fn footer_status(&self, ui: &mut egui::Ui, message: &str, error: bool) {
        if self.write_error.is_empty() {
            dialog::footer_status(ui, message, error);
            return;
        }
        let failure = tr_format!(
            "Draft not saved · {}",
            "Utkastet ble ikke lagret · {}",
            self.write_error
        );
        if ui
            .button(tr("Retry", "Prøv igjen"))
            .on_hover_text(&failure)
            .clicked()
        {
            // Retry at the end of the frame, after checkpointing the current inputs.
            ui.data_mut(|d| d.insert_temp(egui::Id::unique("retry-form"), true));
        }
        if error && !message.is_empty() {
            dialog::report_error(ui, message);
        }
        dialog::footer_status(ui, &failure, true);
    }

    pub fn retry(&mut self, ctx: &Context) {
        let retry = ctx
            .data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("retry-form")))
            .is_some();
        if let Some(at) = self.retry_at {
            if retry || at <= Instant::now() {
                self.save();
            }
            if let Some(next) = self.retry_at {
                ctx.request_repaint_after(next.saturating_duration_since(Instant::now()));
            }
        }
    }

    fn persist(&mut self) -> io::Result<()> {
        let Some(dir) = &self.directory else {
            return Err(io::Error::other(tr(
                "No local recovery folder.",
                "Ingen lokal gjenopprettingsmappe.",
            )));
        };
        if let Some(draft) = &self.draft {
            Recovery::protect(&mut self.store, dir, draft)?;
        }
        Ok(())
    }
}

// Keep Properties and its undo stack in their own recovery slot while the
// project editor uses the normal save, cancel and review workflow.
pub(super) struct PausedProperties {
    panel: Panel,
    session: Session,
    targets: Vec<(PathBuf, Revision)>,
    scope: batch::Scope,
}

impl Studio {
    pub(super) fn has_form_changes(&self) -> bool {
        self.drafts.dirty()
            || self
                .paused_properties
                .as_ref()
                .is_some_and(|p| p.session.dirty())
    }

    pub(super) fn request_form_quit(&mut self, ctx: &Context) {
        // A clean project form can be covering edited document properties.
        // Show the relevant form so the choice always names what it affects.
        if !self.drafts.dirty() && self.has_form_changes() {
            self.drafts.finish(&mut self.notice);
            self.panel = None;
            self.settings_over_form = false;
            self.resume_properties(ctx);
        }
        if self.drafts.dirty() {
            self.drafts.prompt = Some(Prompt::Quit);
            ctx.request_repaint();
        } else if self.panel.is_none() {
            self.window.terminate(ctx);
        }
    }

    pub(super) fn can_edit_project_fields(&self, scope: batch::Scope) -> bool {
        matches!(
            scope,
            batch::Scope::Selection | batch::Scope::Current | batch::Scope::Visible
        ) && self.batch.is_none()
            && self.paused_properties.is_none()
            && self.job.is_none()
            && self.drafts.prompt.is_none()
            && !self.settings_over_form
            && !self.library.inventory.unsafe_project
            && self.root.as_deref().is_some_and(Path::is_dir)
    }

    pub(super) fn edit_project_fields(&mut self, ctx: &Context, panel: Panel) {
        // Never carry reviewed sources or approval decisions across a project edit.
        let panel = match panel {
            Panel::Review {
                project: None,
                mut changes,
                ..
            } => {
                changes.renew = None;
                Panel::Properties(changes)
            }
            other => other,
        };
        let scope = match &panel {
            Panel::Properties(c) | Panel::Task(c, _)
                if self.can_edit_project_fields(c.batch.scope) =>
            {
                c.batch.scope
            }
            _ => {
                self.panel = Some(panel);
                return;
            }
        };
        self.checkpoint_form(&panel);
        // Never hide a recovery error behind a different form. Leaving the
        // properties active also keeps Retry and the recovery timer available.
        if !self.drafts.write_error.is_empty() {
            self.panel = Some(panel);
            return;
        }
        let targets = self
            .edit_entries(scope)
            .into_iter()
            .map(|e| (e.source.path.clone(), e.source.stamp.clone()))
            .collect();
        let fresh = Session {
            directory: self.drafts.directory.clone(),
            ..Default::default()
        };
        let session = std::mem::replace(&mut self.drafts, fresh);
        self.paused_properties = Some(Box::new(PausedProperties {
            panel,
            session,
            targets,
            scope,
        }));
        ctx.memory_mut(|m| m.stop_text_input());
        self.edit_project(None);
        ctx.request_repaint();
    }

    pub(super) fn resume_properties(&mut self, ctx: &Context) {
        if self.busy() || self.drafts.dirty() {
            return;
        }
        let Some(saved) = self.paused_properties.take() else {
            return;
        };
        self.drafts = saved.session;
        // Saving a project rescans the folder. A changed document list or a
        // failed scan must not silently retarget a pending batch edit.
        let same_targets = self
            .edit_entries(saved.scope)
            .into_iter()
            .map(|e| (&e.source.path, &e.source.stamp))
            .eq(saved.targets.iter().map(|(path, stamp)| (path, stamp)));
        let current_project = !self.library.inventory.unsafe_project
            && match &self.library.project {
                Some(p) => p.verify().is_ok(),
                None => self.root.as_ref().is_some_and(|root| {
                    project::config_path(root).is_ok_and(|path| !path.exists())
                }),
            };
        if same_targets && current_project {
            self.panel = Some(saved.panel);
        } else if self.drafts.dirty() {
            self.drafts.prompt = Some(Prompt::Resume);
            self.drafts.error = tr(
                "The project or selection changed. Reopen the draft to check the original files.",
                "Prosjektet eller utvalget er endret. Åpne utkastet igjen for å kontrollere de opprinnelige filene.",
            ).into();
        }
        ctx.request_repaint();
    }

    pub fn form_history(&mut self, ctx: &Context) {
        let history = &mut self.drafts.history;
        history.replay = false;
        history.input = None;
        if self.job.is_some() || self.drafts.prompt.is_some() {
            return;
        }
        let typing = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Text(_)
                        | egui::Event::Key {
                            key: Key::Delete | Key::Backspace,
                            pressed: true,
                            ..
                        }
                )
            })
        });
        if typing {
            history.input = ctx.memory(|m| m.focused());
        } else if ctx.input(|i| {
            i.pointer.any_pressed()
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { pressed: true, .. }
                            | egui::Event::Paste(_)
                            | egui::Event::Cut
                    )
                })
        }) {
            history.typing = None;
        }
        let Some(panel) = self.panel.as_mut() else {
            return;
        };
        if matches!(panel, Panel::Project(e) if e.plan.is_some() || e.previewing())
            || matches!(
                panel,
                Panel::Export {
                    preview: Some(_),
                    ..
                }
            )
        {
            return;
        }
        let redo = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key: key @ (Key::Z | Key::Y),
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command && !modifiers.alt => Some(modifiers.shift || *key == Key::Y),
                _ => None,
            })
        });
        let Some(redo) = redo else { return };
        let Some(current) = Form::capture(panel) else {
            return;
        };
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                !matches!(event, egui::Event::Key {
            key: Key::Z | Key::Y, pressed:true, modifiers, ..
        } if modifiers.command && !modifiers.alt)
            })
        });
        let next = if redo {
            history.redo.pop()
        } else {
            history.undo.pop_back()
        };
        let Some(next) = next else { return };
        match (panel, next) {
            (Panel::Properties(c) | Panel::Task(c, _), Form::Edit(mut old)) => {
                c.batch.restore_inputs(&old.batch);
                std::mem::swap(&mut old.batch, &mut c.batch);
                *c = old;
            }
            (Panel::Project(editor), Form::Project { data, .. }) => {
                (editor.data.values, editor.data.rules) = *data;
                editor.reset_margin_editors();
            }
            (
                Panel::Categories(e),
                Form::Category {
                    action,
                    name,
                    selected,
                    assign,
                },
            ) => {
                (e.action, e.name, e.selected, e.assign) = (action, name, selected, assign);
            }
            (Panel::NewProject(form, _), Form::NewProject(old)) => *form = old,
            (Panel::NewFolder(name, _), Form::Folder(old)) => *name = old,
            (
                Panel::Publish {
                    drafts,
                    pattern,
                    format,
                },
                Form::Package(a, b, c),
            ) => (*drafts, *pattern, *format) = (a, b, c),
            (
                Panel::Export {
                    options,
                    beside,
                    order,
                    ..
                },
                Form::Export(old, b, sequence),
            ) => {
                *options = old;
                *beside = b;
                if sequence.is_empty() {
                    order.sort_unstable()
                } else {
                    *order = sequence
                }
            }
            (Panel::Overview(e), Form::Overview(old)) => e.restore_options(old),
            _ => return,
        }
        if redo {
            history.undo.push_back(current)
        } else {
            history.redo.push(current)
        }
        history.replay = true;
        ctx.request_repaint();
    }

    pub fn checkpoint_form(&mut self, panel: &Panel) {
        let Some(form) = Form::capture(panel) else {
            return;
        };
        let session = &mut self.drafts;
        // Navigation and cursor movement alone are not edits.
        if let Some(initial) = &mut session.baseline {
            match (&mut *initial, &form) {
                (Form::Edit(a), Form::Edit(b)) => a.batch.tab = b.batch.tab,
                (Form::Project { tab, .. }, Form::Project { tab: active, .. }) => *tab = *active,
                _ => (),
            }
            if *initial == form {
                if let Some(draft) = &session.draft {
                    session.history.record(&draft.form);
                }
                if let Err(err) = session.clear() {
                    session.write_error = err.to_string();
                }
                return;
            }
        }
        if let Some(draft) = &mut session.draft {
            match (&mut draft.form, &form) {
                (Form::Edit(a), Form::Edit(b)) => a.batch.tab = b.batch.tab,
                (Form::Project { tab, .. }, Form::Project { tab: active, .. }) => *tab = *active,
                _ => (),
            }
            if draft.form == form {
                return;
            }
            session.history.record(&draft.form);
            draft.form = form;
        } else {
            if let Some(initial) = &session.baseline {
                session.history.record(initial);
            }
            let view = View::capture(self, panel, &form);
            self.drafts.draft = Some(Draft { form, view });
        }
        self.drafts.save();
    }

    fn resume_form(&mut self, ctx: &Context) {
        self.drafts.error.clear();
        let draft = self.drafts.draft.as_ref().unwrap();
        let work = if matches!(draft.form, Form::Folder(_) | Form::NewProject(_)) {
            self.restore_form();
            return;
        } else if let Some(root) = &draft.view.root {
            Work::Scan {
                root: root.clone(),
                focus: draft.view.current.clone(),
                refresh: false,
            }
        } else {
            self.batch = None;
            if draft.view.files.is_empty() || draft.view.files.iter().any(|p| !p.is_file()) {
                self.drafts.error = tr(
                    "A file is missing. Restore it and try again. The draft is still saved.",
                    "En fil mangler. Gjenopprett den og prøv igjen. Utkastet er fortsatt lagret.",
                )
                .into();
                return;
            }
            Work::Collect(
                draft.view.files.clone(),
                matches!(draft.form, Form::Export(..)),
            )
        };
        self.begin(ctx, work);
        if self.job.is_none() {
            self.drafts.error.clone_from(&self.notice)
        }
    }

    pub fn restore_form(&mut self) {
        // Only called after a fresh scan. No old preview or ready-to-write
        // sources can survive a restart.
        let mut draft = self.drafts.draft.take().unwrap();
        let result = draft
            .view
            .restore(self, &mut draft.form)
            .and_then(|()| draft.form.clone().panel(self, &draft.view));
        self.drafts.draft = Some(draft);
        match result {
            Ok(panel) => {
                if let Panel::Properties(c) = &panel {
                    let section = c
                        .edited_sections()
                        .into_iter()
                        .position(|edited| edited)
                        .unwrap_or(0);
                    self.desk.sections = options::Sections::with_open(section as u8);
                }
                self.panel = Some(panel);
                self.drafts.prompt = None;
                self.drafts.error.clear();
            }
            Err(err) => {
                self.panel = None;
                self.batch = None;
                self.drafts.error = err.to_string();
            }
        }
    }
}

impl Studio {
    pub fn form_prompt(&mut self, ctx: &Context) -> bool {
        let Some(prompt) = self.drafts.prompt else {
            // The main Properties panel has no dialog footer of its own.
            if !self.drafts.write_error.is_empty()
                && matches!(self.panel, None | Some(Panel::Properties(_)))
            {
                egui::Area::new(egui::Id::unique("form warning"))
                    .order(egui::Order::Tooltip)
                    .anchor(egui::Align2::CENTER_TOP, [0., 8.])
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.label(tr_format!(
                                "Draft not saved · {}",
                                "Utkastet ble ikke lagret · {}",
                                self.drafts.write_error
                            ));
                            if ui.button(tr("Retry", "Prøv igjen")).clicked() {
                                self.drafts.save();
                            }
                        });
                    });
            }
            return false;
        };
        let draft = self.drafts.draft.as_ref().unwrap();
        let (title, message, primary, secondary) = match prompt {
            Prompt::Resume => (
                tr("Resume unfinished work?", "Fortsette uferdig arbeid?"),
                tr(
                    "Resume opens the form with the latest files. Check your entries before continuing. Later keeps the draft for another launch.",
                    "Fortsett åpner skjemaet med de nyeste filene. Sjekk det du har fylt ut før du fortsetter. Senere beholder utkastet til neste oppstart.",
                ),
                tr("Resume", "Fortsett"),
                tr("Later", "Senere"),
            ),
            Prompt::DiscardDraft => (
                tr("Discard saved draft?", "Forkaste lagret utkast?"),
                tr(
                    "This permanently removes your unfinished entries from this computer.",
                    "Dette fjerner uferdige oppføringer permanent fra denne maskinen.",
                ),
                tr("Go Back", "Tilbake"),
                tr("Discard Draft", "Forkast utkast"),
            ),
            Prompt::ReviewApprovals => (
                tr("Leave this form?", "Forlate skjemaet?"),
                tr(
                    "Starting a separate approval review discards the entries in this form.",
                    "Hvis du starter en egen godkjenning, forkastes oppføringene i dette skjemaet.",
                ),
                tr("Keep Editing", "Fortsett å redigere"),
                tr("Discard Changes", "Forkast endringer"),
            ),
            Prompt::ChangeFiles(_) => (
                tr("Change files?", "Bytte filer?"),
                tr(
                    "Changing the file list discards the entries in this form.",
                    "Endring av fillisten forkaster oppføringene i dette skjemaet.",
                ),
                tr("Keep Editing", "Fortsett å redigere"),
                tr("Discard Changes", "Forkast endringer"),
            ),
            Prompt::Cancel => (
                tr("Discard changes?", "Forkaste endringer?"),
                tr(
                    "You’ll lose the entries in this form. Your files will stay as they are.",
                    "Endringene du har gjort her, går tapt. Filene forblir uendret.",
                ),
                tr("Keep Editing", "Fortsett å redigere"),
                tr("Discard Changes", "Forkast endringer"),
            ),
            Prompt::Quit => (
                tr(
                    "Keep your changes for later?",
                    "Vil du fortsette med endringene senere?",
                ),
                tr(
                    "Your files have not been updated. Save a draft on this computer to continue next time, or discard the changes to this form and quit.",
                    "Filene er ikke oppdatert. Lagre et utkast på denne maskinen for å fortsette neste gang, eller forkast endringene i skjemaet og avslutt.",
                ),
                tr("Keep Editing", "Fortsett å redigere"),
                tr("Save Draft & Quit", "Lagre utkast og avslutt"),
            ),
        };
        let r = dialog::show(
            ctx,
            ("studio-draft", title),
            dialog::Size::Small,
            |ui| {
                ui.strong(draft.form.title());
            },
            0,
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    ui.label(message);
                    if prompt == Prompt::Resume {
                        if let Some(root) = &draft.view.root {
                            ui.weak(root.display().to_string());
                        } else if let Some(first) = draft.view.files.first() {
                            ui.weak(crate::locale::tr_format!(
                                "{} files · {}",
                                "{} filer · {}",
                                draft.view.files.len(),
                                first.display()
                            ));
                        }
                    }
                });
            },
            |ui, ()| {
                let actions = (
                    ui.add(chrome::primary(primary)).clicked(),
                    ui.button(secondary).clicked(),
                    match prompt {
                        Prompt::Resume => ui.button(tr("Discard", "Forkast")).clicked(),
                        Prompt::Quit => ui
                            .button(tr("Discard & Quit", "Forkast og avslutt"))
                            .clicked(),
                        _ => false,
                    },
                );
                dialog::footer_status(ui, &self.drafts.error, !self.drafts.error.is_empty());
                actions
            },
        );
        if r.inner.2 && prompt == Prompt::Quit {
            match self.drafts.clear() {
                Ok(()) => {
                    self.drafts.finish(&mut self.notice);
                    self.panel = None;
                    self.window.terminate(ctx);
                }
                Err(e) => {
                    self.drafts.error = tr_format!(
                        "Could not discard draft · {e}",
                        "Kunne ikke forkaste utkast · {e}"
                    )
                }
            }
        } else if r.inner.2 {
            self.drafts.prompt = Some(Prompt::DiscardDraft);
        } else if r.inner.1 {
            match prompt {
                Prompt::Resume => {
                    // Leave the previous draft intact. Subsequent edits use an independent slot.
                    if let Some(dir) = &self.drafts.directory {
                        match Recovery::for_window(dir).and_then(|slot| {
                            if slot.can_start_fresh() {
                                Ok(slot)
                            } else {
                                Recovery::fresh(dir)
                            }
                        }) {
                            Ok(store) => {
                                self.drafts = Session {
                                    store: Some(store),
                                    directory: Some(dir.clone()),
                                    ..Default::default()
                                }
                            }
                            Err(err) => self.drafts.error = err.to_string(),
                        }
                    }
                }
                Prompt::Quit => match self.drafts.persist() {
                    Ok(()) => self.window.terminate(ctx),
                    Err(err) => {
                        self.drafts.error = tr_format!(
                            "Could not save draft · {err}",
                            "Kunne ikke lagre utkast · {err}"
                        )
                    }
                },
                _ => {
                    if let Err(err) = self.drafts.clear() {
                        self.drafts.error = tr_format!(
                            "Could not discard draft · {err}",
                            "Kunne ikke forkaste utkast · {err}"
                        );
                    } else {
                        self.drafts.finish(&mut self.notice);
                        self.panel = None;
                        match prompt {
                            Prompt::ChangeFiles(export) => self.panel = Some(Panel::Pick(export)),
                            Prompt::ReviewApprovals => self.review_approvals(ctx),
                            _ => (),
                        }
                    }
                }
            }
        } else if prompt == Prompt::Resume {
            if r.inner.0 {
                self.resume_form(ctx)
            }
        } else if r.inner.0 || r.should_close() {
            self.drafts.prompt = (prompt == Prompt::DiscardDraft).then_some(Prompt::Resume);
            self.drafts.error.clear();
        } else {
            return true;
        }
        if self.drafts.prompt != Some(prompt) || r.inner.0 || r.inner.1 {
            ctx.request_repaint()
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;
    use std::fs;

    #[test]
    fn package_drafts_keep_the_archive_choice_and_read_older_forms() {
        let old: Form = serde_json::from_str(r#"{"Package":[true,"{filename}"]}"#).unwrap();
        assert!(matches!(
            old,
            Form::Package(true, _, ark_desktop::pdf::Format::Standard)
        ));
        let previous: Form = serde_json::from_str(r#"{"Package":[false,"Book",true]}"#).unwrap();
        assert!(matches!(
            previous,
            Form::Package(_, _, ark_desktop::pdf::Format::PdfA2b)
        ));
        let current = Form::Package(false, "Book".into(), ark_desktop::pdf::Format::PdfX4);
        let saved = serde_json::to_vec(&current).unwrap();
        assert!(serde_json::from_slice::<Form>(&saved).unwrap() == current);
    }

    fn window(ctx: &Context, data: &Folder) -> Studio {
        let mut app = Studio::new(ctx, Some("unused.png".into()), VecDeque::new());
        app.drafts = Session::open(Some(&data.0), &mut app.notice);
        app
    }

    fn resume(app: &mut Studio, ctx: &Context) {
        assert!(app.drafts.prompt == Some(Prompt::Resume));
        app.resume_form(ctx);
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.job.is_some() {
            app.poll(ctx);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn project_edit_keeps_independent_drafts_and_never_retargets_properties() {
        let ctx = Context::default();
        let data = Folder::new("Two drafts");
        let root = Folder::new("Membership changes");
        let original = root.put("A.md", "# A");
        let other = root.put("B.md", "# B");
        let mut app = window(&ctx, &data);
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.filter();
        app.marked.insert(0);
        app.drafts.start(&Panel::Properties(Box::default()));
        let mut changes = update::Changes::default();
        changes
            .batch
            .set(&original, batch::Field::Author, Some("Åse".into()));
        app.edit_project_fields(&ctx, Panel::Properties(Box::new(changes.clone())));
        let mut project = app.panel.take().unwrap();
        app.drafts.start(&project);
        let Panel::Project(editor) = &mut project else {
            panic!()
        };
        editor.data.values.company = "North".into();
        app.checkpoint_form(&project);
        let saved = &app.paused_properties.as_ref().unwrap().session;
        let read = |s: &Session| {
            s.store
                .as_ref()
                .unwrap()
                .read_draft::<Draft>()
                .unwrap()
                .unwrap()
                .form
        };
        assert!(matches!(read(saved), Form::Edit(c) if *c == changes));
        assert!(
            matches!(read(&app.drafts), Form::Project { data, .. } if data.0.company == "North")
        );
        app.drafts.finish(&mut app.notice);
        app.marked.clear();
        app.marked.insert(1);
        app.resume_properties(&ctx);
        assert!(app.panel.is_none() && app.drafts.prompt == Some(Prompt::Resume));
        assert!(!app.drafts.history.undo.is_empty());
        drop(app);
        let mut reopened = window(&ctx, &data);
        resume(&mut reopened, &ctx);
        assert!(matches!(&reopened.panel, Some(Panel::Properties(c)) if **c == changes));
        assert_eq!(reopened.targets()[0].path, original);
        assert_eq!(fs::read_to_string(other).unwrap(), "# B");
    }

    #[test]
    fn replacement_draft_keeps_selected_paths_when_new_matches_appear() {
        let ctx = Context::default();
        let data = Folder::new("search recovery");
        let root = Folder::new("selected documents");
        let original = root.put("Øvelse.md", "# Åse");
        root.put("To.md", "# Åse");
        let mut app = window(&ctx, &data);
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.filter();
        app.start_search();
        app.search.query = "åse".into();
        app.search.targets = vec![
            app.library
                .entries
                .iter()
                .position(|e| e.source.path == original)
                .unwrap(),
        ];
        let mut c = update::Changes {
            find: app.search.query.clone(),
            ignore_case: true,
            ..Default::default()
        };
        c.batch.scope = batch::Scope::Search;
        let mut panel = Panel::Task(Box::new(c), panels::Task::Search);
        app.drafts.start(&panel);
        let Panel::Task(c, _) = &mut panel else {
            unreachable!()
        };
        c.replacement = "Kari".into();
        app.checkpoint_form(&panel);
        assert!(app.drafts.dirty());
        drop(app);
        root.put("000.md", "# Åse");
        let mut app = window(&ctx, &data);
        resume(&mut app, &ctx);
        let Some(Panel::Task(c, panels::Task::Search)) = &app.panel else {
            panic!("Missing search task")
        };
        let targets = app.edit_targets(c);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].path, original);
        assert!(c.ignore_case);
        assert_eq!(c.replacement, "Kari");
        assert_eq!(fs::read_to_string(original).unwrap(), "# Åse");
    }

    #[test]
    fn batch_draft_rescans_selection_without_writing_or_replaying_approvals() {
        let ctx = Context::default();
        let data = Folder::new("recovery");
        let root = Folder::new("file selection");
        let one = root.put("Første.md", "# Zoo");
        let two = root.put("Mappe med mellomrom/To.md", "# A");
        let mut app = window(&ctx, &data);
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.order = Sort::Title;
        app.filter();
        let mut p = Panel::Properties(Box::default());
        app.drafts.start(&p);
        let Panel::Properties(c) = &mut p else {
            unreachable!()
        };
        c.batch.scope = batch::Scope::Visible;
        c.batch.tab = batch::Tab::Review;
        c.batch
            .set(&one, batch::Field::Number, Some("A-002".into()));
        c.batch
            .set(&two, batch::Field::ReviewDate, Some("17.12.".into()));
        c.note = "Huskeliste ø".into();
        change_log::paste(&mut c.history, "v1\t2023-01-01\tFirst\nv2\t17.12.\tUferdig").unwrap();
        c.renew = Some((native::local_date(), "Reviewer".into()));
        app.checkpoint_form(&p);
        assert!(app.drafts.write_error.is_empty());
        let second = window(&ctx, &data);
        assert!(!second.drafts.dirty());
        drop(second);
        drop(app);

        root.put("000.md", "# Additional");
        fs::rename(&one, root.0.join("moved.md")).unwrap();
        let mut app = window(&ctx, &data);
        resume(&mut app, &ctx);
        assert!(app.panel.is_none() && app.drafts.dirty());
        fs::rename(root.0.join("moved.md"), &one).unwrap();
        fs::write(&one, "# Zoo\n\nNew text").unwrap();
        resume(&mut app, &ctx);
        let Some(Panel::Properties(c)) = &app.panel else {
            panic!("{}", app.drafts.error)
        };
        assert_eq!(app.marked.len(), 2);
        assert_eq!(app.targets()[0].path, two);
        assert!(c.batch.tab == batch::Tab::Review && c.renew.is_none());
        assert_eq!(c.batch.rows[&one][&batch::Field::Number], "A-002");
        assert_eq!(c.batch.rows[&two][&batch::Field::ReviewDate], "17.12.");
        assert_eq!(c.note, "Huskeliste ø");
        assert_eq!(c.history[1].date, "17.12.");
        assert_eq!(c.history[0].description, "First");
        assert_eq!(fs::read_to_string(&one).unwrap(), "# Zoo\n\nNew text");
        assert!(!root.0.join(project::FILE).exists());
        assert!(app.targets().iter().all(|s| s.verify().is_ok()));
    }

    #[test]
    fn inspector_recovery_freezes_the_group_before_rescanning() {
        let ctx = Context::default();
        let data = Folder::new("property recovery");
        let root = Folder::new("property group");
        let a = root.put("Drift/a.md", "# A");
        let b = root.put("Drift/Øvelse/b.md", "# B");
        root.put("c.md", "# C");
        let mut app = window(&ctx, &data);
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.desk.folder = Some("Drift".into());
        app.desk.collective = true;
        app.filter();
        app.drafts.start(&Panel::Properties(Box::default()));
        let p = Panel::Properties(Box::new(update::Changes {
            owner: Some("Bjørn".into()),
            ..Default::default()
        }));
        app.checkpoint_form(&p);
        drop(app);
        root.put("Drift/new.md", "# New");
        let mut app = window(&ctx, &data);
        resume(&mut app, &ctx);
        let Some(Panel::Properties(c)) = &app.panel else {
            panic!("{}", app.drafts.error)
        };
        assert_eq!(c.owner.as_deref(), Some("Bjørn"));
        assert_eq!(
            app.edit_targets(c)
                .into_iter()
                .map(|s| s.path)
                .collect::<Vec<_>>(),
            [a, b]
        );
        assert!(
            app.library
                .entries
                .iter()
                .all(|e| e.fields.owner.is_empty())
        );
    }

    #[test]
    fn export_recovery_preserves_an_explicit_return_to_display_order() {
        let ctx = Context::default();
        let data = Folder::new("order recovery");
        let root = Folder::new("sorted manuscript");
        root.put("a.md", "# Zoo");
        root.put("b.md", "# Apple");
        let mut app = window(&ctx, &data);
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.desk.collective = true;
        app.order = Sort::Title;
        app.filter();
        let mut p = Panel::export(None);
        let Panel::Export { options, order, .. } = &mut p else {
            unreachable!()
        };
        options.combined = true;
        *order = app.chapter_order(&app.target_entries());
        assert_eq!(*order, [1, 0]);
        app.drafts.start(&p);
        let Panel::Export { order, .. } = &mut p else {
            unreachable!()
        };
        order.swap(0, 1);
        app.checkpoint_form(&p);
        drop(app);
        let mut app = window(&ctx, &data);
        resume(&mut app, &ctx);
        let Some(Panel::Export { order, .. }) = &app.panel else {
            panic!("{}", app.drafts.error)
        };
        assert_eq!(order, &[0, 1]);
        assert_eq!(app.selection_indices(), [1, 0]);
    }

    #[test]
    fn combined_draft_keeps_the_original_visible_chapters_when_files_are_added() {
        let ctx = Context::default();
        let data = Folder::new("publication recovery");
        let root = Folder::new("manuscript");
        let a = root.put("a.md", "# Opening");
        let b = root.put("b.md", "# Ending");
        let mut app = window(&ctx, &data);
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.filter();
        let mut p = Panel::export(None);
        let Panel::Export { options, .. } = &mut p else {
            unreachable!()
        };
        options.visible = true;
        options.combined = true;
        app.drafts.start(&p);
        let Panel::Export { options, order, .. } = &mut p else {
            unreachable!()
        };
        let mut front = crate::publication::Publication::from_settings(&Default::default());
        front.cover.enabled = true;
        front.cover.title = "Øyene".into();
        front.contents = true;
        front.contents_depth = ark_desktop::document::ContentsDepth::try_from(2).unwrap();
        options.front = Some(front.clone());
        *order = vec![1, 0];
        app.checkpoint_form(&p);
        drop(app);
        root.put("aa.md", "# Unfinished draft");
        let mut app = window(&ctx, &data);
        resume(&mut app, &ctx);
        let Some(Panel::Export { options, order, .. }) = &app.panel else {
            panic!("{}", app.drafts.error);
        };
        assert!(!options.visible && options.front.as_ref() == Some(&front));
        assert_eq!(order, &[1, 0]);
        assert_eq!(
            app.targets()
                .into_iter()
                .map(|s| s.path)
                .collect::<Vec<_>>(),
            [a, b]
        );
    }

    #[test]
    fn temporary_export_retains_chapter_order_and_clears_after_success() {
        let ctx = Context::default();
        let data = Folder::new("temporary recovery");
        let root = Folder::new("temporary chapters");
        let output = Folder::new("temporary output");
        root.put("a.md", "# A");
        root.put("b.md", "# B");
        let mut app = window(&ctx, &data);
        app.batch = Some(root.scan());
        let mut p = Panel::export(None);
        app.drafts.start(&p);
        let Panel::Export { options, order, .. } = &mut p else {
            unreachable!()
        };
        options.combined = true;
        options.pattern = "Håndbok".into();
        *order = vec![1, 0];
        app.checkpoint_form(&p);
        drop(app);
        let mut app = window(&ctx, &data);
        resume(&mut app, &ctx);
        assert!(app.root.is_none() && app.batch.is_some());
        let Some(Panel::Export {
            options,
            order,
            preview: None,
            ..
        }) = app.panel.take()
        else {
            panic!()
        };
        assert_eq!(options.pattern, "Håndbok");
        assert_eq!(order, [1, 0]);
        assert!(options.combined);
        let mut sources = app.targets();
        sources.reverse();
        app.begin(&ctx, Work::Export(sources, Some(output.0.clone()), options));
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.job.is_some() {
            app.poll(&ctx);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(output.0.join("Håndbok.pdf").is_file());
        assert!(!data.0.join("Recovery/draft.json").exists());
    }

    #[test]
    fn project_draft_preserves_incomplete_terms_and_detects_a_newer_project() {
        let ctx = Context::default();
        let data = Folder::new("project recovery");
        let root = Folder::new("unsaved settings");
        let mut app = window(&ctx, &data);
        app.root = Some(root.0.clone());
        let mut project = project::Project::open(&root.0).unwrap();
        project.save().unwrap();
        let mut panel = Panel::Project(Box::new(panels::ProjectEditor::new(
            project.clone(),
            options::ProjectTab::Terms,
        )));
        app.drafts.start(&panel);
        let Panel::Project(editor) = &mut panel else {
            unreachable!()
        };
        editor
            .data
            .rules
            .terms
            .push(["Uferdig".into(), String::new()]);
        editor.data.values.author = "Åse".into();
        app.checkpoint_form(&panel);
        drop(app);
        let mut app = window(&ctx, &data);
        resume(&mut app, &ctx);
        let Some(Panel::Project(e)) = app.panel else {
            panic!("{}", app.drafts.error)
        };
        assert_eq!(e.data.values.author, "Åse");
        assert_eq!(e.data.rules.terms[0][0], "Uferdig");
        drop(app.drafts);
        project.values.author = "New author".into();
        project.save().unwrap();
        let mut app = window(&ctx, &data);
        resume(&mut app, &ctx);
        assert!(app.panel.is_none());
        assert!(app.drafts.error.contains("changed on disk"));
        assert!(data.0.join("Recovery/draft.json").exists());
        assert_eq!(
            project::Project::open(&root.0).unwrap().values.author,
            "New author"
        );
    }

    #[test]
    fn recovered_new_project_needs_explicit_creation() {
        let ctx = Context::default();
        let data = Folder::new("Project recovery");
        let parent = Folder::new("New projects");
        let form: project_setup::NewProject = serde_json::from_value(serde_json::json!({
            "name":"Ny bok", "parent":parent.0, "follow":true
        }))
        .unwrap();
        {
            let mut app = window(&ctx, &data);
            app.drafts
                .start(&Panel::NewProject(Default::default(), String::new()));
            app.checkpoint_form(&Panel::NewProject(form.clone(), String::new()));
            assert!(app.drafts.dirty());
        }
        let mut app = window(&ctx, &data);
        resume(&mut app, &ctx);
        assert!(matches!(app.panel,Some(Panel::NewProject(restored,_)) if restored==form));
        assert!(!parent.0.join("Ny bok").exists());
    }

    #[test]
    fn unreadable_and_reverted_drafts_are_handled_independently() {
        let ctx = Context::default();
        let data = Folder::new("bad recovery");
        let file = data.put("Recovery/draft.json", "broken");
        let mut app = window(&ctx, &data);
        assert!(app.notice.contains("Could not read"));
        let blank = Panel::NewFolder(String::new(), String::new());
        app.drafts.start(&blank);
        app.checkpoint_form(&Panel::NewFolder("Plan".into(), String::new()));
        assert!(file.is_file());
        app.checkpoint_form(&blank);
        assert!(!app.drafts.dirty() && !file.exists());
        assert_eq!(
            fs::read_to_string(file.with_extension("damaged-0.json")).unwrap(),
            "broken"
        );
    }
}

#[test]
fn task_history_is_private_until_apply() {
    let mut session = Session::default();
    let mut c = update::Changes::default();
    for apply in [false, true] {
        session.enter_task(&c);
        c.header = Some(Default::default());
        session.leave_task(&mut c, apply);
        assert_eq!(c.header.is_some(), apply);
        assert_eq!(session.history.undo.len(), usize::from(apply));
    }
}
