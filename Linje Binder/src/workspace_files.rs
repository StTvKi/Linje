use super::*;

impl Studio {
    pub(super) fn refresh(&mut self, ctx: &Context) {
        if let Some(root) = self.root.clone() {
            self.begin(
                ctx,
                Work::Scan {
                    root,
                    focus: self.selected().map(|e| e.source.path.clone()),
                    refresh: true,
                },
            );
        }
    }
    pub(super) fn open(&mut self, ctx: &Context, path: PathBuf) {
        match path.canonicalize() {
            Ok(root) if self.preferences.project_names.contains_key(&root) => {
                self.begin(ctx, Work::OpenRecent(root))
            }
            Ok(root) => self.begin(
                ctx,
                Work::Scan {
                    root,
                    focus: None,
                    refresh: false,
                },
            ),
            Err(e) => {
                self.notice = tr_format!(
                    "Cannot open {} · {e}",
                    "Kan ikke åpne {} · {e}",
                    path.display()
                )
            }
        }
    }
    pub(super) fn begin(&mut self, ctx: &Context, work: Work) {
        if self.job.is_some() {
            return;
        }
        let omitted = match &work {
            Work::Export(items, _, opts) => self.check_export(items, opts.visible),
            Work::Publish(items, ..) => self.check_export(items, false),
            Work::Review(..) | Work::Update(..)
                if self.batch.is_none() && self.library.inventory.unsafe_project =>
            {
                self.notice = tr(
                    "Check the project file before updating.",
                    "Sjekk prosjektfilen før oppdatering.",
                )
                .into();
                return;
            }
            Work::Update(_, changes) => Some(
                self.gaps(
                    changes.batch.scope,
                    self.prepared.as_ref().is_some_and(|t| {
                        t.folder.header.paths.first().is_some_and(|p| {
                            Path::new(p)
                                .file_name()
                                .is_some_and(project::is_project_file)
                        })
                    }),
                )
                .len(),
            ),
            _ => Some(0),
        };
        let Some(omitted) = omitted else { return };
        self.notice.clear();
        match Job::start_checked(ctx, work, omitted, self.prepared.take()) {
            Ok(job) => self.job = Some(job),
            Err(e) => self.notice = e.to_string(),
        }
        ctx.request_repaint();
    }
    pub(super) fn poll(&mut self, ctx: &Context) {
        let Some(result) = self.job.as_mut().and_then(Job::poll) else {
            return;
        };
        self.job = None;
        let restoring = self.drafts.prompt == Some(drafts::Prompt::Resume);
        match result {
            Err(e) => {
                self.notice = if e.kind() == io::ErrorKind::Interrupted {
                    tr("Cancelled", "Avbrutt").into()
                } else {
                    e.to_string()
                };
                if e.kind() != io::ErrorKind::Interrupted
                    && self.root.as_ref().is_some_and(|r| r.metadata().is_err())
                {
                    self.library.inventory.unsafe_project = true;
                    self.browser.invalidate();
                    self.notice =
                        tr_format!("Folder unavailable · {e}", "Mappe utilgjengelig · {e}");
                    if !self.library.errors.contains(&self.notice) {
                        self.library.errors.push(self.notice.clone());
                    }
                }
                if restoring || (self.panel.is_none() && self.drafts.dirty()) {
                    self.drafts.prompt = Some(drafts::Prompt::Resume);
                    self.drafts.error.clone_from(&self.notice);
                }
            }
            Ok(Output::BackToExport) => {}
            Ok(Output::Unavailable(path, problem)) => {
                if self.root.is_some() || !self.preferences.recent.contains(&path) {
                    self.notice = format!(
                        "{} · {} · {}",
                        problem.label(),
                        path.display(),
                        problem.hint()
                    );
                }
                self.recent.failed_open(path, problem);
            }
            Ok(Output::Library {
                root,
                focus,
                refresh,
                mut library,
                import,
            }) => {
                if refresh && self.root.as_ref() == Some(&root) {
                    if self.library.project.is_some() && library.project.is_none() {
                        self.notice = tr(
                            "Project file missing or unreadable. Restore it and refresh.",
                            "Prosjektfilen mangler eller kan ikke leses. Gjenopprett og oppdater.",
                        )
                        .into();
                        self.library.inventory.unsafe_project = true;
                        self.browser.invalidate();
                        if !self.library.errors.contains(&self.notice) {
                            self.library.errors.push(self.notice.clone());
                        }
                        return;
                    }
                    library.compare(&self.library, &self.marked, &self.matches);
                }
                let checked: BTreeSet<_> = self.checked_paths().filter(|_| refresh).collect();
                if !refresh || library.fixed().is_some() {
                    self.suggest_list = false;
                }
                if !refresh {
                    self.images = Default::default();
                    self.query.clear();
                    self.search = Default::default();
                    self.order = Sort::Reading;
                    self.filter = Filter::All;
                    self.folder = None;
                    self.desk.reset_scope();
                    self.desk.categories = library.project.as_ref().is_some_and(|p| {
                        p.rules.categories.follow_folders || !p.rules.categories.paths.is_empty()
                    });
                }
                if let Some(project) = library.project.as_deref()
                    && (!refresh
                        || self.library.project.is_none()
                        || self.preferences.recent.contains(&root))
                    && self.preferences.record(
                        &root,
                        project,
                        &library,
                        !refresh || self.library.project.is_none(),
                    )
                {
                    self.save_preferences();
                }
                self.recent = Default::default();
                if !refresh {
                    self.warnings = Default::default();
                }
                self.root = Some(root);
                self.tree = categories::Tree::build(&library);
                if !refresh
                    || self.category.as_ref().is_some_and(|path| {
                        !path.is_empty() && !self.tree.rows.iter().any(|(p, _)| p == path)
                    })
                {
                    self.category = None;
                    self.desk.collective = false;
                }
                let keep_position = refresh
                    && self
                        .selected()
                        .is_some_and(|e| Some(&e.source.path) == focus.as_ref());
                let occurrence = self.search.current_occurrence();
                self.monitor = Default::default();
                self.library = library;
                if refresh {
                    self.browser.invalidate();
                } else {
                    self.browser = ui::Browser::opened();
                    self.book_preview = None;
                    self.book_view.clear();
                    self.book_sync.reset_document();
                }
                self.marked = self
                    .library
                    .entries
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| checked.contains(&e.source.path).then_some(i))
                    .collect();
                if self.desk.folder.as_ref().is_some_and(|folder| {
                    !self
                        .library
                        .entries
                        .iter()
                        .any(|e| e.folder().starts_with(folder))
                        && !self
                            .library
                            .inventory
                            .gaps
                            .iter()
                            .any(|g| g.path.starts_with(folder))
                }) {
                    self.desk.folder = None;
                    self.desk.collective = false;
                }
                let set = self.images.snapshot();
                for e in &mut self.library.entries {
                    e.attach_images(&set);
                }
                // All views must use the same approved images from this session.
                if self.book_preview.is_some() {
                    self.refresh_book();
                }
                self.folders = self
                    .library
                    .entries
                    .iter()
                    .map(|e| e.folder().to_owned())
                    .chain(
                        self.library
                            .inventory
                            .gaps
                            .iter()
                            .filter_map(|g| g.path.parent().map(Path::to_owned)),
                    )
                    .collect();
                if self
                    .folder
                    .as_ref()
                    .is_some_and(|p| !self.folders.contains(p))
                {
                    self.folder = None
                }
                let selected = self
                    .library
                    .entries
                    .iter()
                    .position(|e| Some(&e.source.path) == focus.as_ref());
                self.select(selected);
                if refresh {
                    self.layout_at = Instant::now();
                }
                self.filter();
                if keep_position && let Some(selected) = selected {
                    self.resume_search(selected, occurrence);
                    if self.current == Some(selected) {
                        self.sync.reset_preview = false;
                    }
                }
                if import {
                    self.create_from_open_folder();
                } else if restoring {
                    self.restore_form()
                }
            }
            Ok(Output::Collected(collected, export)) => {
                let batch = self.batch.get_or_insert_with(Library::default);
                batch.entries.extend(collected.entries);
                let set = self.batch_images.snapshot();
                for e in &mut batch.entries {
                    e.attach_images(&set);
                }
                batch
                    .entries
                    .sort_by(|a, b| a.source.path.cmp(&b.source.path));
                batch
                    .entries
                    .dedup_by(|a, b| a.source.path == b.source.path);
                batch.errors.extend(collected.errors);
                if restoring {
                    self.restore_form()
                } else {
                    self.panel = Some(Panel::Pick(export));
                }
            }
            Ok(Output::Review(mut ready, changes, mut messages, pending)) => {
                let set = self.image_session().snapshot();
                for s in &mut ready {
                    s.images = set.clone();
                }
                let project = match self.panel.take() {
                    Some(Panel::Project(editor)) => Some(editor),
                    _ => None,
                };
                let gaps = self.gaps(changes.batch.scope, project.is_some());
                if !gaps.is_empty() {
                    messages.extend(
                        gaps.iter()
                            .map(|g| format!("{}\n{}", g.path.display(), g.problem.label())),
                    );
                }
                let preview = if changes.batch.scope == batch::Scope::Pending {
                    ready.first().map(|source| {
                        Box::new(panels::ReviewPages::load(
                            0,
                            Preview::proposed(source, &changes, &self.date),
                        ))
                    })
                } else {
                    None
                };
                self.panel = Some(Panel::Review {
                    project,
                    pending,
                    renew: false,
                    renewal_day: library::today(),
                    renewal_name: String::new(),
                    page: 0,
                    preview,
                    ready,
                    changes,
                    messages,
                })
            }
            Ok(Output::Report(report)) => {
                if !report.nothing_written {
                    self.drafts.finish(&mut self.notice);
                }
                self.panel = Some(Panel::Report(report));
            }
        }
        ctx.request_repaint();
    }
}

#[derive(Default)]
pub(super) struct Monitor {
    active: desktop::FileWatch,
    folder: Option<std::sync::mpsc::Receiver<bool>>,
    check_folder: bool,
    retry: Option<Instant>,
}

impl Studio {
    // File checks are advisory. Every write and export still verifies its own inputs.
    pub(super) fn check_workspace(&mut self, ctx: &Context, focused: bool) {
        let Some(root) = self.root.as_ref() else {
            return;
        };
        if focused && !self.was_focused {
            self.monitor.active.reset();
            self.monitor.check_folder = true;
        }
        if self.busy() {
            return;
        }
        if let Some(at) = self.monitor.retry {
            if at > Instant::now() {
                ctx.request_repaint_after(at.saturating_duration_since(Instant::now()));
                return;
            }
            self.monitor.retry = None;
            self.monitor.check_folder = true;
        }
        if let Some(entry) = self.current.and_then(|i| self.library.entries.get(i)) {
            self.monitor
                .active
                .indexed(ctx, &entry.source.path, &entry.source.stamp);
        } else {
            self.monitor.active.reset();
        }
        let mut refresh = self.monitor.active.changed;
        if let Some(rx) = &self.monitor.folder {
            match rx.try_recv() {
                Ok(changed) => {
                    self.monitor.folder = None;
                    refresh |= changed;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.monitor.folder = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => (),
            }
        }
        if refresh {
            // Bound retries on disconnected volumes. A successful scan resets the monitor.
            self.monitor.active.reset();
            self.monitor.retry = Some(Instant::now() + Duration::from_secs(10));
            self.refresh(ctx);
            return;
        }
        if self.monitor.check_folder && self.monitor.folder.is_none() {
            self.monitor.check_folder = false;
            let project = self.library.project.clone();
            let root = root.clone();
            let paths: Vec<_> = self
                .library
                .entries
                .iter()
                .map(|e| e.source.path.clone())
                .collect();
            let chapters: Vec<_> = if self.active_view() != ui::View::Document {
                self.library
                    .entries
                    .iter()
                    .map(|e| (e.source.path.clone(), e.source.stamp.clone()))
                    .collect()
            } else {
                Vec::new()
            };
            let gaps: Vec<_> = self
                .library
                .inventory
                .gaps
                .iter()
                .filter(|g| g.problem != inventory::Problem::Returned)
                .map(|g| root.join(&g.path))
                .collect();
            let (tx, rx) = std::sync::mpsc::channel();
            let repaint = ctx.clone();
            if std::thread::Builder::new()
                .name("Binder folder check".into())
                .spawn(move || {
                    let changed = project.map_or_else(
                        || project::config_path(&root).is_ok_and(|path| path.is_file()),
                        |p| p.verify().is_err(),
                    ) || paths.iter().any(|p| !p.is_file())
                        || gaps.iter().any(|p| p.is_file())
                        || chapters.iter().any(|(path, stamp)| {
                            ark_desktop::file_io::revision(path).as_ref().ok() != Some(stamp)
                        });
                    if tx.send(changed).is_ok() {
                        repaint.request_repaint();
                    }
                })
                .is_ok()
            {
                self.monitor.folder = Some(rx);
            }
        }
    }
}
