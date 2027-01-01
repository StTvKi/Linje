use super::*;
use crate::locale::{pick as tr, tr_format};
use std::collections::BTreeMap;

pub(crate) struct Workspace {
    pub navigation: bool,
    pub proposed: Option<Box<update::Changes>>,
    pub preview_pending: bool,
    pub preview_error: Option<String>,
    pub properties: Option<bool>,
    pub categories: bool,
    pub flat: bool,
    pub folder: Option<PathBuf>,
    pub collapsed: BTreeSet<String>,
    pub collective: bool,
    pub sections: options::Sections,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            navigation: true,
            proposed: None,
            preview_pending: false,
            preview_error: None,
            properties: None,
            categories: false,
            flat: false,
            folder: None,
            collapsed: BTreeSet::new(),
            collective: false,
            sections: options::Sections::with_open(0),
        }
    }
}
impl Workspace {
    pub fn reset_scope(&mut self) {
        self.folder = None;
        self.collapsed.clear();
        self.flat = false;
        self.collective = false;
    }
}

pub(super) struct Node {
    pub branch: Option<String>,
    pub file: Option<usize>,
    pub gap: Option<usize>,
    pub depth: usize,
    count: usize,
}

fn parent(path: &str) -> &str {
    categories::parent(path)
}

fn branch_button(
    ui: &mut Ui,
    name: &str,
    count: usize,
    active: bool,
    width: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 28.), egui::Sense::click());
    let theme = chrome::theme(ui);
    if active || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(
            rect,
            4,
            theme.color(if active { "selected" } else { "over" }),
        );
    }
    let ink = secondary_ink(ui);
    let right = ui.painter().text(
        rect.right_center() - vec2(8., 0.),
        egui::Align2::RIGHT_CENTER,
        count.to_string(),
        egui::FontId::proportional(12.),
        ink,
    );
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.into(),
        egui::TextStyle::Heading.resolve(ui.style()),
        ui.visuals().text_color(),
    );
    job.wrap.max_width = (right.left() - rect.left() - 18.).max(1.);
    job.wrap.max_rows = 1;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        rect.left_center() + vec2(7., -galley.size().y / 2.),
        galley,
        ink,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, name)
    });
    response
}

impl Studio {
    fn group_label(&self, filtered: bool) -> &'static str {
        match (self.library.project.is_some(), filtered) {
            (true, false) => tr("Entire project", "Hele prosjektet"),
            (true, true) => tr("Filtered project", "Filtrert prosjekt"),
            (false, false) => tr("Entire folder", "Hele mappen"),
            (false, true) => tr("Filtered folder", "Filtrert mappe"),
        }
    }

    pub(crate) fn scope_caption(&self) -> String {
        if self.batch.is_some() {
            return tr("Temporary batch", "Engangsjobb").into();
        }
        if self.has_marks() {
            return crate::locale::tr_format!(
                "Checked · {}",
                "Avkrysset · {}",
                self.marked.len()
                    + self
                        .library
                        .inventory
                        .gaps
                        .iter()
                        .filter(|g| g.marked)
                        .count()
            );
        }
        if self.group_active() {
            let group = if let Some(path) = &self.category {
                if path.is_empty() {
                    tr("Uncategorized", "Uten kategori").to_owned()
                } else {
                    path.replace('/', " › ")
                }
            } else if let Some(path) = &self.desk.folder {
                folder_name(path)
            } else if self.visible.len() != self.library.entries.len() {
                self.group_label(true).into()
            } else {
                self.group_label(false).into()
            };
            format!(
                "{group}  ·  {}",
                self.visible.len() + self.gaps(batch::Scope::Visible, false).len()
            )
        } else {
            self.selected().map_or_else(
                || tr("No selection", "Ingen valgt").into(),
                |e| crate::locale::tr_format!("Active file · {}", "Aktiv fil · {}", e.title),
            )
        }
    }

    // A path is only a grouping key. An entry occurs once, even when both
    // its disk folder and its assigned category have the same name.
    pub(super) fn branch_key(&self, index: usize) -> String {
        let e = &self.library.entries[index];
        if self.desk.categories {
            e.category().unwrap_or("/").to_owned()
        } else {
            categories::key(e.folder()).unwrap_or_else(|_| e.folder().display().to_string())
        }
    }

    fn group_key(&self) -> Option<String> {
        if self.desk.categories {
            self.category.as_ref().map(|path| {
                if path.is_empty() {
                    "/".into()
                } else {
                    path.clone()
                }
            })
        } else {
            self.desk
                .folder
                .as_deref()
                .and_then(|p| categories::key(p).ok())
        }
    }

    pub(super) fn include_branch(&mut self, i: usize) {
        if !self.in_branch(i) {
            self.category = None;
            self.desk.folder = None;
            self.desk.collective = false;
            self.visible.clone_from(&self.matches);
        }
    }

    fn open_branch(&mut self, group: Option<&str>) {
        self.category = None;
        self.desk.folder = None;
        if let Some(path) = group {
            self.desk.collapsed.remove(path);
            if self.desk.categories {
                self.category = Some(if path == "/" {
                    String::new()
                } else {
                    path.to_owned()
                });
            } else {
                self.desk.folder = Some(path.into());
            }
        }
        self.clear_marks();
        self.desk.collective = true;
        self.filter();
        self.reveal = false;
    }

    pub(super) fn structure_tools(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.spacing_mut().button_padding.x = 5.;
            for (flat, categories, name) in [
                (true, false, tr("List", "Liste")),
                (false, false, tr("Folders", "Mapper")),
                (false, true, tr("Categories", "Kategorier")),
            ] {
                if ui
                    .selectable_label(
                        self.desk.flat == flat && self.desk.categories == categories,
                        name,
                    )
                    .on_hover_text(if categories {
                        tr_format!(
                            "Group documents by category · {} uncategorized",
                            "Grupper dokumenter etter kategori · {} uten kategori",
                            self.tree.unassigned
                        )
                    } else if flat {
                        tr(
                            "Show all documents in one sorted list",
                            "Vis alle dokumentene i én sortert liste",
                        )
                        .into()
                    } else {
                        tr(
                            "Group documents by folder and subfolder",
                            "Grupper dokumenter etter mappe og undermappe",
                        )
                        .into()
                    })
                    .clicked()
                {
                    if self.desk.flat == flat && self.desk.categories == categories {
                        continue;
                    }
                    self.desk.flat = flat;
                    self.desk.categories = categories;
                    self.desk.collapsed.clear();
                    if self.desk.collective
                        && !self.has_marks()
                        && (self.category.is_some() || self.desk.folder.is_some())
                    {
                        self.mark_visible();
                        self.desk.collective = false;
                    }
                    self.category = None;
                    self.desk.folder = None;
                    self.filter();
                }
            }
            if self.desk.categories {
                if utility(
                    ui,
                    Icon::Add,
                    tr("Create a category", "Opprett en kategori"),
                )
                .clicked()
                {
                    self.edit_project(Some(categories::Action::New));
                }
                if ui
                    .add_enabled(
                        self.current.is_some(),
                        Button::new(tr("Assign", "Tilordne")).frame(false),
                    )
                    .on_hover_text(tr(
                        "Assign a category to the active selection",
                        "Tilordne en kategori til utvalget",
                    ))
                    .clicked()
                {
                    self.edit_project(Some(categories::Action::Assign));
                }
            }
        });
        let selected = self.group_active() && self.group_key().is_none();
        let caption = if self.matches.len() == self.library.entries.len() {
            self.group_label(false)
        } else {
            self.group_label(true)
        };
        if branch_button(
            ui,
            caption,
            self.matches.len()
                + if self.search.query.is_empty()
                    && self.filter == Filter::All
                    && self.folder.is_none()
                {
                    self.library.inventory.gaps.len()
                } else {
                    0
                },
            selected,
            ui.available_width(),
        )
        .clicked()
        {
            self.open_branch(None);
        }
        if let Some(key) = self.group_key() {
            ui.horizontal(|ui| {
                if ui
                    .small_button("×")
                    .on_hover_text(tr("Leave this group", "Forlat gruppen"))
                    .clicked()
                {
                    self.open_branch(None);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.desk.categories
                        && self
                            .library
                            .project
                            .as_ref()
                            .is_some_and(|p| p.rules.categories.paths.contains(&key))
                    {
                        ui.menu_button(tr("Manage", "Administrer"), |ui| {
                            if ui
                                .button(tr("Rename or move", "Endre navn eller flytt"))
                                .clicked()
                            {
                                self.edit_project(Some(categories::Action::Edit(key.clone())));
                                ui.close();
                            }
                            if ui.button(tr("Remove category", "Fjern kategori")).clicked() {
                                ui.close();
                                self.remove_category(ui.ctx(), &key);
                            }
                        });
                    }
                    let name = if key == "/" {
                        tr("Uncategorized", "Uten kategori")
                    } else {
                        categories::leaf(&key)
                    };
                    line(ui, RichText::new(name).strong()).on_hover_text(&key);
                });
            });
        }
    }

    fn remove_category(&mut self, ctx: &Context, path: &str) {
        if !self.library.inventory.unsafe_project
            && let Some(mut project) = self.library.project.as_deref().cloned()
            && native::confirm_output(
                tr("Remove Category", "Fjern kategori"),
                &tr_format!(
                    "Remove “{path}”? Its documents lose their assignment and follow the folder setting. All files stay in place.",
                    "Fjerne «{path}»? Dokumentene mister tilordningen og følger mappeinnstillingen. Alle filer blir liggende."
                ),
            )
        {
            match project
                .rules
                .categories
                .remove(path)
                .and_then(|_| project.save())
            {
                Ok(()) => {
                    self.open_branch(None);
                    self.refresh(ctx);
                }
                Err(e) => self.notice = e.to_string(),
            }
        }
    }

    // Build only a small row description for each item. The scroll area
    // lays out widgets and text solely for rows inside the viewport.
    pub(super) fn tree_nodes(&self) -> Vec<Node> {
        let mut children = BTreeMap::<String, Vec<Node>>::new();
        let mut counts = BTreeMap::<String, usize>::new();
        let mut append = |path: String, file: Option<usize>, gap: Option<usize>| {
            let mut prefix = String::new();
            let mut depth = 0;
            let parts = if path == "/" {
                vec!["/"]
            } else {
                path.split('/').filter(|s| !s.is_empty()).collect()
            };
            for part in parts {
                let key = if prefix.is_empty() {
                    part.into()
                } else {
                    format!("{prefix}/{part}")
                };
                let count = counts.entry(key.clone()).or_insert_with(|| {
                    children.entry(prefix.clone()).or_default().push(Node {
                        depth,
                        branch: Some(key.clone()),
                        file: None,
                        gap: None,
                        count: 0,
                    });
                    0
                });
                *count += usize::from(file.is_some() || gap.is_some());
                prefix = key;
                depth += 1;
            }
            if file.is_some() || gap.is_some() {
                children.entry(prefix).or_default().push(Node {
                    depth,
                    branch: None,
                    file,
                    gap,
                    count: 1,
                });
            }
        };
        let ranks = self.library.positions();
        let mut rows: Vec<_> = self.matches.iter().map(|&i| (Some(i), None)).collect();
        if self.search.query.is_empty()
            && self.filter == Filter::All
            && self.folder.is_none()
            && !self.library.inventory.gaps.is_empty()
        {
            rows.extend((0..self.library.inventory.gaps.len()).map(|k| (None, Some(k))));
            if self.order == Sort::Reading {
                rows.sort_by_cached_key(|&(i, k)| {
                    let p = if let Some(i) = i {
                        &self.library.entries[i].source.relative
                    } else {
                        &self.library.inventory.gaps[k.unwrap()].path
                    };
                    let path = categories::key(p).unwrap_or_default();
                    (
                        ranks.get(path.as_str()).copied().unwrap_or(usize::MAX),
                        path.to_lowercase(),
                    )
                });
            }
        }
        for (i, k) in rows {
            if let Some(k) = k {
                let g = &self.library.inventory.gaps[k];
                let group = if self.desk.flat {
                    String::new()
                } else if self.desk.categories {
                    g.category.clone().unwrap_or("/".into())
                } else {
                    g.path
                        .parent()
                        .and_then(|p| categories::key(p).ok())
                        .unwrap_or_default()
                };
                append(group, None, Some(k));
                continue;
            }
            let i = i.unwrap();
            append(
                if self.desk.flat {
                    String::new()
                } else {
                    self.branch_key(i)
                },
                Some(i),
                None,
            );
        }
        if self.desk.categories
            && self.search.query.is_empty()
            && self.filter == Filter::All
            && self.folder.is_none()
        {
            for (path, _) in &self.tree.rows {
                append(path.clone(), None, None);
            }
        }
        let mut stack = children.remove("").unwrap_or_default();
        stack.reverse();
        let mut nodes = vec![];
        while let Some(mut node) = stack.pop() {
            if let Some(key) = &node.branch {
                node.count = counts[key];
                if (!self.desk.collapsed.contains(key) || !self.search.query.is_empty())
                    && let Some(items) = children.remove(key)
                {
                    stack.extend(items.into_iter().rev());
                }
            }
            nodes.push(node);
        }
        nodes
    }

    pub(super) fn branch_row(
        &mut self,
        ui: &mut Ui,
        key: &str,
        depth: usize,
        row: f32,
        nodes: &[Node],
    ) {
        let active = self.group_key().as_deref() == Some(key);
        let closed = self.desk.collapsed.contains(key) && self.search.query.is_empty();
        let name = if key == "/" {
            tr("Uncategorized", "Uten kategori")
        } else {
            categories::leaf(key)
        };
        let count = nodes
            .iter()
            .find(|n| n.branch.as_deref() == Some(key))
            .map_or(0, |n| n.count);
        ui.push_id(key, |ui| {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), row),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    ui.add_space((depth as f32 * 14.).min(65.));
                    if ui
                        .add_enabled(
                            self.search.query.is_empty(),
                            Button::new(if closed { "▶" } else { "▼" }).frame(false),
                        )
                        .on_hover_text(if closed {
                            tr("Expand", "Utvid")
                        } else {
                            tr("Collapse", "Slå sammen")
                        })
                        .clicked()
                        && !self.desk.collapsed.remove(key)
                    {
                        self.desk.collapsed.insert(key.into());
                    }
                    let moving = active
                        && count > 0
                        && self.order == Sort::Reading
                        && self.matches.len() == self.library.entries.len();
                    let space = if moving { 55. } else { 0. };
                    if branch_button(
                        ui,
                        name,
                        count,
                        active,
                        (ui.available_width() - space).max(30.),
                    )
                    .on_hover_text(key)
                    .clicked()
                    {
                        self.open_branch(Some(key));
                    }
                    if moving {
                        let siblings = nodes
                            .iter()
                            .filter(|n| n.count > 0)
                            .filter_map(|n| n.branch.as_deref())
                            .filter(|p| parent(p) == parent(key))
                            .collect::<Vec<_>>();
                        if let Some(pos) = siblings.iter().position(|p| *p == key) {
                            for (after, slot, arrow) in
                                [(false, pos.wrapping_sub(1), "↑"), (true, pos + 1, "↓")]
                            {
                                if ui
                                    .add_enabled(
                                        slot < siblings.len(),
                                        Button::new(arrow).min_size(vec2(23., 22.)),
                                    )
                                    .on_hover_text(tr(
                                        "Move this group in the project reading order",
                                        "Flytt gruppen i prosjektets leserekkefølge",
                                    ))
                                    .clicked()
                                    && let Err(e) = self.move_branch(key, siblings[slot], after)
                                {
                                    self.notice = e.to_string();
                                }
                            }
                        }
                    }
                },
            );
        });
    }

    pub(super) fn tree_drop(
        &self,
        ui: &Ui,
        top: f32,
        stride: f32,
        nodes: &[Node],
    ) -> Option<(usize, usize)> {
        let dragged = egui::DragAndDrop::payload::<order::Row>(ui.ctx())?;
        let pointer = ui.input(|i| i.pointer.interact_pos())?;
        if !ui.is_enabled() || !ui.clip_rect().contains(pointer) {
            return None;
        }
        order::drag_scroll(ui, pointer);
        let pos = (pointer.y - top) / stride;
        let target = nodes.get(pos as usize)?.file?;
        if !self.desk.flat && self.branch_key(target) != self.branch_key(dragged.0) {
            return None;
        }
        let from = self.visible.iter().position(|i| *i == dragged.0)?;
        let target_pos = self.visible.iter().position(|i| *i == target)?;
        let after = pos.fract() >= 0.5;
        let to = if (from < target_pos) == after {
            target_pos
        } else {
            let range = from.min(target_pos) + 1..from.max(target_pos);
            let mut siblings = range.filter(|&k| {
                self.desk.flat || self.branch_key(self.visible[k]) == self.branch_key(target)
            });
            if after {
                siblings.next()?
            } else {
                siblings.next_back()?
            }
        };
        ui.painter().hline(
            ui.max_rect().x_range(),
            top + pos.round() * stride,
            (2., chrome::ink(ui, "accent")),
        );
        ui.input(|i| i.pointer.primary_released())
            .then_some((from, to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    #[test]
    fn moving_a_document_within_a_group_keeps_other_groups_in_place() {
        let root = Folder::new("interleaved chapters");
        root.put("A/1.md", "# One");
        root.put("A/2.md", "# Two");
        root.put("B/3.md", "# Three");
        let mut p = project::Project::open(&root.0).unwrap();
        p.rules.reading_order = vec!["A/1.md".into(), "B/3.md".into(), "A/2.md".into()];
        p.save().unwrap();
        let mut app = Studio::new(
            &Context::default(),
            Some("unused.png".into()),
            VecDeque::new(),
        );
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.filter();
        assert_eq!(app.visible, [0, 2, 1]);
        app.move_document(0, 2).unwrap();
        assert_eq!(app.visible, [1, 2, 0]);
        app.search.query = "Two".into();
        app.filter();
        assert!(app.move_branch("A", "B", true).is_err());
        assert_eq!(app.reading_indices(), [1, 2, 0]);
    }

    #[test]
    fn nested_groups_select_once_and_sorting_does_not_change_chapters() {
        let root = Folder::new("logical groups");
        let a = root.put("A/01.md", "# Zebra");
        let b = root.put("A/Sub/02.md", "# Apple");
        let c = root.put("B/Øvelse.md", "# Third");
        let original = root.scan();
        let mut project = project::Project::open(&root.0).unwrap();
        let groups = &mut project.rules.categories;
        groups.follow_folders = true;
        groups.create("", "Appendix").unwrap();
        groups.assign(&[&original.entries[2]], "Appendix").unwrap();
        project.save().unwrap();
        let mut app = Studio::new(
            &Context::default(),
            Some("unused.png".into()),
            VecDeque::new(),
        );
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.tree = categories::Tree::build(&app.library);
        app.desk.categories = true;
        app.filter();
        assert_eq!(app.branch_key(2), "Appendix");
        assert_eq!(
            app.tree_nodes()
                .iter()
                .filter_map(|n| n.file)
                .collect::<Vec<_>>(),
            [0, 1, 2]
        );
        app.desk.collapsed.insert("A".into());
        assert_eq!(
            app.tree_nodes()
                .iter()
                .filter_map(|n| n.file)
                .collect::<Vec<_>>(),
            [2]
        );
        app.open_branch(Some("A"));
        assert_eq!(app.selection_indices(), [0, 1]);
        app.order = Sort::Title;
        app.sort();
        assert_eq!(app.selection_indices(), [1, 0]);
        assert_eq!(app.chapter_order(&app.target_entries()), [1, 0]);
        assert!(app.move_document(0, 1).is_err());
        app.marked.insert(1);
        assert_eq!(app.selection_indices(), [1]);
        app.open_branch(Some("A/Sub"));
        assert_eq!(app.selection_indices(), [1]);
        app.order = Sort::Reading;
        app.open_branch(None);
        app.move_branch("Appendix", "A", false).unwrap();
        assert_eq!(app.selection_indices(), [2, 0, 1]);
        assert_eq!(
            project::Project::open(&root.0).unwrap().rules.reading_order,
            ["B/Øvelse.md", "A/01.md", "A/Sub/02.md"]
        );
        app.desk.categories = false;
        app.open_branch(Some("B"));
        assert_eq!(app.selection_indices(), [2]);
        for (path, text) in [(a, "# Zebra"), (b, "# Apple"), (c, "# Third")] {
            assert_eq!(std::fs::read_to_string(path).unwrap(), text);
        }
    }
}
