//! Review explicit changes to paths without moving any source files.
use super::*;
use crate::inventory::Problem;
use ark_desktop::{dialog, file_io, markdown};
#[derive(Default)]
pub struct Manager {
    selected: BTreeSet<String>,
    plan: Option<Plan>,
    error: String,
}
#[derive(Default)]
struct Plan {
    pairs: Vec<(String, String)>,
    remove: BTreeSet<String>,
    add: BTreeSet<String>,
    conflicts: Vec<String>,
    details: Vec<String>,
    replacement: bool,
}
fn inspect(source: &Source) -> io::Result<Vec<String>> {
    let mut checks = Preview::load(source, &paper::today())?
        .issues
        .into_iter()
        .collect::<Vec<_>>();
    let text = source.read()?;
    // With a base URL the macOS parser converts relative links to absolute file URLs.
    let blocks = markdown::parse_shared(&text, None);
    for b in blocks.iter() {
        let cells = match &b.kind {
            markdown::BlockKind::TableRow { cells, .. } => cells.as_slice(),
            _ => &[],
        };
        for span in b.spans.iter().chain(cells.iter().flatten()) {
            if let Some(link) = &span.link {
                let name = link.split(['#', '?']).next().unwrap_or_default();
                if !name.is_empty()
                    && !name.contains(':')
                    && !name.starts_with(['/', '\\'])
                    && !source
                        .path
                        .parent()
                        .unwrap()
                        .join(name.replace("%20", " "))
                        .is_file()
                {
                    checks.push(tr_format!(
                        "Check relative link · {link}",
                        "Sjekk relativ lenke · {link}"
                    ));
                }
            }
        }
    }
    Ok(checks)
}
fn candidates(lib: &Library) -> impl Iterator<Item = &Source> {
    lib.inventory.others.iter().chain(
        lib.entries
            .iter()
            .filter(|_| lib.fixed().is_none())
            .map(|e| &e.source),
    )
}
impl Plan {
    fn link(&mut self, app: &Studio, old: &Path, target: &Path) -> io::Result<()> {
        let old = categories::key(old)?;
        let key = categories::key(target)?;
        let Some(source) = candidates(&app.library).find(|s| s.relative == target) else {
            self.conflicts.push(format!("{old} → {key}"));
            return Ok(());
        };
        if self.pairs.iter().any(|(_, k)| k == &key)
            || (old != key && app.library.fixed().is_some_and(|l| l.contains(target)))
        {
            self.conflicts.push(format!("{old} → {key}"));
            return Ok(());
        }
        let same = app
            .library
            .inventory
            .gaps
            .iter()
            .find(|g| g.path == Path::new(&old))
            .and_then(|g| g.stamp.as_ref())
            .map(|s| s.same_content(&source.stamp));
        let status = match same {
            Some(true) => tr("Same contents", "Samme innhold"),
            Some(false) => tr("Different contents", "Endret innhold"),
            None => tr(
                "No previous copy to compare",
                "Mangler tidligere sammenligningsgrunnlag",
            ),
        };
        self.details.push(format!("{key} · {status}"));
        self.details.extend(inspect(source)?);
        self.pairs.push((old, key));
        Ok(())
    }
    fn folder(app: &Studio, old: &Path, new: &Path) -> io::Result<Self> {
        let mut plan = Self::default();
        for gap in &app.library.inventory.gaps {
            if let Ok(tail) = gap.path.strip_prefix(old) {
                plan.link(app, &gap.path, &new.join(tail))?;
            }
        }
        Ok(plan)
    }
    // Follow folder has no exclusion list. Only a confirmed absence can
    // be accepted here. A returned file needs the normal identity check.
    fn check_missing(&self, app: &Studio) -> io::Result<()> {
        let root = app.root.as_deref().ok_or_else(file_io::changed)?;
        std::fs::read_dir(root)?;
        if let Some(project) = &app.library.project {
            project.verify()?;
        } else if project::Project::open(root)?.saved() {
            return Err(file_io::changed());
        }
        for key in &self.remove {
            let missing = app
                .library
                .inventory
                .gaps
                .iter()
                .any(|g| g.problem == Problem::Missing && g.path == Path::new(key));
            if !missing
                || !std::fs::symlink_metadata(root.join(key))
                    .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
            {
                return Err(io::Error::other(tr(
                    "The file is back or its location cannot be checked. Refresh the folder first.",
                    "Filen er tilbake eller plasseringen kan ikke kontrolleres. Oppdater mappen først.",
                )));
            }
        }
        Ok(())
    }

    fn apply(&self, app: &mut Studio) -> io::Result<()> {
        let lib = &app.library;
        if lib.inventory.unsafe_project {
            return Err(file_io::changed());
        }
        for target in self.add.iter().chain(self.pairs.iter().map(|(_, t)| t)) {
            let source = candidates(lib)
                .find(|s| s.relative == Path::new(target))
                .ok_or_else(file_io::changed)?;
            source.verify()?;
        }
        if self.pairs.iter().any(|(old, new)| {
            old != new
                && app
                    .root
                    .as_ref()
                    .is_some_and(|r| r.join(old).try_exists().unwrap_or(true))
        }) {
            return Err(io::Error::other(tr(
                "A previous path is available or cannot be checked. Refresh first.",
                "En tidligere sti finnes igjen eller kan ikke kontrolleres. Oppdater først.",
            )));
        }
        if lib.fixed().is_some() {
            let mut p = lib.project.as_deref().ok_or_else(file_io::changed)?.clone();
            p.rules.reconnect(&self.pairs, &self.remove, &self.add)?;
            p.save()?;
        } else {
            if !self.remove.is_empty() {
                self.check_missing(app)?;
            }
            if let Some(project) = lib.project.as_deref() {
                let mut p = project.clone();
                for (a, b) in &self.pairs {
                    if a == b {
                        continue;
                    }
                    p.rules.reading_order.retain(|f| f != b);
                    for f in &mut p.rules.reading_order {
                        if f == a {
                            f.clone_from(b)
                        }
                    }
                    if let Some(cat) = p.rules.categories.documents.remove(a) {
                        p.rules.categories.documents.insert(b.clone(), cat);
                    }
                }
                for key in &self.remove {
                    p.rules.forget_placement(key);
                }
                if p.rules != project.rules {
                    p.save()?;
                }
            }
        }
        for (a, b) in &self.pairs {
            let stamp = candidates(&app.library)
                .find(|s| s.relative == Path::new(b))
                .map(|s| s.stamp.clone());
            if let Some(g) = app
                .library
                .inventory
                .gaps
                .iter_mut()
                .find(|g| g.path == Path::new(a))
            {
                g.path = PathBuf::from(b);
                g.stamp = stamp;
            }
        }
        let had_marks = app.has_marks();
        app.library.inventory.gaps.retain(|g| {
            !self
                .remove
                .contains(&categories::key(&g.path).unwrap_or_default())
        });
        if had_marks && !app.has_marks() {
            app.selection.collective = false;
        }
        Ok(())
    }
}
impl Manager {
    fn find(
        &mut self,
        app: &Studio,
        path: &Path,
        folder: bool,
        replacement: bool,
    ) -> io::Result<()> {
        let root = app.root.as_ref().ok_or_else(file_io::changed)?;
        let choice = if folder {
            native::existing_folder()
        } else {
            native::batch_files().into_iter().next()
        };
        let Some(choice) = choice else { return Ok(()) };
        let target = choice.canonicalize()?;
        let relative = target.strip_prefix(root).map_err(|_| {
            io::Error::other(tr(
                "Choose a location inside the project.",
                "Velg en plassering i prosjektet.",
            ))
        })?;
        self.plan = Some(if folder {
            Plan::folder(app, path.parent().unwrap_or(Path::new("")), relative)?
        } else {
            let mut p = Plan {
                replacement,
                ..Default::default()
            };
            p.link(app, path, relative)?;
            p
        });
        Ok(())
    }
    fn body(&mut self, ui: &mut egui::Ui, app: &Studio) -> io::Result<()> {
        if let Some(p) = &self.plan {
            if !p.remove.is_empty() {
                ui.strong(tr("Remove from project?", "Fjerne fra prosjektet?"));
                ui.label(tr("Binder removes the reading position and category assignment. No files are deleted.",
                    "Binder fjerner plasseringen i leserekkefølgen og kategoritildelingen. Ingen filer slettes."));
                if app.library.fixed().is_none() {
                    ui.label(tr("The project follows the folder. If the file returns, Binder includes it again.",
                        "Prosjektet følger mappen. Hvis filen kommer tilbake, tar Binder den med igjen."));
                }
            }
            for s in &p.remove {
                ui.label(format!("− {s}"));
            }
            for s in &p.add {
                ui.label(format!("+ {s}"));
            }
            if !p.pairs.is_empty() || !p.conflicts.is_empty() {
                ui.strong(if p.replacement {
                    tr("Replace document", "Erstatt dokument")
                } else {
                    tr("Reconnect documents", "Koble til dokumenter igjen")
                });
                ui.label(tr("Keep position and explicit category. Binder reads the new file’s details and checks approvals again.","Behold plass og valgt kategori. Binder leser filens egne opplysninger og sjekker godkjenningen på nytt."));
                ui.label(tr_format!(
                    "{} matches · {} conflicts",
                    "{} treff · {} konflikter",
                    p.pairs.len(),
                    p.conflicts.len()
                ));
                for (a, b) in &p.pairs {
                    ui.label(format!("{a} → {b}"));
                }
                for c in &p.conflicts {
                    ui.label(tr_format!(
                        "Unavailable or already included · {c}",
                        "Utilgjengelig eller allerede inkludert · {c}"
                    ));
                }
                for detail in &p.details {
                    ui.weak(detail);
                }
            }
            return Ok(());
        }
        let lib = &app.library;
        let fixed = lib.fixed().is_some();
        let inv = &lib.inventory;
        for error in &lib.errors {
            ui.label(error);
        }
        for g in &inv.gaps {
            ui.separator();
            ui.strong(format!("{} · {}", g.problem.label(), g.path.display()));
            if let Some(c) = &g.category {
                ui.weak(c);
            }
            if inv.unsafe_project {
                continue;
            }
            let matches: Vec<_> = candidates(lib)
                .filter(|s| {
                    g.stamp
                        .as_ref()
                        .is_some_and(|old| old.same_content(&s.stamp))
                        || s.relative.file_name() == g.path.file_name()
                })
                .collect();
            for s in matches.iter().take(4) {
                if ui
                    .button(tr_format!(
                        "Check match · {}",
                        "Sjekk treff · {}",
                        s.relative.display()
                    ))
                    .clicked()
                {
                    let mut p = Plan::default();
                    p.link(app, &g.path, &s.relative)?;
                    self.plan = Some(p);
                }
            }
            let (find, folder, replace, remove) = ui
                .horizontal_wrapped(|ui| {
                    (
                        ui.button(tr("Find file…", "Finn fil…")).clicked(),
                        ui.button(tr("Find folder…", "Finn mappe…")).clicked(),
                        fixed && ui.button(tr("Replace…", "Erstatt…")).clicked(),
                        (fixed || g.problem == Problem::Missing)
                            && ui
                                .button(tr("Remove from project", "Fjern fra prosjektet"))
                                .clicked(),
                    )
                })
                .inner;
            if find || folder || replace {
                self.find(app, &g.path, folder, replace)?
            }
            if remove {
                self.plan = Some(Plan {
                    remove: BTreeSet::from([categories::key(&g.path)?]),
                    ..Default::default()
                });
            }
        }
        if fixed && !inv.unsafe_project {
            ui.separator();
            ui.strong(tr("Other files in folder", "Andre filer i mappen"));
            for s in &inv.others {
                if inv
                    .gaps
                    .iter()
                    .any(|g| g.problem == Problem::Returned && g.path == s.relative)
                {
                    continue;
                }
                let name = categories::key(&s.relative)?;
                let mut selected = self.selected.contains(&name);
                if ui.checkbox(&mut selected, &name).changed() {
                    if selected {
                        self.selected.insert(name);
                    } else {
                        self.selected.remove(&name);
                    }
                }
            }
            if ui
                .add_enabled(
                    !self.selected.is_empty(),
                    egui::Button::new(tr("Add to project", "Legg til i prosjektet")),
                )
                .clicked()
            {
                self.plan = Some(Plan {
                    add: self.selected.clone(),
                    ..Default::default()
                });
            }
            ui.separator();
            ui.collapsing(tr("In the project", "I prosjektet"), |ui| {
                for e in &lib.entries {
                    if let Ok(key) = categories::key(&e.source.relative) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(&key);
                            if ui
                                .small_button(tr("Remove from project", "Fjern fra prosjektet"))
                                .clicked()
                            {
                                self.plan = Some(Plan {
                                    remove: BTreeSet::from([key]),
                                    ..Default::default()
                                });
                            }
                        });
                    }
                }
            });
        }
        Ok(())
    }
    pub fn show(&mut self, ctx: &Context, app: &mut Studio) -> bool {
        let review = self.plan.is_some();
        let allow = self
            .plan
            .as_ref()
            .is_some_and(|p| !p.pairs.is_empty() || !p.add.is_empty() || !p.remove.is_empty());
        let response = dialog::show(
            ctx,
            ("documents", tr("Project documents", "Prosjektdokumenter")),
            dialog::Size::Large,
            |_| {},
            review,
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    if let Err(e) = self.body(ui, app) {
                        self.error = e.to_string()
                    }
                });
                self.error.clone()
            },
            |ui, error| {
                let actions = (
                    ui.button(if review {
                        tr("Back", "Tilbake")
                    } else {
                        tr("Done", "Ferdig")
                    })
                    .clicked(),
                    allow && ui.add(chrome::primary(tr("Confirm", "Bekreft"))).clicked(),
                    !review && ui.button(tr("Try again", "Prøv igjen")).clicked(),
                    !review
                        && ui
                            .button(tr("View file history", "Vis filhistorikk"))
                            .clicked(),
                );
                dialog::footer_status(ui, &error, !error.is_empty());
                actions
            },
        );
        if response.inner.0 || response.should_close() {
            self.plan = None;
            self.error.clear();
            return !review;
        }
        if response.inner.1
            && let Some(plan) = &self.plan
        {
            match plan.apply(app) {
                Ok(()) => {
                    app.refresh(ctx);
                    return true;
                }
                Err(e) => {
                    self.error = e.to_string();
                    self.plan = None;
                }
            }
        }
        if response.inner.2 {
            app.refresh(ctx);
            return true;
        }
        if response.inner.3 {
            app.open_history(false);
            return true;
        }
        false
    }
}

#[test]
fn folder_review_reconnects_only_unique_matches_and_rechecks_project() {
    let root = tests::Folder::new("Folder moved");
    let names = vec![
        "A/Årsplan ø.md".to_owned(),
        "A/Plan.md".into(),
        "A/Lost.md".into(),
    ];
    root.put("B/Årsplan ø.md", "# Plan");
    root.put("B/Plan.md", "# Plan\n\n[More](Gone.md)");
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.document_list = Some(membership::DocumentList::new(names.clone()));
    project.rules.reading_order = names;
    project.save().unwrap();
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(root.0.clone());
    app.library = root.scan();
    let plan = Plan::folder(&app, Path::new("A"), Path::new("B")).unwrap();
    assert_eq!(plan.pairs.len(), 2);
    assert_eq!(plan.conflicts.len(), 1);
    assert!(plan.details.iter().any(|s| s.contains("Gone.md")));
    plan.apply(&mut app).unwrap();
    let lib = root.scan();
    assert_eq!(
        lib.project.unwrap().rules.reading_order,
        ["B/Årsplan ø.md", "B/Plan.md", "A/Lost.md"]
    );
    assert!(
        project
            .save()
            .unwrap_err()
            .to_string()
            .contains("B/Plan.md")
    );
    assert_eq!(lib.inventory.gaps.len(), 1);
    assert_eq!(lib.entries.len(), 2);
}

#[test]
fn accepting_an_absence_in_a_plain_folder_rechecks_the_file_and_project() {
    let root = tests::Folder::new("Plain folder");
    let name = "Del A/Borte ø.md";
    let file = root.put(name, "# First");
    root.put("B.md", "# Second");
    let mut app = Studio::new(
        &Context::default(),
        Some("unused.png".into()),
        VecDeque::new(),
    );
    app.root = Some(root.0.clone());
    let original = root.scan();
    std::fs::remove_file(&file).unwrap();
    app.library = root.scan();
    app.library.compare(&original, &BTreeSet::new(), &[]);
    app.selection.collective = true;
    app.library.inventory.gaps[0].marked = true;
    let plan = Plan {
        remove: BTreeSet::from([name.into()]),
        ..Default::default()
    };
    root.put(name, "# New");
    assert!(plan.apply(&mut app).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# New");
    std::fs::remove_file(&file).unwrap();
    for problem in [Problem::Unavailable, Problem::Unreadable, Problem::Returned] {
        app.library.inventory.gaps[0].problem = problem;
        assert!(plan.apply(&mut app).is_err());
    }
    app.library.inventory.gaps[0].problem = Problem::Missing;
    assert!(app.has_marks());
    plan.apply(&mut app).unwrap();
    assert!(!app.has_marks() && !app.group_active());
    let mut next = root.scan();
    next.compare(&app.library, &BTreeSet::new(), &[]);
    assert!(next.inventory.gaps.is_empty());
    assert!(!root.0.join(project::FILE).exists());
    app.library = root.scan();
    app.library.compare(&original, &BTreeSet::new(), &[]);
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.reading_order = vec![name.into()];
    project.save().unwrap();
    assert!(plan.apply(&mut app).is_err());
    assert_eq!(app.library.inventory.gaps.len(), 1);
    assert_eq!(
        project::Project::open(&root.0).unwrap().rules.reading_order,
        [name]
    );
}
