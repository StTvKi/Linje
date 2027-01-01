use super::*;
use egui::{Rect, Sense, Stroke, StrokeKind};

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum View {
    Dashboard,
    Gallery,
    Compare,
    #[default]
    Document,
    Book,
}

impl View {
    fn label(self) -> &'static str {
        match self {
            Self::Dashboard => tr("Project", "Prosjekt"),
            Self::Gallery => tr("Gallery", "Galleri"),
            Self::Compare => tr("Compare", "Sammenlign"),
            Self::Document => tr("Document", "Dokument"),
            Self::Book => tr("Book", "Bok"),
        }
    }

    fn tab(self, ui: &mut Ui, active: bool, compact: bool) -> egui::Response {
        let label = self.label();
        if compact {
            return ui.selectable_label(active, label);
        }
        let color = chrome::ink(ui, if active { "focus" } else { "text" });
        let title =
            ui.painter()
                .layout_no_wrap(label.into(), egui::FontId::proportional(14.), color);
        let (rect, response) =
            ui.allocate_exact_size(vec2(title.size().x + 44., 30.), Sense::click());
        let painter = ui.painter();
        if active || response.has_focus() || response.hovered() {
            painter.rect_filled(
                rect,
                5.,
                chrome::ink(ui, if active { "selected" } else { "over" }),
            );
        }
        let origin = rect.left_center() + vec2(10., -7.);
        let stroke = Stroke::new(1.3, color);
        let outline = |x, y, w, h| {
            painter.rect_stroke(
                Rect::from_min_size(origin + vec2(x, y), vec2(w, h)),
                1.,
                stroke,
                StrokeKind::Inside,
            );
        };
        match self {
            Self::Dashboard => {
                outline(0., 0., 15., 5.);
                outline(0., 7., 9., 7.);
                outline(11., 7., 4., 7.);
            }
            Self::Gallery => {
                for x in [0., 8.] {
                    for y in [0., 8.] {
                        outline(x, y, 6., 6.);
                    }
                }
            }
            Self::Compare => {
                outline(0., 1., 6., 12.);
                outline(9., 1., 6., 12.);
                painter.vline(
                    origin.x + 7.5,
                    origin.y - 1. ..=origin.y + 15.,
                    Stroke::new(1., color),
                );
            }
            Self::Document => {
                outline(2., 0., 11., 14.);
                for y in [4., 7., 10.] {
                    painter.hline(origin.x + 5. ..=origin.x + 10., origin.y + y, stroke);
                }
            }
            Self::Book => {
                outline(0., 1., 8., 12.);
                outline(7., 1., 8., 12.);
            }
        }
        painter.galley(
            rect.left_center() + vec2(32., -title.size().y / 2.),
            title,
            color,
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, label)
        });
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

#[derive(Default)]
pub(crate) struct Browser {
    view: View,
    pub(super) order: Vec<usize>,
    pub(super) comparison: compare::Comparison,
    pub(super) gallery: super::gallery::Gallery,
    filter: Filter,
    groups: Vec<(Filter, Vec<usize>)>,
}

impl Browser {
    pub(crate) fn opened() -> Self {
        Self {
            view: View::Dashboard,
            ..Default::default()
        }
    }

    // A scan can change every index, even when all the selected files still exist.
    pub(crate) fn invalidate(&mut self) {
        self.order.clear();
        self.groups.clear();
        self.gallery.invalidate();
        self.comparison.invalidate();
    }

    fn group(&self, filter: Filter) -> &[usize] {
        self.groups
            .iter()
            .find(|(f, _)| *f == filter)
            .map_or(&self.order, |(_, indices)| indices)
    }
}

pub(super) fn surface(ui: &Ui) -> Frame {
    Frame::new()
        .fill(chrome::ink(ui, "source"))
        .inner_margin(14)
        .stroke(Stroke::new(1., chrome::ink(ui, "line")))
        .corner_radius(7)
}

impl Studio {
    pub(crate) fn active_view(&self) -> View {
        if self.book_preview.is_some() {
            View::Book
        } else {
            self.browser.view
        }
    }

    pub(crate) fn switch_view(&mut self, view: View) {
        if self.active_view() == view {
            return;
        }
        if self.book_preview.take().is_some() {
            self.book_view.clear();
        }
        if self.browser.view == View::Gallery {
            self.browser.gallery.invalidate();
        }
        if self.browser.view == View::Compare {
            self.browser.comparison.invalidate();
        }
        self.warnings.open = false;
        self.browser.gallery.cancel_pick();
        if view == View::Book {
            self.browser.view = View::Document;
            self.refresh_book();
        } else {
            self.browser.view = view;
        }
    }

    pub(super) fn mode_bar(&mut self, root: &mut Ui, enabled: bool) {
        egui::Panel::top("binder-views")
            .frame(toolbar::bar_frame(root.ctx(), 6))
            .show(root, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let compact = ui.available_width() < 640.;
                        for view in [
                            View::Dashboard,
                            View::Gallery,
                            View::Compare,
                            View::Document,
                            View::Book,
                        ] {
                            if view.tab(ui, self.active_view() == view, compact).clicked() {
                                self.switch_view(view);
                            }
                        }
                        if ui.available_width() > 210. && !self.has_marks() {
                            let caption = if self.active_view() == View::Document {
                                self.scope_caption()
                            } else {
                                tr_format!(
                                    "Properties · {}",
                                    "Egenskaper · {}",
                                    self.scope_caption()
                                )
                            };
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                line(
                                    ui,
                                    RichText::new(&caption).color(secondary_ink(ui)).size(12.),
                                )
                                .on_hover_text(caption);
                            });
                        }
                    });
                });
            });
    }

    pub(super) fn browser_view(&mut self, ui: &mut Ui) {
        if self.browser.order.is_empty() && !self.library.entries.is_empty() {
            self.browser.order = self.reading_indices();
        }
        match self.browser.view {
            View::Gallery => self.gallery(ui),
            View::Compare => self.compare(ui),
            _ => self.dashboard(ui),
        }
    }

    fn show_all_documents(&mut self) {
        if self.search.open {
            self.close_search();
        }
        self.search.query.clear();
        self.filter = Filter::All;
        self.folder = None;
        self.desk.folder = None;
        self.category = None;
        self.filter();
    }

    pub(super) fn open_document(&mut self, index: usize) {
        if !self.visible.contains(&index) {
            self.show_all_documents();
            self.notice = tr(
                "Document filters cleared to show this file.",
                "Dokumentfiltrene ble fjernet for å vise filen.",
            )
            .into();
        }
        self.selection.collective = false;
        self.select_visible(index);
        self.reveal = true;
        self.switch_view(View::Document);
    }

    fn dashboard(&mut self, ui: &mut Ui) {
        if self.browser.groups.is_empty() && !self.browser.order.is_empty() {
            for filter in [
                Filter::Stage(Stage::Draft),
                Filter::Stage(Stage::Review),
                Filter::Stage(Stage::Approved),
                Filter::Stage(Stage::Archived),
                Filter::Changed,
                Filter::Due,
                Filter::Overrides,
            ] {
                let indices = self
                    .browser
                    .order
                    .iter()
                    .copied()
                    .filter(|&i| filter.accepts(&self.library.entries[i], &self.day))
                    .collect();
                self.browser.groups.push((filter, indices));
            }
            if !self
                .browser
                .groups
                .iter()
                .any(|(filter, items)| *filter == self.browser.filter && !items.is_empty())
            {
                self.browser.filter = Filter::All;
            }
        }
        let wide = ui.available_width() >= 850.;
        egui::ScrollArea::vertical()
            .id_salt("dashboard")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let root = self.root.as_deref().unwrap();
                let name = recent::name(root, self.library.project.as_deref()).into_owned();
                let path = root.display().to_string();
                let project = self.library.project.is_some();
                let safe = !self.library.inventory.unsafe_project;
                let heading = |ui: &mut Ui| {
                    line(ui, RichText::new(&name).heading().size(24.)).on_hover_text(&name);
                    line(ui, RichText::new(&path).color(secondary_ink(ui))).on_hover_text(&path);
                };
                let actions = |app: &mut Self, ui: &mut Ui| {
                    ui.horizontal(|ui| {
                        let settings = if project {
                            tr("Project settings…", "Prosjektinnstillinger…")
                        } else {
                            tr("Create project…", "Opprett prosjekt…")
                        };
                        if ui.add_enabled(safe, Button::new(settings)).clicked() {
                            if project {
                                app.edit_project(None);
                            } else {
                                app.create_from_open_folder();
                            }
                        }
                        if ui
                            .add_enabled(
                                safe,
                                Button::new(tr("+ New document…", "+ Nytt dokument…"))
                                    .fill(chrome::ink(ui, "selected")),
                            )
                            .on_hover_text(tr(
                                "Create a Markdown file and open it in Linje Writer",
                                "Opprett en Markdown-fil og åpne den i Linje Writer",
                            ))
                            .clicked()
                        {
                            app.new_markdown(&ui.ctx().clone());
                        }
                    });
                };
                if wide {
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width() - 352., 52.),
                            Layout::top_down(Align::Min),
                            heading,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            actions(self, ui)
                        });
                    });
                } else {
                    heading(ui);
                    actions(self, ui);
                }
                ui.add_space(10.);
                if wide {
                    let width = ui.available_width();
                    let side = (width * 0.30).clamp(315., 420.);
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(
                                width - side - 16.,
                                (ui.ctx().content_rect().height() - 175.).max(300.),
                            ),
                            Layout::top_down(Align::Min),
                            |ui| self.contents(ui),
                        );
                        ui.add_space((16. - ui.spacing().item_spacing.x * 2.).max(0.));
                        ui.vertical(|ui| self.shortcuts(ui));
                    });
                } else {
                    self.contents(ui);
                    ui.add_space(10.);
                    self.shortcuts(ui);
                }
            });
    }

    fn arrange_chapters(&mut self) {
        self.show_all_documents();
        self.order = Sort::Reading;
        self.sort();
        self.desk.flat = true;
        self.desk.navigation = true;
        self.desk.properties = Some(false);
        self.selection.collective = false;
        self.switch_view(View::Document);
        self.notice = self.order_hint().into();
    }

    fn order_hint(&self) -> &'static str {
        if self.library.project.is_some() {
            tr(
                "Drag to reorder. Binder saves the order in the project file.",
                "Dra for å endre rekkefølgen. Binder lagrer den i prosjektfilen.",
            )
        } else {
            tr(
                "Drag to reorder. The first move creates a project file in this folder.",
                "Dra for å endre rekkefølgen. Første flytting oppretter en prosjektfil i mappen.",
            )
        }
    }

    fn contents(&mut self, ui: &mut Ui) {
        surface(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.heading(tr("Contents", "Innhold"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let allow =
                        self.library.entries.len() > 1 && !self.library.inventory.unsafe_project;
                    if ui
                        .add_enabled(allow, Button::new(tr("Arrange chapters", "Ordne kapitler")))
                        .on_hover_text(self.order_hint())
                        .clicked()
                    {
                        self.arrange_chapters();
                    }
                });
            });
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui| {
                let filters = std::iter::once((Filter::All, self.browser.order.len())).chain(
                    self.browser
                        .groups
                        .iter()
                        .map(|(f, items)| (*f, items.len()))
                        .filter(|(_, n)| *n > 0),
                );
                for (filter, n) in filters {
                    let label = match filter {
                        Filter::All => tr("All", "Alle"),
                        Filter::Overrides => tr("Own layout", "Eget oppsett"),
                        _ => filter.caption(&self.library),
                    };
                    if ui
                        .selectable_label(self.browser.filter == filter, format!("{label}  {n}"))
                        .clicked()
                    {
                        self.browser.filter = filter;
                    }
                }
            });
            ui.separator();
            let group = self.browser.group(self.browser.filter);
            if group.is_empty() {
                ui.label(tr(
                    "Check the document list or create your first document.",
                    "Sjekk dokumentlisten eller opprett ditt første dokument.",
                ));
                return;
            }
            let mut open = None;
            let height = (ui.ctx().content_rect().height() - 305.).max(254.);
            egui::ScrollArea::vertical()
                .id_salt(("contents", self.browser.filter.label()))
                .max_height(height)
                .auto_shrink([false, true])
                .show_rows(ui, 54., group.len(), |ui, range| {
                    for pos in range {
                        let index = group[pos];
                        let entry = &self.library.entries[index];
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 54.), Sense::click());
                        let path = entry.source.relative.display().to_string();
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                ui.is_enabled(),
                                format!("{} · {path}", entry.title),
                            )
                        });
                        let response = response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(&path);
                        if response.clicked() {
                            open = Some(index);
                        }
                        if response.hovered() || response.has_focus() {
                            ui.painter().rect_filled(rect, 4., chrome::ink(ui, "over"));
                        }
                        let number = (self.browser.filter == Filter::All).then_some(pos + 1);
                        contents_row(ui, rect, entry, number, entry.due(&self.day));
                    }
                });
            if let Some(index) = open {
                self.open_document(index);
            }
        });
    }

    fn shortcuts(&mut self, ui: &mut Ui) {
        surface(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading(tr("Project tools", "Prosjektverktøy"));
            ui.add_space(4.);
            if let Some(warning) = self.inventory_warning() {
                ui.colored_label(chrome::ink(ui, "error"), warning);
            } else {
                let label = if self.library.fixed().is_some() {
                    tr("Fixed document list", "Fast dokumentliste")
                } else {
                    tr("Following folder", "Følger mappen")
                };
                ui.label(RichText::new(label).color(secondary_ink(ui)));
            }
            let count = self.library.inventory.others.len();
            if count > 0 {
                ui.label(tr_format!(
                    "{count} files outside the list",
                    "{count} filer utenfor listen"
                ));
            }
            let shortcut = |ui: &mut Ui, title: &str, enabled: bool| {
                ui.add_enabled(
                    enabled,
                    Button::new(title).min_size(vec2(ui.available_width(), 30.)),
                )
                .clicked()
            };
            let has_documents = !self.library.entries.is_empty();
            let issues = self.inventory_warning().is_some() || !self.library.errors.is_empty();
            if issues || self.library.fixed().is_some() {
                let title = if issues {
                    tr("Review files…", "Se gjennom filer…")
                } else {
                    tr("Manage documents…", "Administrer dokumenter…")
                };
                if shortcut(ui, title, true) {
                    self.panel = Some(Panel::Documents(Default::default()));
                }
            } else if shortcut(ui, tr("Show folder", "Vis mappe"), true) {
                show_file(self.root.as_deref().unwrap());
            }
            let inserts = self
                .library
                .project
                .as_ref()
                .map_or(0, |p| p.rules.inserts.len());
            let title = if inserts > 0 {
                tr_format!("Inserted pages · {inserts}…", "Innsatte sider · {inserts}…")
            } else {
                tr("Insert book pages…", "Sett inn boksider…").into()
            };
            if shortcut(
                ui,
                &title,
                has_documents && !self.library.inventory.unsafe_project,
            ) {
                self.edit_inserts();
            }
            if shortcut(
                ui,
                tr("Project overview PDF…", "Prosjektoversikt som PDF…"),
                has_documents || !self.library.inventory.gaps.is_empty(),
            ) {
                self.panel = Some(Panel::Overview(Box::new(overview::Editor::new(self))));
            }
            if shortcut(ui, tr("File history…", "Filhistorikk…"), true) {
                self.open_history(false);
            }
        });
        ui.add_space(10.);
        surface(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading(tr("Where changes are saved", "Hvor endringer lagres"));
            ui.add_space(5.);
            if let Some(project) = &self.library.project {
                let file = project
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                let title = format!("{}  ·  {file}", tr("Project", "Prosjekt"));
                line(ui, RichText::new(title).strong())
                    .on_hover_text(project.path.display().to_string());
                ui.label(tr(
                    "Shared settings, document list and reading order.",
                    "Felles innstillinger, dokumentliste og leserekkefølge.",
                ));
            } else {
                ui.strong(tr("Folder", "Mappe"));
                ui.label(tr(
                    "Changing reading order creates a project file here.",
                    "Endrer du leserekkefølgen, opprettes en prosjektfil her.",
                ));
            }
            ui.separator();
            ui.strong(tr("Each Markdown file", "Hver Markdown-fil"));
            ui.label(tr(
                "Text, properties and individual page settings.",
                "Tekst, egenskaper og eget sideoppsett.",
            ));
            ui.separator();
            ui.strong(tr("Local drafts", "Lokale utkast"));
            ui.label(tr(
                "Unfinished forms stay on this computer until you save or discard them.",
                "Uferdige skjemaer blir på maskinen til du lagrer eller forkaster dem.",
            ));
        });
    }
}

fn contents_row(ui: &Ui, rect: Rect, entry: &Entry, number: Option<usize>, due: bool) {
    let muted = secondary_ink(ui);
    let mut left = rect.left() + 7.;
    if let Some(n) = number {
        let width = ui
            .painter()
            .text(
                rect.left_center() + vec2(7., 0.),
                egui::Align2::LEFT_CENTER,
                format!("{n:02}"),
                egui::FontId::monospace(13.),
                muted,
            )
            .width();
        left += (width + 12.).max(36.);
    }
    let (status, key) = if entry.fields.managed() {
        (
            entry.status(),
            if entry.changed {
                "error"
            } else if entry.fields.status == Stage::Approved {
                "value"
            } else {
                "reference"
            },
        )
    } else if entry.has_overrides() {
        (tr("Own layout", "Eget oppsett"), "definition")
    } else {
        (entry.style.label(), "muted")
    };
    let end = rect.right() - 8.;
    let badge_width = (rect.width() * 0.32).min(198.);
    let details = |x, y, w, text: String, size, key| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), key);
        job.wrap.max_rows = 1;
        job.wrap.max_width = w;
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(egui::pos2(x, y), galley, key);
    };
    let right = |text: &str, y, color| {
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.into(),
            egui::FontId::proportional(13.),
            color,
        );
        job.wrap.max_width = badge_width;
        job.wrap.max_rows = 1;
        let galley = ui.painter().layout_job(job);
        let x = end - galley.size().x;
        ui.painter().galley(egui::pos2(x, y), galley, color);
        x
    };
    let mut right_edge = right(
        status,
        rect.top() + if due { 8. } else { 18. },
        chrome::ink(ui, key),
    );
    if due {
        right_edge = right_edge.min(right(
            Filter::Due.label(),
            rect.top() + 28.,
            chrome::ink(ui, "property"),
        ));
    }
    let width = (right_edge - left - 15.).max(10.);
    let revision = entry.fields.revision_label();
    let mut sub = entry.source.relative.display().to_string();
    for field in [&entry.fields.owner, &revision] {
        if !field.is_empty() {
            sub.push_str("  ·  ");
            sub.push_str(field);
        }
    }
    details(
        left,
        rect.top() + 7.,
        width,
        entry.title.clone(),
        15.,
        chrome::ink(ui, "text"),
    );
    details(left, rect.top() + 29., width, sub, 12., muted);
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() + 1.,
        Stroke::new(0.6, chrome::ink(ui, "line")),
    );
}
