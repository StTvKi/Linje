//! Explicit project creation. Opening a plain folder remains read-only.
use super::*;
use ark_desktop::dialog;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewProject {
    name: String,
    parent: Option<PathBuf>,
    follow: bool,
}

impl NewProject {
    fn create(&self) -> io::Result<PathBuf> {
        template::safe_name(&self.name)?;
        let parent = self
            .parent
            .as_deref()
            .filter(|p| p.is_absolute())
            .ok_or_else(|| io::Error::other(tr("Choose a location.", "Velg plassering.")))?;
        let root = parent.canonicalize()?.join(&self.name);
        std::fs::create_dir(&root).map_err(|err| {
            if err.kind() == io::ErrorKind::AlreadyExists {
                io::Error::other(tr(
                    "That folder already exists. Open it or choose another name.",
                    "Mappen finnes allerede. Åpne den eller velg et annet navn.",
                ))
            } else {
                err
            }
        })?;
        let save = || {
            let mut data = project::Project::open(&root)?;
            if data.saved() {
                return Err(ark_desktop::file_io::changed());
            }
            data.values.name.clone_from(&self.name);
            data.start_empty();
            if !self.follow {
                data.rules.document_list = Some(membership::DocumentList::new(vec![]));
            }
            data.save()
        };
        if let Err(e) = save() {
            // Only remove our own newly created folder if still empty.
            let _ = std::fs::remove_dir(&root);
            return Err(e);
        }
        Ok(root)
    }

    fn fields(&mut self, ui: &mut egui::Ui, error: &mut String) {
        let label = ui.label(tr("Project name", "Prosjektnavn"));
        let name = ui
            .add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY))
            .labelled_by(label.id);
        if name.changed() {
            error.clear();
        }
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.label(tr("Location", "Plassering"));
            if ui.button(tr("Choose Folder…", "Velg mappe…")).clicked()
                && let Some(path) = native::batch_folder()
            {
                self.parent = Some(path);
                error.clear();
            }
        });
        if let Some(parent) = &self.parent {
            let path = parent.join(&self.name).display().to_string();
            ui.add(egui::Label::new(&path).truncate())
                .on_hover_text(&path);
        } else {
            ui.weak(tr(
                "Binder creates a folder with the project name.",
                "Binder oppretter en mappe med prosjektnavnet.",
            ));
        }
        ui.add_space(6.);
        chrome::section(ui, tr("Documents", "Dokumenter"));
        ui.radio_value(
            &mut self.follow,
            false,
            tr("Fixed document list", "Fast dokumentliste"),
        );
        ui.radio_value(&mut self.follow, true, tr("Follow folder", "Følg mappen"));
        ui.weak(if self.follow {
            tr(
                "Include all Markdown files when the folder is scanned.",
                "Ta med alle Markdown-filer når mappen leses.",
            )
        } else {
            tr(
                "Choose which files to include and see missing files when you reopen the project.",
                "Velg hvilke filer som skal med. Binder varsler om manglende filer når du åpner prosjektet igjen.",
            )
        });
    }

    pub fn show(&mut self, ctx: &Context, studio: &mut Studio, error: &mut String) -> (bool, bool) {
        let r = dialog::show(
            ctx,
            ("new-project", tr("New Project", "Nytt prosjekt")),
            dialog::Size::Small,
            |_| {},
            0,
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    self.fields(ui, error);
                });
                (
                    !self.name.trim().is_empty() && self.parent.is_some(),
                    error.clone(),
                )
            },
            |ui, (ready, error)| {
                let actions = (
                    ui.add_enabled(
                        ready,
                        chrome::primary(tr("Create Project", "Opprett prosjekt")),
                    )
                    .clicked(),
                    ui.button(tr("Cancel", "Avbryt")).clicked(),
                );
                studio.drafts.footer_status(ui, &error, !error.is_empty());
                actions
            },
        );
        if r.inner.0 {
            match self.create() {
                Ok(path) => {
                    studio.begin(ctx, Work::OpenRecent(path));
                    return (true, false);
                }
                Err(e) => *error = e.to_string(),
            }
        }
        (false, r.inner.1 || r.should_close())
    }
}

impl project::Project {
    pub fn start_empty(&mut self) {
        self.values.on_pages = false;
        let defaults = ark_desktop::document::Settings::default();
        self.rules.style = defaults.document_style;
        self.rules.paper = Some(defaults.layout.paper);
        self.rules.landscape = Some(defaults.layout.landscape);
        self.rules.numbered = Some(defaults.numbered_headings);
        self.rules.contents = Some(defaults.contents);
        self.rules.contents_depth = Some(defaults.contents_depth);
        let mut front = publication::Publication::from_settings(&defaults);
        front.set_margin_defaults([&defaults.header, &defaults.footer]);
        self.rules.publication = Some(front);
        self.rules.measures = Some(defaults.layout);
        self.rules.header = Some(defaults.header);
        self.rules.footer = Some(defaults.footer);
    }
}

impl Studio {
    pub fn import_folder(&mut self, ctx: &Context, root: PathBuf) {
        match root.canonicalize() {
            Ok(path) if path.is_dir() => self.begin(ctx, Work::Import(path)),
            _ => self.notice = tr("Folder unavailable", "Mappen er utilgjengelig").into(),
        }
    }

    pub fn create_from_open_folder(&mut self) {
        if self.busy() || self.library.project.is_some() || self.library.inventory.unsafe_project {
            return;
        }
        self.edit_project(None);
        if let Some(Panel::Project(editor)) = &mut self.panel {
            if editor.data.saved() {
                self.panel = None;
                self.notice = tr(
                    "Project changed. Refresh the folder first.",
                    "Prosjektet er endret. Oppdater mappen først.",
                )
                .into();
                return;
            }
            editor.data.rules.document_list = Some(self.library.initial_list(&editor.data.rules));
        }
    }

    pub fn close_project(&mut self) {
        if self.root.is_none()
            || self.busy()
            || self.drafts.dirty()
            || self.paused_properties.is_some()
        {
            return;
        }
        self.live = Default::default();
        self.root = None;
        self.library = Library::default();
        self.monitor = Default::default();
        self.images = Default::default();
        self.batch_images = Default::default();
        self.desk = Default::default();
        self.browser = Default::default();
        self.tree = Default::default();
        self.folder = None;
        self.folders.clear();
        self.category = None;
        self.search = Default::default();
        self.filter = Filter::All;
        self.order = Sort::Reading;
        self.selection = Default::default();
        self.visible.clear();
        self.matches.clear();
        self.select(None);
        self.book_preview = None;
        self.book_view.clear();
        self.book_sync.reset_document();
        self.suggest_list = false;
        self.recent = Default::default();
        self.notice.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{recent::Section, tests::Folder};
    use std::fs;

    fn wait(app: &mut Studio, ctx: &Context) {
        let end = Instant::now() + Duration::from_secs(5);
        while app.job.is_some() {
            app.poll(ctx);
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn creation_is_exclusive_and_empty_projects_survive_reopening() {
        let dir = Folder::new("Prosjektmapper");
        let data = Folder::new("Preferences");
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), Default::default());
        app.directory = Some(data.0.clone());
        let mut form = NewProject {
            name: "../x".into(),
            parent: Some(dir.0.clone()),
            ..Default::default()
        };
        assert!(form.create().is_err());
        let mut roots = vec![];
        for n in 0..8 {
            form.name = format!("Årsplan ø {n}");
            form.follow = n == 6;
            let path = form.create().unwrap();
            let original = fs::read(path.join(project::FILE)).unwrap();
            assert!(form.create().is_err());
            assert_eq!(original, fs::read(path.join(project::FILE)).unwrap());
            app.begin(&ctx, Work::OpenRecent(path.clone()));
            wait(&mut app, &ctx);
            assert_eq!(app.root.as_ref(), Some(&path));
            let p = app.library.project.as_ref().unwrap();
            assert_eq!(p.values.name, form.name);
            assert_eq!(
                p.rules.style,
                Some(ark_desktop::document::DocumentStyle::Contemporary)
            );
            assert_eq!(app.library.fixed().is_some(), !form.follow);
            assert_eq!(app.preferences.project_info[&path].documents, Some(0));
            app.action(&ctx, native::STUDIO_LIBRARY);
            assert!(app.root.is_none() && app.library.project.is_none());
            roots.push(path);
        }
        app.preferences
            .project_info
            .get_mut(&roots[0])
            .unwrap()
            .favorite = true;
        app.preferences
            .project_info
            .get_mut(&roots[1])
            .unwrap()
            .archived = true;
        app.save_preferences();
        let mut prefs: Preferences = preferences::load(&data.0).unwrap();
        assert_eq!(prefs.recent.len(), 8);
        assert_eq!(prefs.projects(Section::Active, "")[0], &roots[0]);
        assert_eq!(prefs.projects(Section::Favorites, "ÅRSPLAN"), [&roots[0]]);
        // Search includes the parent path, whose temporary name contains "ø <pid>".
        assert_eq!(prefs.projects(Section::Active, "prosjektmapper").len(), 7);
        assert_eq!(
            prefs.projects(Section::Archived, "Årsplan ø 1"),
            [&roots[1]]
        );
        assert_eq!(prefs.projects(Section::Active, "ÅRSPLAN Ø 7"), [&roots[7]]);
        let new = dir.0.join("Flyttet");
        fs::rename(&roots[0], &new).unwrap();
        assert!(recent::read(&roots[0]).is_err());
        let project = recent::read(&new).unwrap();
        prefs.relocate(&roots[0], &new, &project);
        assert_eq!(prefs.projects(Section::Favorites, "flyttet"), [&new]);
        assert!(!prefs.project_info.contains_key(&roots[0]));
        prefs.forget(&new);
        prefs.private_recent = true;
        assert!(!prefs.record(&new, &project, &Library::default(), true));
        assert!(!prefs.project_info.contains_key(&new));
        assert!(recent::read(&new).is_ok());
    }

    #[test]
    fn import_is_reviewed_and_missing_members_are_reported_after_restart() {
        let dir = Folder::new("Import");
        let chapter = dir.put("Del A/Ø.md", "# Ø");
        dir.put("B.md", "# B");
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), Default::default());
        app.import_folder(&ctx, dir.0.clone());
        wait(&mut app, &ctx);
        assert!(!dir.0.join(project::FILE).exists());
        app.action(&ctx, native::STUDIO_LIBRARY);
        assert_eq!(app.root.as_ref(), Some(&dir.0));
        let Some(Panel::Project(mut editor)) = app.panel.take() else {
            panic!("review missing")
        };
        assert_eq!(
            editor.data.rules.document_list.as_ref().unwrap().files,
            ["B.md", "Del A/Ø.md"]
        );
        editor.prepare(&app.library).unwrap();
        editor.data.save().unwrap();
        assert_eq!(fs::read_to_string(&chapter).unwrap(), "# Ø");
        assert!(jobs::run(Work::Import(dir.0.clone()), |_| true).is_err());
        app.refresh(&ctx);
        wait(&mut app, &ctx);
        app.mark_visible();
        app.close_project();
        assert!(
            app.selection.marked.is_empty()
                && app.visible.is_empty()
                && app.selection.current.is_none()
        );
        fs::rename(chapter, dir.0.join("C.md")).unwrap();
        app.open(&ctx, dir.0.clone());
        wait(&mut app, &ctx);
        let info = &app.preferences.project_info[&dir.0];
        assert_eq!((info.documents, info.missing), (Some(1), 1));
        assert_eq!(app.library.inventory.others.len(), 1);
        app.close_project();
        fs::rename(dir.0.join(project::FILE), dir.0.join("backup")).unwrap();
        app.open(&ctx, dir.0.clone());
        wait(&mut app, &ctx);
        assert!(app.root.is_none());
        assert_eq!(app.recent.problems[&dir.0], recent::Problem::Missing);
        assert!(!dir.0.join(project::FILE).exists());
    }
}
