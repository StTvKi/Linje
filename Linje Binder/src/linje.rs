use super::*;

impl Studio {
    pub(super) fn new_markdown(&mut self, ctx: &Context) {
        if self.linje_available()
            && let Some(path) = self.create_markdown(ctx, native::save_document_in)
        {
            self.edit_path(path);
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
    #[cfg(target_os = "macos")]
    pub(super) fn linje_available(&mut self) -> bool {
        if ark_desktop::companion::linje().is_some() {
            return true;
        }
        self.notice = tr(
            "Install Linje Writer in Applications or beside Linje Binder.",
            "Installer Linje Writer i Programmer eller ved siden av Linje Binder.",
        )
        .into();
        false
    }
    #[cfg(windows)]
    pub(super) fn linje_available(&mut self) -> bool {
        if self.preferences.linje.as_ref().is_some_and(|p| {
            p.is_file()
                && p.file_name()
                    .is_some_and(|s| s.eq_ignore_ascii_case("Linje Writer.exe"))
        }) {
            return true;
        }
        let Some(exe) = ark_desktop::companion::locate("Linje Writer") else {
            return false;
        };
        if !exe
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("Linje Writer.exe"))
        {
            self.notice = tr("Choose Linje Writer.exe.", "Velg Linje Writer.exe.").into();
            return false;
        }
        self.preferences.linje = Some(exe);
        self.save_preferences();
        true
    }
    pub(super) fn edit_path(&mut self, path: PathBuf) {
        #[cfg(target_os = "macos")]
        let result = ark_desktop::companion::linje()
            .ok_or_else(|| io::Error::other("Install Linje Writer to edit Markdown."))
            .and_then(|mut command| command.arg(&path).status())
            .and_then(|s| {
                if s.success() {
                    Ok(())
                } else {
                    Err(io::Error::other(tr(
                        "Install Linje Writer in Applications or beside Linje Binder.",
                        "Installer Linje Writer i Programmer eller ved siden av Linje Binder.",
                    )))
                }
            });
        #[cfg(windows)]
        let result = {
            if !self.linje_available() {
                return;
            }
            std::process::Command::new(self.preferences.linje.as_ref().unwrap())
                .arg(&path)
                .spawn()
                .map(|_| ())
        };
        if let Err(e) = result {
            self.notice = tr_format!(
                "Could not open {} in Linje Writer · {e}",
                "Kunne ikke åpne {} i Linje Writer · {e}",
                path.display()
            )
        }
    }
}
