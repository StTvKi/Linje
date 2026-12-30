//! The project library stores shortcuts and last scan results. The project file remains the source of truth.
use crate::locale::pick as tr;
use crate::{Preferences, project::Project};
use eframe::egui::Context;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};

pub fn name<'a>(root: &'a Path, project: Option<&'a Project>) -> std::borrow::Cow<'a, str> {
    if let Some(title) = project
        .map(|p| p.values.name.trim())
        .filter(|name| !name.is_empty())
    {
        return title.into();
    }
    root.file_name()
        .unwrap_or(root.as_os_str())
        .to_string_lossy()
}

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Info {
    pub favorite: bool,
    pub archived: bool,
    pub opened: String,
    pub documents: Option<usize>,
    pub issues: usize,
    pub missing: usize,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Section {
    #[default]
    Active,
    Favorites,
    Archived,
}

impl Preferences {
    pub fn record(
        &mut self,
        root: &Path,
        project: &Project,
        library: &crate::Library,
        opened: bool,
    ) -> bool {
        if self.private_recent || !project.saved() {
            return false;
        }
        let changed = self.remember(root, project, opened);
        let info = self.project_info.entry(root.to_owned()).or_default();
        let documents = Some(library.entries.len());
        let issues = library.inventory.gaps.len() + library.errors.len();
        let missing = library
            .inventory
            .gaps
            .iter()
            .filter(|g| g.problem == crate::inventory::Problem::Missing)
            .count();
        let update =
            info.documents != documents || info.issues != issues || info.missing != missing;
        info.missing = missing;
        info.documents = documents;
        info.issues = issues;
        changed || update
    }

    pub fn remember(&mut self, root: &Path, project: &Project, opened: bool) -> bool {
        if self.private_recent || !project.saved() {
            return false;
        }
        let title = name(root, Some(project)).into_owned();
        let mut changed = self.project_names.get(root) != Some(&title);
        if changed {
            self.project_names.insert(root.to_owned(), title);
        }
        if opened || !self.recent.iter().any(|p| p == root) {
            if self.recent.first().is_none_or(|p| p != root) {
                self.recent.retain(|p| p != root);
                self.recent.insert(0, root.to_owned());
                changed = true;
            }
            let info = self.project_info.entry(root.to_owned()).or_default();
            let day = crate::native::local_date();
            changed |= info.opened != day;
            info.opened = day;
        }
        changed
    }

    pub fn forget(&mut self, root: &Path) {
        self.recent.retain(|p| p != root);
        self.project_names.remove(root);
        self.project_info.remove(root);
    }

    pub fn relocate(&mut self, old: &Path, new: &Path, project: &Project) {
        if old == new || !project.saved() {
            return;
        }
        let Some(index) = self.recent.iter().position(|p| p == old) else {
            return;
        };
        if self.recent.iter().any(|p| p == new) {
            return;
        }
        self.recent[index] = new.to_owned();
        let mut info = self.project_info.remove(old).unwrap_or_default();
        info.documents = None;
        info.issues = 0;
        info.missing = 0;
        self.project_info.insert(new.to_owned(), info);
        self.project_names.remove(old);
        self.project_names
            .insert(new.to_owned(), name(new, Some(project)).into_owned());
    }

    pub fn projects(&self, section: Section, query: &str) -> Vec<&PathBuf> {
        let needle = query.trim().to_lowercase();
        let mut paths: Vec<_> = self
            .recent
            .iter()
            .filter(|&path| {
                let info = self.project_info.get(path);
                let archived = info.is_some_and(|i| i.archived);
                archived == (section == Section::Archived)
                    && (section != Section::Favorites || info.is_some_and(|i| i.favorite))
                    && (needle.is_empty()
                        || self
                            .project_names
                            .get(path)
                            .is_some_and(|t| t.to_lowercase().contains(&needle))
                        || path.to_string_lossy().to_lowercase().contains(&needle))
            })
            .collect();
        paths.sort_by_key(|p| !self.project_info.get(*p).is_some_and(|i| i.favorite));
        paths
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Folder,
    Missing,
    Unreadable,
}

impl Problem {
    pub fn label(self) -> &'static str {
        match self {
            Self::Folder => tr("Folder unavailable", "Mappen er utilgjengelig"),
            Self::Missing => tr("Project file missing", "Prosjektfilen mangler"),
            Self::Unreadable => tr("Cannot read project file", "Kan ikke lese prosjektfilen"),
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Folder => tr(
                "Reconnect the drive or choose Locate Project… from the project menu.",
                "Koble til disken igjen eller velg Finn prosjekt… i prosjektmenyen.",
            ),
            Self::Missing => tr(
                "Restore the project file or use Open Project… to choose another folder.",
                "Gjenopprett prosjektfilen eller velg en annen mappe med Åpne prosjekt….",
            ),
            Self::Unreadable => tr(
                "Check the contents and permissions of the project file, then try again.",
                "Sjekk innhold og tillatelser for prosjektfilen og prøv igjen.",
            ),
        }
    }
}

// Project::open also supports new folders. A shortcut must never silently
// fall back to opening a folder without the saved project settings.
pub fn read(root: &Path) -> Result<Project, Problem> {
    if !root.is_dir() {
        return Err(Problem::Folder);
    }
    let project = Project::open(root).map_err(|_| Problem::Unreadable)?;
    project.saved().then_some(project).ok_or(Problem::Missing)
}

type Check = (PathBuf, Result<String, Problem>);

#[derive(Default)]
pub struct Checks {
    pub section: Section,
    pub query: String,
    pub focus_search: bool,
    pub problems: BTreeMap<PathBuf, Problem>,
    last_failure: Option<PathBuf>,
    started: bool,
    pending: Option<mpsc::Receiver<Check>>,
}

impl Checks {
    pub fn failed_open(&mut self, path: PathBuf, problem: Problem) {
        // An older background check must not overwrite a more recent retry.
        self.pending = None;
        self.problems.insert(path.clone(), problem);
        self.last_failure = Some(path);
    }

    pub fn hint(&self) -> Option<&'static str> {
        self.problems
            .get(self.last_failure.as_ref()?)
            .map(|p| p.hint())
    }

    // Read just project settings and return each result as it arrives. A slow
    // volume must not block opening a different project or a temporary batch.
    pub fn update(&mut self, ctx: &Context, prefs: &mut Preferences, focused: bool) -> bool {
        if (focused || !self.started) && self.pending.is_none() && !prefs.recent.is_empty() {
            self.started = true;
            let paths = prefs.recent.clone();
            let (tx, rx) = mpsc::channel();
            let repaint = ctx.clone();
            if thread::Builder::new()
                .name(tr("Recent projects", "Nylige prosjekter").into())
                .spawn(move || {
                    for root in paths {
                        let result = read(&root).map(|p| name(&root, Some(&p)).into_owned());
                        if tx.send((root, result)).is_err() {
                            return;
                        }
                        repaint.request_repaint();
                    }
                    drop(tx);
                    repaint.request_repaint();
                })
                .is_ok()
            {
                self.pending = Some(rx);
            }
        }
        let Some(rx) = &self.pending else {
            return false;
        };
        let mut changed = false;
        loop {
            let (path, result) = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    break;
                }
            };
            if !prefs.recent.contains(&path) {
                continue;
            }
            self.problems.remove(&path);
            match result {
                Ok(title) => {
                    if prefs.project_names.get(&path) != Some(&title) {
                        prefs.project_names.insert(path, title);
                        changed = true;
                    }
                }
                // Earlier releases recorded every opened folder. Only migrate
                // saved projects, retaining inaccessible locations for retry.
                Err(Problem::Missing) if !prefs.project_names.contains_key(&path) => {
                    prefs.forget(&path);
                    changed = true;
                }
                Err(problem) => {
                    self.problems.insert(path, problem);
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Output, Studio, Work, jobs, project::FILE, tests::Folder};
    use std::{
        fs,
        time::{Duration, Instant},
    };

    fn check(prefs: &mut Preferences, checks: &mut Checks) {
        let ctx = Context::default();
        let deadline = Instant::now() + Duration::from_secs(5);
        checks.update(&ctx, prefs, true);
        while checks.pending.is_some() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(3));
            checks.update(&ctx, prefs, false);
        }
    }

    #[test]
    fn recent_projects_migrate_paths_and_keep_last_known_titles() {
        let folder = Folder::new("project migration");
        let plain = Folder::new("ordinary folder");
        let offline = folder.0.join("Drive");
        let mut project = Project::open(&folder.0).unwrap();
        project.values.name = "Prøve | 2026".into();
        project.save().unwrap();
        let mut prefs: Preferences = serde_json::from_value(serde_json::json!({
            "recent": [folder.0, plain.0, offline], "dark": true
        }))
        .unwrap();
        let mut checks = Checks::default();
        check(&mut prefs, &mut checks);
        assert_eq!(prefs.theme, crate::chrome::Theme::Dark);
        assert_eq!(prefs.recent, [folder.0.clone(), offline.clone()]);
        assert_eq!(prefs.project_names[&folder.0], "Prøve | 2026");
        assert_eq!(checks.problems[&offline], Problem::Folder);
        assert!(!plain.0.join(FILE).exists());

        project.values.name = "Ny tittel".into();
        project.save().unwrap();
        check(&mut prefs, &mut checks);
        assert_eq!(prefs.project_names[&folder.0], "Ny tittel");
        let path = folder.0.join(FILE);
        let backup = folder.0.join("project.backup");
        fs::rename(&path, &backup).unwrap();
        prefs = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        check(&mut prefs, &mut checks);
        assert_eq!(checks.problems[&folder.0], Problem::Missing);
        assert_eq!(prefs.project_names[&folder.0], "Ny tittel");
        assert!(matches!(
            jobs::run(Work::OpenRecent(folder.0.clone()), |_| true).unwrap(),
            Output::Unavailable(_, Problem::Missing)
        ));
        fs::write(&path, "Unrelated Markdown").unwrap();
        check(&mut prefs, &mut checks);
        assert_eq!(checks.problems[&folder.0], Problem::Unreadable);
        assert_eq!(fs::read_to_string(&path).unwrap(), "Unrelated Markdown");
        fs::copy(backup, path).unwrap();
        check(&mut prefs, &mut checks);
        assert!(!checks.problems.contains_key(&folder.0));
        let Output::Library { library, .. } =
            jobs::run(Work::OpenRecent(folder.0.clone()), |_| true).unwrap()
        else {
            panic!("restored shortcut did not reopen")
        };
        assert_eq!(library.project.unwrap().values.name, "Ny tittel");
    }

    #[test]
    fn recent_projects_include_first_save_and_rename_but_skip_ordinary_folders() {
        let folder = Folder::new("first project save");
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), Default::default());
        let wait = |app: &mut Studio| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.job.is_some() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(3));
                app.poll(&ctx);
            }
        };
        app.open(&ctx, folder.0.clone());
        wait(&mut app);
        assert!(app.preferences.recent.is_empty());
        let mut project = Project::open(&folder.0).unwrap();
        for title in ["Handbook", "New name"] {
            project.values.name = title.into();
            project.save().unwrap();
            app.refresh(&ctx);
            wait(&mut app);
            assert_eq!(
                app.preferences.recent.as_slice(),
                std::slice::from_ref(&folder.0)
            );
            assert_eq!(app.preferences.project_names[&folder.0], title);
        }
        app.preferences.forget(&folder.0);
        app.refresh(&ctx);
        wait(&mut app);
        assert!(app.preferences.recent.is_empty());
        assert!(app.preferences.project_names.is_empty());
        assert!(Project::open(&folder.0).unwrap().saved());
    }
}
