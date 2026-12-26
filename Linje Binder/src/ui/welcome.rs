use super::*;
use crate::locale::{pick as tr, tr_format};

use recent::Section;

const ROW: f32 = 69.;
const LIST_HEIGHT: f32 = 78. + (ROW + 6.) * 4.;

impl Studio {
    pub(super) fn welcome(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() >= 734.;
        let height = if wide { 208. } else { 494. } + LIST_HEIGHT;
        ui.vertical_centered(|ui| {
            ui.add_space(((ui.available_height() - height) * 0.44).max(12.));
            desktop::show_logo(ui, 60.);
            ui.label(RichText::new("Linje Binder").size(26.).strong());
            ui.label(
                RichText::new(tr(
                    "Organize, review and publish Markdown documents.",
                    "Organiser, gjennomgå og publiser Markdown-dokumenter.",
                ))
                .color(secondary_ink(ui)),
            );
            ui.add_space(if wide { 26. } else { 16. });

            if wide {
                let width = ui.available_width().min(900.);
                ui.allocate_ui_with_layout(
                    vec2(width, 0.),
                    Layout::left_to_right(Align::Min),
                    |ui| {
                        ui.allocate_ui_with_layout(
                            vec2(254., 0.),
                            Layout::top_down(Align::Center),
                            |ui| {
                                self.welcome_actions(ui, true);
                            },
                        );
                        ui.add_space(24.);
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 0.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                self.recent_projects(ui);
                            },
                        );
                    },
                );
            } else {
                self.welcome_actions(ui, false);
                ui.add_space(14.);
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width().min(580.), 0.),
                    Layout::top_down(Align::Min),
                    |ui| {
                        self.recent_projects(ui);
                    },
                );
                self.batch_actions(ui);
            }
            if let Some(hint) = self.recent.hint() {
                ui.add_space(8.);
                ui.label(hint);
            }
            ui.add_space(14.);
            if ui.link(tr("User Guide", "Brukerveiledning")).clicked() {
                self.action(ui.ctx(), Action::Help)
            }
            if !self.notice.is_empty() {
                ui.label(&self.notice);
            }
        });
    }

    fn welcome_actions(&mut self, ui: &mut Ui, wide: bool) {
        let width = 254.;
        if wide {
            ui.heading(tr("Get started", "Kom i gang"));
            ui.add_space(5.);
        }
        for (label, action) in [
            (tr("New Project…", "Nytt prosjekt…"), Action::New),
            (tr("Open Project…", "Åpne prosjekt…"), Action::Open),
            (
                tr("Create Project from Folder…", "Opprett prosjekt fra mappe…"),
                native::STUDIO_PROJECT_FROM_FOLDER,
            ),
        ] {
            let button = if action == Action::New {
                chrome::primary(label)
            } else {
                Button::new(label)
            };
            if ui.add(button.min_size(vec2(width, 31.))).clicked() {
                self.action(ui.ctx(), action)
            }
        }
        if wide {
            self.batch_actions(ui);
        }
    }

    fn batch_actions(&mut self, ui: &mut Ui) {
        let width = 254.;
        ui.add_space(12.);
        ui.label(
            RichText::new(tr(
                "One-time batch · no project needed",
                "Engangsjobb · krever ikke prosjekt",
            ))
            .size(12.)
            .color(secondary_ink(ui)),
        );
        for (label, action) in [
            (
                tr("Batch Export Files", "Eksporter flere filer"),
                Action::BatchExport,
            ),
            (
                tr("Batch Edit Files", "Rediger flere filer"),
                Action::BatchUpdate,
            ),
        ] {
            if ui
                .add(Button::new(label).min_size(vec2(width, 29.)))
                .clicked()
            {
                self.action(ui.ctx(), action)
            }
        }
        ui.add_space(6.);
        ui.label(
            RichText::new(tr(
                "Or drop Markdown files or a folder here",
                "Eller slipp Markdown-filer eller en mappe her",
            ))
            .size(12.),
        );
    }

    fn recent_projects(&mut self, ui: &mut Ui) {
        ui.set_min_height(LIST_HEIGHT);
        ui.horizontal(|ui| {
            ui.heading(tr("My projects", "Mine prosjekter"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.recent.query.is_empty()
                    && ui
                        .small_button("×")
                        .on_hover_text(tr("Clear search", "Tøm søk"))
                        .clicked()
                {
                    self.recent.query.clear();
                }
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.recent.query)
                        .hint_text(tr("Search projects", "Søk i prosjekter"))
                        .desired_width(ui.available_width().min(230.)),
                );
                if std::mem::take(&mut self.recent.focus_search) {
                    response.request_focus();
                    response.scroll_to_me(Some(Align::Center));
                }
            });
        });
        ui.horizontal(|ui| {
            for (section, label) in [
                (Section::Active, tr("Active", "Aktive")),
                (Section::Favorites, tr("Favorites", "Favoritter")),
                (Section::Archived, tr("Archived", "Arkiverte")),
            ] {
                ui.selectable_value(&mut self.recent.section, section, label);
            }
        });
        ui.add_space(4.);
        let paths = self
            .preferences
            .projects(self.recent.section, &self.recent.query);
        if paths.is_empty() {
            ui.separator();
            ui.add_space(10.);
            ui.weak(if !self.recent.query.is_empty() {
                tr(
                    "No matching projects.",
                    "Ingen prosjekter passer til søket.",
                )
            } else if self.recent.section == Section::Favorites {
                tr(
                    "Use the star beside a project to keep it at the top.",
                    "Bruk stjernen ved et prosjekt for å feste det øverst.",
                )
            } else if self.recent.section == Section::Archived {
                tr("No archived projects.", "Ingen arkiverte prosjekter.")
            } else if self.preferences.private_recent {
                tr(
                    "Remembering projects is off in Settings.",
                    "Lagring av prosjektsnarveier er slått av i Innstillinger.",
                )
            } else {
                tr(
                    "Create or open a saved project to see it here.",
                    "Opprett eller åpne et lagret prosjekt for å se det her.",
                )
            });
            return;
        }
        let mut selected = None;
        egui::ScrollArea::vertical()
            .id_salt(("project-list", self.recent.section))
            .max_height((ROW + ui.spacing().item_spacing.y) * 4.)
            .auto_shrink([false, true])
            .show_rows(ui, ROW, paths.len(), |ui, range| {
                for path in &paths[range] {
                    let path = path.as_path();
                    let title = self
                        .preferences
                        .project_names
                        .get(path)
                        .cloned()
                        .unwrap_or_else(|| recent::name(path, None).into_owned());
                    let info = self
                        .preferences
                        .project_info
                        .get(path)
                        .cloned()
                        .unwrap_or_default();
                    let problem = self.recent.problems.get(path).copied();
                    if let Some(command) = ui
                        .push_id(path, |ui| project_tile(ui, path, &title, &info, problem))
                        .inner
                    {
                        selected = Some((path.to_owned(), command));
                    }
                }
            });
        if let Some((path, command)) = selected {
            match command {
                Command::Open => self.begin(ui.ctx(), Work::OpenRecent(path)),
                Command::Reveal => show_file(&path),
                Command::Locate => self.locate_project(&path),
                Command::Remove => {
                    self.preferences.forget(&path);
                    self.recent.problems.remove(&path);
                    self.save_preferences();
                }
                Command::Favorite | Command::Archive => {
                    let info = self.preferences.project_info.entry(path).or_default();
                    if matches!(command, Command::Favorite) {
                        info.favorite = !info.favorite;
                    } else {
                        info.archived = !info.archived;
                    }
                    self.save_preferences();
                }
            }
        }
    }

    fn locate_project(&mut self, old: &Path) {
        let Some(path) = native::existing_folder() else {
            return;
        };
        let Ok(path) = path.canonicalize() else {
            self.notice = recent::Problem::Folder.label().into();
            return;
        };
        if path != old && self.preferences.recent.contains(&path) {
            self.notice = tr(
                "This project is already in the library.",
                "Prosjektet finnes allerede i biblioteket.",
            )
            .into();
            return;
        }
        let project = match recent::read(&path) {
            Ok(project) => project,
            Err(problem) => {
                self.notice = format!("{} · {}", problem.label(), path.display());
                return;
            }
        };
        let title = recent::name(&path, Some(&project));
        if path != old
            && !native::studio_continue(
                &tr_format!(
                    "Link this shortcut to “{title}”?\n{}\n→ {}",
                    "Koble denne snarveien til «{title}»?\n{}\n→ {}",
                    old.display(),
                    path.display()
                ),
                tr("Relink", "Koble til"),
            )
        {
            return;
        }
        self.preferences.relocate(old, &path, &project);
        self.recent.problems.remove(old);
        self.notice.clear();
        self.save_preferences();
    }
}

enum Command {
    Open,
    Favorite,
    Archive,
    Reveal,
    Locate,
    Remove,
}

fn project_tile(
    ui: &mut Ui,
    path: &Path,
    title: &str,
    info: &recent::Info,
    problem: Option<recent::Problem>,
) -> Option<Command> {
    let mut command = None;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ROW),
        Layout::left_to_right(Align::Center),
        |ui| {
            let dark = ui.visuals().dark_mode;
            let rect = ui.max_rect();
            ui.painter().rect_filled(rect, 5, color("button", dark));
            ui.spacing_mut().item_spacing.x = 3.;
            let label = if info.favorite {
                tr("Unpin favorite", "Fjern fra favoritter")
            } else {
                tr("Pin as favorite", "Fest som favoritt")
            };
            let star = ui.add(Button::new("").frame(false).min_size(vec2(32., 32.)));
            star.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, star.enabled(), label)
            });
            let center = star.rect.center();
            let points = (0..10)
                .map(|n| {
                    let angle = n as f32 * std::f32::consts::PI / 5. - std::f32::consts::FRAC_PI_2;
                    center + vec2(angle.cos(), angle.sin()) * if n % 2 == 0 { 8.5 } else { 4.2 }
                })
                .collect::<Vec<_>>();
            let ink = color(
                if info.favorite || star.hovered() {
                    "accent"
                } else {
                    "muted"
                },
                dark,
            );
            if info.favorite {
                for i in 0..10 {
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![center, points[i], points[(i + 1) % 10]],
                        ink,
                        egui::Stroke::NONE,
                    ));
                }
            }
            ui.painter()
                .add(egui::Shape::closed_line(points, (1.25, ink)));
            if star.on_hover_text(label).clicked() {
                command = Some(Command::Favorite);
            }
            let (body, open) = ui.allocate_exact_size(
                vec2((ui.available_width() - 42.).max(60.), ROW),
                egui::Sense::click(),
            );
            let p = ui.painter();
            if open.has_focus() {
                p.rect_stroke(
                    body,
                    4,
                    (1., color("focus", dark)),
                    egui::StrokeKind::Inside,
                );
            } else if open.hovered() {
                p.rect_filled(body, 4, color("over", dark));
            }
            let location = path.display().to_string();
            let mut details = vec![];
            if !info.opened.is_empty() {
                let date = library::display_date(&info.opened);
                details.push(tr_format!("Opened {date}", "Åpnet {date}"));
            }
            if let Some(problem) = problem {
                details.insert(0, problem.label().to_owned());
            } else if let Some(n) = info.documents {
                let count = if n == 1 {
                    tr("1 document", "1 dokument").into()
                } else {
                    tr_format!("{n} documents", "{n} dokumenter")
                };
                details.insert(0, count);
                let k = info.issues;
                details.push(if k == 0 {
                    tr("No issues at last scan", "Ingen feil ved siste sjekk").into()
                } else if info.missing == k {
                    tr_format!("{k} missing at last scan", "{k} manglet ved siste sjekk")
                } else {
                    tr_format!("{k} to check", "{k} må sjekkes")
                });
            }
            let detail = details.join("  ·  ");
            for (y, value, font, ink) in [
                (
                    14.,
                    title,
                    egui::TextStyle::Heading.resolve(ui.style()),
                    "text",
                ),
                (
                    34.,
                    location.as_str(),
                    egui::FontId::proportional(12.),
                    "muted",
                ),
                (
                    53.,
                    detail.as_str(),
                    egui::FontId::proportional(12.),
                    if problem.is_some() || info.issues > 0 {
                        "error"
                    } else {
                        "muted"
                    },
                ),
            ] {
                let mut job =
                    egui::text::LayoutJob::simple_singleline(value.into(), font, color(ink, dark));
                job.wrap.max_rows = 1;
                job.wrap.max_width = (body.width() - 8.).max(1.);
                let galley = p.layout_job(job);
                p.galley(
                    body.left_top() + vec2(4., y - galley.size().y / 2.),
                    galley,
                    color(ink, dark),
                );
            }
            open.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    open.enabled(),
                    format!("{title} · {detail}"),
                )
            });
            if open
                .on_hover_ui(|ui| {
                    ui.label(&location);
                    ui.label(&detail);
                    if let Some(problem) = problem {
                        ui.label(problem.hint());
                    }
                })
                .clicked()
            {
                command = Some(Command::Open);
            }
            toolbar::menu_button(
                ui,
                Button::new("…").frame(false).min_size(vec2(30., 30.)),
                |ui| {
                    controls::menu_style(ui, 200.);
                    let archive = if info.archived {
                        tr("Restore to Active", "Flytt til aktive")
                    } else {
                        tr("Archive", "Arkiver")
                    };
                    if controls::menu_item(
                        ui,
                        archive,
                        true,
                        tr("Only changes the library.", "Endrer bare biblioteket."),
                    ) {
                        command = Some(Command::Archive);
                    }
                    if controls::menu_item(
                        ui,
                        reveal_label(),
                        problem != Some(recent::Problem::Folder),
                        "",
                    ) {
                        command = Some(Command::Reveal);
                    }
                    if controls::menu_item(
                        ui,
                        tr("Locate Project…", "Finn prosjekt…"),
                        true,
                        tr(
                            "Choose the new project folder.",
                            "Velg den nye prosjektmappen.",
                        ),
                    ) {
                        command = Some(Command::Locate);
                    }
                    ui.separator();
                    if controls::menu_item(
                        ui,
                        tr("Remove from Library", "Fjern fra biblioteket"),
                        true,
                        tr("Files stay on disk.", "Filene blir liggende på disken."),
                    ) {
                        command = Some(Command::Remove);
                    }
                },
            )
            .response
            .on_hover_text(tr("Project actions", "Prosjekthandlinger"));
        },
    );
    command
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;
    use egui::{Event, Pos2};

    #[test]
    fn recent_count_does_not_move_the_library() {
        for width in [520., 960.] {
            let ctx = Context::default();
            let mut app = Studio::new(&ctx, Some("unused.png".into()), Default::default());
            let positions = |app: &mut Studio| {
                let frame = |app: &mut Studio| {
                    ark_desktop::desktop::test_frame(
                        &ctx,
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                Pos2::ZERO,
                                vec2(width, 980.),
                            )),
                            ..Default::default()
                        },
                        |root| app.workspace(root),
                    )
                };
                frame(app);
                let output = frame(app);
                assert!(!output.shapes.iter().any(|shape| matches!(
                    &shape.shape,
                    egui::Shape::Text(t) if matches!(
                        t.galley.text(), "Try a book with two chapters" | "Create Example Folder"
                    )
                )));
                [
                    "Linje Binder",
                    "Open Project…",
                    "New Project…",
                    "Batch Edit Files",
                    "My projects",
                    "User Guide",
                ]
                .map(|label| {
                    output
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos),
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("missing {label}"))
                })
            };
            let empty = positions(&mut app);
            for n in 1..=5 {
                app.preferences.recent.push(format!("Project {n}").into());
                assert_eq!(positions(&mut app), empty);
            }
        }
    }

    #[test]
    fn recent_tile_removes_only_the_shortcut_and_opens_the_project() {
        let root = Folder::new("recent tile");
        let mut project = project::Project::open(&root.0).unwrap();
        project.values.name = "Åpen bok".into();
        project.save().unwrap();
        let config = root.0.join(project::FILE);
        let original = std::fs::read(&config).unwrap();
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), Default::default());
        let frame = |app: &mut Studio, events| {
            ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(960., 720.))),
                    events,
                    ..Default::default()
                },
                |root| app.workspace(root),
            )
        };
        let click = |app: &mut Studio, label: &str| {
            frame(app, vec![]);
            let output = frame(app, vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap();
            for pressed in [true, false] {
                frame(
                    app,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        app.preferences.remember(&root.0, &project, true);
        click(&mut app, "…");
        click(&mut app, "Remove from Library");
        assert!(app.preferences.recent.is_empty());
        assert!(app.preferences.project_names.is_empty());
        assert!(app.job.is_none());
        assert_eq!(std::fs::read(&config).unwrap(), original);
        app.preferences.remember(&root.0, &project, true);
        click(&mut app, "Åpen bok");
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.job.is_some() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(3));
            app.poll(&ctx);
        }
        assert_eq!(app.root, Some(root.0.clone()));
        assert_eq!(
            app.library.project.as_ref().unwrap().values.name,
            "Åpen bok"
        );
    }
}
