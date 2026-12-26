use super::*;
use ark_desktop::companion::{self, Choice, Task};

impl Studio {
    pub(super) fn new_markdown(&mut self, ctx: &Context) {
        let Some(root) = self.root.as_deref() else {
            return;
        };
        if let Some(writer) = self.writer(Task::NewDocument, root)
            && let Some(path) = self.create_markdown(ctx, native::save_document_in)
        {
            self.launch_writer(writer, path, Task::CreatedDocument);
        }
    }

    pub(super) fn create_markdown(
        &mut self,
        ctx: &Context,
        choose: impl FnOnce(&Path, &str) -> Option<PathBuf>,
    ) -> Option<PathBuf> {
        let root = self.root.clone()?;
        let mut path = choose(&root, tr("Untitled.md", "Uten navn.md"))?;
        if path.extension().is_none() {
            path.set_extension("md");
        }
        let inside = path
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .is_some_and(|p| p.starts_with(&root));
        let project = self.library.project.as_deref().filter(|_| inside);
        match library::create_markdown(&path, project) {
            Ok(()) => {
                if inside {
                    let mut problem = None;
                    if self.library.fixed().is_some()
                        && !cfg!(test)
                        && native::studio_continue(
                            tr(
                                "Include this new file in the fixed list?",
                                "Ta med den nye filen i den faste listen?",
                            ),
                            tr("Add to project", "Legg til i prosjektet"),
                        )
                    {
                        let result = (|| -> io::Result<()> {
                            let file = path.canonicalize()?;
                            let key = categories::key(
                                file.strip_prefix(&root)
                                    .map_err(|_| ark_desktop::file_io::changed())?,
                            )?;
                            let mut p = self.library.project.as_deref().unwrap().clone();
                            p.rules
                                .reconnect(&[], &Default::default(), &BTreeSet::from([key]))?;
                            p.save()
                        })();
                        if let Err(e) = result {
                            problem = Some(tr_format!(
                                "File created outside the list · {e}",
                                "Fil opprettet utenfor listen · {e}"
                            ));
                        }
                    }
                    self.query.clear();
                    self.search = Default::default();
                    self.filter = Filter::All;
                    self.category = None;
                    self.desk.reset_scope();
                    self.clear_marks();
                    self.folder = None;
                    self.begin(
                        ctx,
                        Work::Scan {
                            root,
                            focus: Some(path.canonicalize().unwrap_or_else(|_| path.clone())),
                            refresh: true,
                        },
                    );
                    if let Some(message) = problem {
                        self.notice = message;
                    }
                }
                Some(path)
            }
            Err(e) => {
                self.panel = Some(Panel::Report(Report {
                    title: tr(
                        "Cannot create Markdown file",
                        "Kan ikke opprette Markdown-fil",
                    )
                    .into(),
                    messages: vec![e.to_string()],
                    ..Default::default()
                }));
                None
            }
        }
    }
    pub(super) fn edit(&mut self) {
        let Some(entry) = self.selected() else { return };
        self.edit_path(entry.source.path.clone());
    }

    pub(super) fn edit_path(&mut self, path: PathBuf) {
        if let Some(writer) = self.writer(Task::EditDocument, &path) {
            self.launch_writer(writer, path, Task::EditDocument);
        }
    }

    fn writer(&self, task: Task, path: &Path) -> Option<PathBuf> {
        #[cfg(windows)]
        let saved = self.preferences.linje.as_deref();
        #[cfg(target_os = "macos")]
        let saved = None;
        companion::writer(saved).or_else(|| writer_options(task, path, false))
    }

    fn launch_writer(&mut self, writer: PathBuf, path: PathBuf, task: Task) {
        // A new file has already been saved. Retry only the launch, never creation.
        if companion::open_writer(&writer, &path) {
            #[cfg(windows)]
            self.remember_writer(writer);
            return;
        }
        let Some(other) = writer_options(task, &path, true) else {
            return;
        };
        if companion::open_writer(&other, &path) {
            #[cfg(windows)]
            self.remember_writer(other);
        } else {
            native::document_message(
                tr(
                    "Could not open Linje Writer",
                    "Kunne ikke åpne Linje Writer",
                ),
                tr(
                    "Check the installation. The Markdown file is still saved.",
                    "Sjekk installasjonen. Markdown-filen er fortsatt lagret.",
                ),
            );
        }
    }

    #[cfg(windows)]
    fn remember_writer(&mut self, opened: PathBuf) {
        if self.preferences.linje.as_ref() != Some(&opened) {
            self.preferences.linje = Some(opened);
            self.save_preferences();
        }
    }
}

fn writer_options(task: Task, path: &Path, failed: bool) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let path = path.to_owned();
        native::after_event(move || {
            if let Choice::Alternative = task.prompt(failed) {
                ui::show_file(&path);
            }
        });
        None
    }
    #[cfg(windows)]
    match task.prompt(failed) {
        Choice::Located(exe) => Some(exe),
        Choice::Alternative => {
            ui::show_file(path);
            None
        }
        Choice::Cancel => None,
    }
}
