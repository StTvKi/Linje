use super::*;
use crate::locale::{pick as tr, tr_format};
use ark_desktop::{
    dialog,
    document::{DocumentStyle, PaperSize, Settings},
    file_io,
    paper::{
        Paper,
        directory::{Directory, Group, Item},
    },
    toolbar,
};
use egui::{Ui, vec2};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum Scope {
    All,
    Visible,
    Selected,
}
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum By {
    None,
    Category,
    Folder,
    Status,
}
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum File {
    Title,
    Name,
    Path,
}
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Options {
    scope: Scope,
    group: By,
    file: File,
    style: DocumentStyle,
    size: PaperSize,
    landscape: bool,
    title: String,
    label: String,
    date: bool,
    count: bool,
    project: [bool; 4],
    fields: [bool; 11],
}

fn fields() -> [&'static str; 11] {
    [
        tr("Document number", "Dokumentnummer"),
        tr("Revision", "Revisjon"),
        "Status",
        tr("Document author", "Dokumentforfatter"),
        tr("Owner", "Eier"),
        tr("Tags", "Stikkord"),
        tr("Revision date", "Revisjonsdato"),
        tr("Next review", "Neste gjennomgang"),
        tr("Approved by", "Godkjent av"),
        tr("Approval date", "Godkjenningsdato"),
        tr("Valid from", "Gyldig fra"),
    ]
}

// Both the availability counts and the printed entries use these exact values.
fn field_values(entry: &Entry) -> [&str; 11] {
    let p = &entry.fields;
    [
        &p.number,
        &p.revision,
        entry.status(),
        p.author_name(),
        &p.owner,
        &p.tags,
        &p.revision_date,
        &p.review_date,
        if p.managed() { &p.approved_by } else { "" },
        if p.managed() { &p.approval_date } else { "" },
        &p.valid_from,
    ]
}

fn displayed_field(index: usize, value: &str) -> String {
    if matches!(index, 6 | 7 | 9 | 10) {
        crate::library::display_date(value)
    } else {
        value.to_owned()
    }
}

#[derive(Default)]
struct Coverage {
    total: usize,
    counts: [usize; 11],
    examples: [String; 11],
}
impl Coverage {
    fn new(entries: Vec<&Entry>) -> Self {
        let mut result = Self {
            total: entries.len(),
            ..Default::default()
        };
        for e in entries {
            for (i, value) in field_values(e).iter().enumerate() {
                if value.trim().is_empty() {
                    continue;
                }
                if result.counts[i] == 0 {
                    result.examples[i] = displayed_field(i, value);
                }
                result.counts[i] += 1;
            }
        }
        result
    }
}

fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    current: &mut T,
    choices: &[T],
    label: impl Fn(T) -> String,
) {
    ui.horizontal(|ui| {
        options::column(ui, 78., |ui| ui.label(name));
        egui::ComboBox::from_id_salt(name)
            .width(ui.available_width() - 5.)
            .truncate()
            .selected_text(label(*current))
            .show_ui(ui, |ui| {
                for &item in choices {
                    ui.selectable_value(current, item, label(item));
                }
            });
    });
}

impl Options {
    pub fn new(app: &Studio) -> Self {
        let lib = &app.library;
        let p = lib.project.as_deref();
        let title = p
            .map(|p| p.values.name.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let root = app.root.as_ref()?;
                (if root.is_dir() {
                    root.file_name()
                } else {
                    root.file_stem()
                })
                .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        let group = if p.is_some_and(|p| {
            p.rules.categories.follow_folders || !p.rules.categories.documents.is_empty()
        }) {
            By::Category
        } else if lib
            .entries
            .iter()
            .any(|e| !e.folder().as_os_str().is_empty())
        {
            By::Folder
        } else {
            By::None
        };
        Self {
            scope: if app.has_marks() {
                Scope::Selected
            } else if !app.visible.is_empty() && app.visible.len() < lib.entries.len() {
                Scope::Visible
            } else {
                Scope::All
            },
            group,
            file: File::Name,
            style: p
                .and_then(|p| p.rules.style)
                .filter(|v| DocumentStyle::ALL.contains(v))
                .unwrap_or_default(),
            size: p.and_then(|p| p.rules.paper).unwrap_or_default(),
            landscape: p.and_then(|p| p.rules.landscape).unwrap_or(false),
            title: p
                .map(|p| &p.rules.overview_title)
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or(title),
            label: p
                .map(|p| &p.rules.overview_label)
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| tr("Project overview", "Prosjektoversikt").into()),
            date: true,
            count: true,
            project: [true, false, false, false],
            fields: [false; 11],
        }
    }
    fn controls(&mut self, ui: &mut Ui, app: &Studio, coverage: &mut Coverage) {
        let scope = self.scope;
        ui.set_width(ui.available_width() - 8.);
        chrome::section(ui, tr("Documents", "Dokumenter"));
        let mut scopes = vec![Scope::All];
        if !app.visible.is_empty() && app.visible.len() != app.library.entries.len() {
            scopes.push(Scope::Visible);
        }
        if app.has_marks() {
            scopes.push(Scope::Selected);
        }
        choice(
            ui,
            tr("Include", "Ta med"),
            &mut self.scope,
            &scopes,
            |s| match s {
                Scope::All => tr_format!(
                    "All files · {}",
                    "Alle filer · {}",
                    app.library.entries.len() + app.library.inventory.gaps.len()
                ),
                Scope::Visible => tr_format!(
                    "Visible · {}",
                    "Synlige · {}",
                    app.visible.len() + app.gaps(crate::batch::Scope::Visible, false).len()
                ),
                Scope::Selected => tr_format!(
                    "Selected · {}",
                    "Valgte · {}",
                    app.marked.len() + app.gaps(crate::batch::Scope::Selection, false).len()
                ),
            },
        );
        choice(
            ui,
            tr("Group by", "Grupper etter"),
            &mut self.group,
            &[By::None, By::Folder, By::Category, By::Status],
            |s| {
                match s {
                    By::None => tr("No grouping", "Ingen gruppering"),
                    By::Folder => tr("Folder", "Mappe"),
                    By::Category => tr("Category", "Kategori"),
                    By::Status => "Status",
                }
                .into()
            },
        );
        choice(
            ui,
            tr("Show", "Vis"),
            &mut self.file,
            &[File::Title, File::Name, File::Path],
            |s| {
                match s {
                    File::Title => tr("Title only", "Bare tittel"),
                    File::Name => tr("Title + filename", "Tittel og filnavn"),
                    File::Path => tr("Title + file path", "Tittel og filsti"),
                }
                .into()
            },
        );
        ui.separator();
        chrome::section(ui, tr("Page layout", "Sideoppsett"));
        choice(
            ui,
            tr("Style", "Stil"),
            &mut self.style,
            &DocumentStyle::ALL,
            |s| s.label().into(),
        );
        choice(
            ui,
            tr("Paper", "Papir"),
            &mut self.size,
            &PaperSize::ALL,
            |s| s.label().into(),
        );
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.landscape, false, tr("Portrait", "Stående"));
            ui.selectable_value(&mut self.landscape, true, tr("Landscape", "Liggende"));
        });
        ui.separator();
        chrome::section(
            ui,
            tr("Overview heading", "Overskrift på prosjektoversikten"),
        );
        for (name, value) in [
            (tr("Text above title", "Over tittelen"), &mut self.label),
            (tr("Overview title", "Tittel"), &mut self.title),
        ] {
            ui.horizontal(|ui| {
                let label = options::column(ui, 103., |ui| ui.label(name));
                ui.add(
                    egui::TextEdit::singleline(value)
                        .id_salt(name)
                        .desired_width(ui.available_width() - 6.),
                )
                .labelled_by(label.id);
            });
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.date, tr("Date", "Dato"));
            ui.checkbox(&mut self.count, tr("File count", "Antall filer"));
        });
        if let Some(p) = &app.library.project {
            ui.horizontal_wrapped(|ui| {
                for ((selected, label), value) in self
                    .project
                    .iter_mut()
                    .zip([
                        tr("Company", "Firma"),
                        tr("Project author", "Prosjektets forfatter"),
                        tr("Client", "Kunde"),
                        tr("Website", "Nettsted"),
                    ])
                    .zip(p.values.fields().into_iter().skip(1))
                {
                    if !value.is_empty() {
                        ui.checkbox(selected, label).on_hover_text(value);
                    }
                }
            });
        }
        ui.separator();
        if self.scope != scope {
            *coverage = Coverage::new(self.entries(app));
        }
        chrome::section(ui, tr("Document details", "Dokumentopplysninger"));
        ui.weak(tr(
            "Only files with a value show the field. Add missing details in Properties.",
            "Feltet vises bare for filer med verdi. Legg til manglende detaljer i Egenskaper.",
        ));
        ui.horizontal(|ui| {
            ui.small(tr("Field", "Felt"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.small(tr("Files", "Filer"));
                ui.small(tr("Example", "Eksempel"));
            });
        });
        for (i, (on, label)) in self.fields.iter_mut().zip(fields()).enumerate() {
            let count = coverage.counts[i];
            let grouped = i == 2 && self.group == By::Status;
            let example = &coverage.examples[i];
            let hint = match i {
                5 => tr("Properties → Tags", "Egenskaper → Stikkord"),
                _ => tr(
                    "Properties → Document control",
                    "Egenskaper → Dokumentstyring",
                ),
            };
            ui.horizontal(|ui| {
                let enabled = count > 0 && !grouped;
                let mut active = *on && enabled;
                let button = ui.add_enabled(enabled, egui::Checkbox::new(&mut active, label));
                if button.changed() {
                    *on = active;
                }
                button
                    .on_hover_text(format!("{example}\n{hint}"))
                    .on_disabled_hover_text(if grouped {
                        tr(
                            "Status is already shown as the group heading.",
                            "Status vises allerede som gruppeoverskrift.",
                        )
                        .into()
                    } else {
                        tr_format!(
                            "No values in this selection. Use {hint}.",
                            "Ingen verdier i utvalget. Bruk {hint}."
                        )
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if grouped {
                        ui.weak(tr("Group heading", "Gruppeoverskrift"));
                        return;
                    }
                    ui.small(format!("{count}/{}", coverage.total))
                        .on_hover_text(tr_format!(
                            "{count} of {} files have a value for {}.",
                            "{count} av {} filer har en verdi for {}.",
                            coverage.total,
                            label.to_lowercase()
                        ));
                    if !example.is_empty() {
                        ui.add(
                            egui::Label::new(egui::RichText::new(example).small().weak())
                                .truncate(),
                        )
                        .on_hover_text(example);
                    }
                });
            });
        }
        if !app.library.errors.is_empty() {
            ui.label(tr_format!(
                "Skipped during scan · {}",
                "Hoppet over ved søk · {}",
                app.library.errors.len()
            ));
        }
    }
    fn entries<'a>(&self, app: &'a Studio) -> Vec<&'a Entry> {
        let mut indices = match self.scope {
            Scope::All => (0..app.library.entries.len()).collect(),
            Scope::Visible => app.visible.clone(),
            Scope::Selected => app.marked.iter().copied().collect(),
        };
        app.sort_indices(&mut indices);
        indices
            .into_iter()
            .map(|i| &app.library.entries[i])
            .collect()
    }

    fn directory(&self, app: &Studio) -> Directory {
        let entries = self.entries(app);
        let project = app.library.project.as_deref();
        let mut summary = vec![];
        if let Some(p) = project {
            for (i, (on, v)) in self
                .project
                .iter()
                .zip(p.values.fields().into_iter().skip(1))
                .enumerate()
            {
                if *on && !v.is_empty() {
                    summary.push(match i {
                        1 => tr_format!("By {v}", "Av {v}"),
                        2 => tr_format!("For {v}", "For {v}"),
                        _ => v.to_owned(),
                    });
                }
            }
        }
        if self.date {
            summary.push(app.date.clone());
        }
        let gaps = app.gaps(
            if self.scope == Scope::Visible {
                crate::batch::Scope::Visible
            } else {
                crate::batch::Scope::Selection
            },
            self.scope == Scope::All,
        );
        let total = entries.len() + gaps.len();
        let count = if self.count {
            format!(
                "{} {}",
                total,
                if total == 1 {
                    tr("file", "fil")
                } else {
                    tr("files", "filer")
                }
            )
        } else {
            String::new()
        };
        let mut groups = BTreeMap::<String, Vec<Item>>::new();
        for e in entries {
            let path = &e.source.relative;
            let p = &e.fields;
            let group = match self.group {
                By::None => tr("Documents", "Dokumenter").to_owned(),
                By::Status => e.status().to_owned(),
                By::Folder => {
                    if e.folder().as_os_str().is_empty() {
                        tr("Top level", "Øverste nivå").to_owned()
                    } else {
                        e.folder()
                            .iter()
                            .map(|s| s.to_string_lossy())
                            .collect::<Vec<_>>()
                            .join("  /  ")
                    }
                }
                By::Category => e
                    .category()
                    .unwrap_or(tr("Uncategorized", "Uten kategori"))
                    .replace('/', "  /  "),
            };
            let value = match self.file {
                File::Title => String::new(),
                File::Name => path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                File::Path => path
                    .iter()
                    .map(|s| s.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
            };
            let mut reference = vec![];
            let mut detail = vec![];
            let values = field_values(e);
            for (i, v) in values.iter().enumerate() {
                if self.fields[i] && !v.trim().is_empty() {
                    match i {
                        0 => reference.push(tr_format!("Document no.  {v}", "Dok.nr.  {v}")),
                        1 => reference.push(p.revision_label()),
                        2 if self.group == By::Status => (),
                        3 => detail.push(tr_format!("Author  {v}", "Forfatter  {v}")),
                        _ => detail.push(format!("{}  {}", fields()[i], displayed_field(i, v))),
                    }
                }
            }
            groups.entry(group).or_default().push(Item {
                title: e.title.clone(),
                reference: reference.join("  ·  "),
                path: value,
                detail: detail.join("   ·   "),
            });
        }
        for g in gaps {
            groups
                .entry(tr("Check files", "Sjekk filer").into())
                .or_default()
                .push(Item {
                    title: g.path.display().to_string(),
                    reference: g.problem.label().into(),
                    path: String::new(),
                    detail: String::new(),
                });
        }
        Directory {
            label: self.label.clone(),
            count,
            title: self.title.clone(),
            summary: summary.join("   ·   "),
            groups: groups
                .into_iter()
                .map(|(name, items)| Group { name, items })
                .collect(),
        }
    }
    fn render(&self, app: &Studio) -> Paper {
        let mut settings = Settings {
            document_style: Some(self.style),
            ..Default::default()
        };
        settings.layout.paper = self.size;
        settings.layout.landscape = self.landscape;
        settings.footer.right = "{page}  /  {pages}".into();
        if let Some(project) = &app.library.project {
            settings
                .pdf_metadata
                .author
                .clone_from(&project.values.author);
            settings
                .pdf_metadata
                .organization
                .clone_from(&project.values.company);
        }
        self.directory(app).compose(&settings, &app.date)
    }
}

pub struct Editor {
    format: ark_desktop::pdf::Format,
    pub(super) options: Options,
    initial_title: String,
    initial_label: String,
    coverage: Coverage,
    paper: Option<Paper>,
    update_at: Option<Instant>,
    view: PageView,
    sync: ScrollSync,
    error: String,
}
impl Editor {
    pub fn restore_options(&mut self, options: Options) {
        self.options = options;
        self.update_at = Some(Instant::now());
    }

    pub fn new(app: &Studio) -> Self {
        Self::from_options(app, Options::new(app))
    }
    pub fn restore(app: &Studio, options: Options, same_project: bool) -> Self {
        // Keep a recovered preview editable without replacing newer headings.
        let mut editor = Self::from_options(app, options);
        if same_project {
            let original = Options::new(app);
            editor.initial_title = original.title;
            editor.initial_label = original.label;
        }
        editor
    }
    fn from_options(app: &Studio, options: Options) -> Self {
        Self {
            format: Default::default(),
            initial_title: options.title.clone(),
            initial_label: options.label.clone(),
            coverage: Coverage::new(options.entries(app)),
            options,
            paper: None,
            update_at: None,
            view: PageView::new("overview"),
            sync: ScrollSync::new(true),
            error: String::new(),
        }
    }
    fn remember_heading(&self, app: &mut Studio) -> io::Result<()> {
        let project = app.library.project.as_ref();
        let title = self.options.title != self.initial_title
            && self.options.title != project.map_or("", |p| p.rules.overview_title.as_str());
        let label = self.options.label != self.initial_label
            && self.options.label != project.map_or("", |p| p.rules.overview_label.as_str());
        if !(title || label) || !app.root.as_ref().is_some_and(|root| root.is_dir()) {
            return Ok(());
        }
        app.save_folder_rules(|rules| {
            if title {
                rules.overview_title.clone_from(&self.options.title);
            }
            if label {
                rules.overview_label.clone_from(&self.options.label);
            }
        })
    }
    #[cfg(test)]
    fn write(&self, app: &mut Studio, path: &Path) -> io::Result<()> {
        self.write_pdf(app, path, Default::default()).map(|_| ())
    }
    fn write_pdf(
        &self,
        app: &mut Studio,
        path: &Path,
        profile: ark_desktop::pdf::Profile,
    ) -> io::Result<bool> {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
        {
            return Err(io::Error::other(tr(
                "Choose a .pdf file.",
                "Velg en .pdf-fil.",
            )));
        }
        if app.library.inventory.unsafe_project {
            return Err(file_io::changed());
        }
        let expected = file_io::destination(path)?;
        let output = self
            .paper
            .as_ref()
            .filter(|_| self.update_at.is_none())
            .ok_or_else(|| {
                io::Error::other(tr("Wait for the preview.", "Vent på forhåndsvisningen."))
            })?
            .prepare_pdf(profile)?;
        if !output.confirm() {
            return Ok(false);
        }
        if let Some(p) = &app.library.project {
            p.verify()?;
        }
        for e in self.options.entries(app) {
            if file_io::revision(&e.source.path)? != e.source.stamp {
                return Err(io::Error::other(tr_format!(
                    "{} changed. Refresh the folder first.",
                    "{} er endret. Oppdater mappen først.",
                    e.source.relative.display()
                )));
            }
        }
        file_io::write_checked(path, &output.bytes, expected.as_ref())?;
        app.notice = tr_format!("Exported {}", "Eksporterte {}", path.display());
        if let Err(e) = self.remember_heading(app) {
            app.notice.push_str(&tr_format!(
                " · Could not save overview headings · {e}",
                " · Kunne ikke lagre overskrifter for oversikten · {e}"
            ));
        }
        Ok(true)
    }
    pub fn show(&mut self, ctx: &Context, app: &mut Studio) -> (bool, bool) {
        let original_zoom = self.view.zoom;
        let mut zoom = original_zoom;
        let pages = self.paper.as_ref().map_or(0, Paper::page_count);
        let r = dialog::show(
            ctx,
            ("overview", tr("Project Overview", "Prosjektoversikt")),
            dialog::Size::Large,
            |ui| {
                ui.label(if pages == 0 {
                    tr("Preparing preview…", "Klargjør forhåndsvisning…").into()
                } else {
                    format!(
                        "{pages} {}",
                        if pages == 1 {
                            tr("page", "side")
                        } else {
                            tr("pages", "sider")
                        }
                    )
                });
                toolbar::zoom_controls(ui, &mut zoom, pages > 0);
            },
            0,
            |ui| {
                let h = (ui.clip_rect().bottom() - ui.cursor().top() - 3.).max(115.);
                let width = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(310., h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("overview-fields")
                                .max_height(h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let before = self.options.clone();
                                    dialog::body_frame().show(ui, |ui| {
                                        self.options.controls(ui, app, &mut self.coverage);
                                        self.format.show(ui);
                                    });
                                    if before != self.options {
                                        self.error.clear();
                                        self.update_at =
                                            Some(Instant::now() + Duration::from_millis(115));
                                    }
                                });
                        },
                    );
                    if self.paper.is_none() || self.update_at.is_some() {
                        let now = Instant::now();
                        let due = self.update_at.unwrap_or(now);
                        if now >= due {
                            self.update_at = None;
                            self.paper = Some(self.options.render(app));
                            self.view.clear();
                            ctx.request_repaint();
                        } else {
                            ctx.request_repaint_after(due - now);
                        }
                    }
                    egui::Frame::new()
                        .fill(chrome::workspace_color(ui.visuals().dark_mode))
                        .inner_margin(10)
                        .show(ui, |ui| {
                            let w = (width - 310. - ui.spacing().item_spacing.x - 20.).max(70.);
                            ui.allocate_ui_with_layout(
                                vec2(w, h - 20.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    if let Some(p) = &self.paper {
                                        self.view.show(ui, p, &mut self.sync, true, true);
                                    } else {
                                        ui.centered_and_justified(|ui| {
                                            ui.weak(tr(
                                                "Preparing preview…",
                                                "Klargjør forhåndsvisning…",
                                            ))
                                        });
                                    }
                                },
                            );
                        });
                });
                (
                    self.paper.is_some() && self.update_at.is_none(),
                    self.error.clone(),
                )
            },
            |ui, (ready, error)| {
                let save = ui
                    .add_enabled(ready, chrome::primary(tr("Export PDF", "Eksporter PDF")))
                    .clicked();
                let cancel = ui.button(tr("Cancel", "Avbryt")).clicked();
                if !error.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&error)
                                .color(chrome::color("error", ui.visuals().dark_mode)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(error);
                }
                (save, cancel)
            },
        );
        if zoom != original_zoom {
            self.view.zoom = zoom;
        }
        if r.inner.0
            && let Some(profile) = match self.format.resolve() {
                Ok(profile) => profile,
                Err(error) => {
                    self.error = error.to_string();
                    None
                }
            }
            && let Some(path) =
                native::save_panel(tr("Project overview.pdf", "Prosjektoversikt.pdf"), true)
        {
            match self.write_pdf(app, &path, profile) {
                Ok(true) => return (true, false),
                Ok(false) => {}
                Err(e) => self.error = e.to_string(),
            }
        }
        (false, r.should_close() || r.inner.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;
    use std::fs;
    fn open(folder: &Folder, ctx: &Context) -> Studio {
        let mut app = Studio::new(ctx, Some("unused.png".into()), VecDeque::new());
        app.root = Some(folder.0.clone());
        app.library = folder.scan();
        app.filter();
        app
    }

    #[test]
    fn overview_uses_project_defaults_and_respects_scope_and_file_changes() {
        let folder = Folder::new("Register ø");
        let first = folder.put("A æ.md", "# One");
        folder.put("B.md", "# Two");
        folder.put("C.md", "# Three");
        let mut p = project::Project::open(&folder.0).unwrap();
        p.values.name = "Report [x] | 9".into();
        p.values.company = "Binder".into();
        p.values.client = "Not shared".into();
        p.rules.style = Some(DocumentStyle::Technical);
        p.rules.landscape = Some(true);
        p.rules
            .categories
            .paths
            .extend(["North".into(), "North/A".into()]);
        p.rules
            .categories
            .documents
            .insert("A æ.md".into(), "North/A".into());
        p.save().unwrap();
        let mut app = open(&folder, &Context::default());
        app.marked.insert(0);
        app.visible = vec![0, 1];
        let mut editor = Editor::new(&app);
        let o = &mut editor.options;
        assert!(o.scope == Scope::Selected && o.landscape);
        assert_eq!(o.style, DocumentStyle::Technical);
        let index = o.directory(&app);
        assert!(index.summary.contains("Binder") && !index.summary.contains("Not shared"));
        assert_eq!(index.groups.len(), 1);
        assert_eq!(index.groups[0].name, "North  /  A");
        assert_eq!(index.groups[0].items[0].path, "A æ.md");
        o.scope = Scope::Visible;
        o.file = File::Title;
        assert_eq!(o.entries(&app).len(), 2);
        o.scope = Scope::All;
        assert_eq!(o.entries(&app).len(), 3);
        editor.paper = Some(o.render(&app));
        let pdf = folder.0.join("Øversikt 1.pdf");
        editor.write(&mut app, &pdf).unwrap();
        let original = fs::read(&pdf).unwrap();
        assert!(native::pdf_page_text(&original, 0).contains("One"));
        assert!(!native::pdf_page_text(&original, 0).contains("B.md"));
        fs::write(first, "External edit").unwrap();
        assert!(editor.write(&mut app, &pdf).is_err());
        assert_eq!(fs::read(&pdf).unwrap(), original);
        assert!(editor.write(&mut app, &folder.0.join("B.md")).is_err());
    }

    #[test]
    fn overview_remembers_only_edited_headings_after_export() {
        let folder = Folder::new("Overview headings");
        let file = folder.put("Å.md", "# Original");
        let pdf = folder.0.join("Liste.pdf");
        let ctx = Context::default();
        let mut app = open(&folder, &ctx);
        let mut editor = Editor::new(&app);
        editor.options.date = false;
        editor.paper = Some(editor.options.render(&app));
        editor.write(&mut app, &pdf).unwrap();
        assert!(!folder.0.join(project::FILE).exists());

        editor.options.label = "Register".into();
        editor.paper = Some(editor.options.render(&app));
        assert!(editor.write(&mut app, &file).is_err());
        assert!(!folder.0.join(project::FILE).exists());
        editor.write(&mut app, &pdf).unwrap();
        assert!(native::pdf_page_text(&fs::read(&pdf).unwrap(), 0).contains("REGISTER"));
        assert_eq!(Options::new(&app).label, "Register");
        app.library.entries[0].source.verify().unwrap();
        let mut p = project::Project::open(&folder.0).unwrap();
        assert!(p.rules.categories_only && p.rules.overview_title.is_empty());
        assert!(p.values == project::Values::default());
        p.values.name = "Oslo".into();
        p.rules.reading_order = vec!["Å.md".into()];
        p.save().unwrap();
        let mut app = open(&folder, &ctx);
        let mut editor = Editor::new(&app);
        assert_eq!(editor.options.title, "Oslo");
        assert_eq!(editor.options.label, "Register");
        assert!(editor.options.date);
        editor.options.title = "Handover".into();
        editor.paper = Some(editor.options.render(&app));
        editor.write(&mut app, &pdf).unwrap();
        let text = native::pdf_page_text(&fs::read(&pdf).unwrap(), 0);
        assert!(
            text.contains("Handover") && text.contains("REGISTER"),
            "{text}"
        );

        let mut p = project::Project::open(&folder.0).unwrap();
        assert_eq!(p.rules.reading_order, ["Å.md"]);
        assert_eq!(p.values.name, "Oslo");
        p.values.name = "Bergen".into();
        p.save().unwrap();
        let mut app = open(&folder, &ctx);
        let mut editor = Editor::new(&app);
        assert_eq!(editor.options.title, "Handover");
        editor.options.title.clear();
        editor.paper = Some(editor.options.render(&app));
        editor.write(&mut app, &pdf).unwrap();
        assert_eq!(Options::new(&app).title, "Bergen");
        assert_eq!(fs::read_to_string(file).unwrap(), "# Original");
    }

    #[test]
    fn legacy_headings_survive_equal_names_and_external_changes() {
        let folder = Folder::new("Overview legacy");
        folder.put("A.md", "# A");
        let mut p = project::Project::open(&folder.0).unwrap();
        p.values.name = "Harbour".into();
        p.rules.overview_title = p.values.name.clone();
        p.rules.overview_label = "Index".into();
        p.save().unwrap();
        let mut app = open(&folder, &Context::default());
        let mut editor = Editor::new(&app);
        assert_eq!(editor.options.label, "Index");
        let pdf = folder.0.join("Index.pdf");
        editor.paper = Some(editor.options.render(&app));
        editor.write(&mut app, &pdf).unwrap();
        p.verify().unwrap();
        p.values.name = "New name".into();
        p.rules.overview_label = "Other".into();
        p.save().unwrap();
        editor.options.label = "Changed".into();
        editor.paper = Some(editor.options.render(&app));
        assert!(editor.write(&mut app, &pdf).is_err());
        let app = open(&folder, &Context::default());
        let o = Options::new(&app);
        assert_eq!(o.title, "Harbour");
        assert_eq!(o.label, "Other");
    }

    #[test]
    fn overview_recovery_respects_newer_headings_and_single_file_exports() {
        let folder = Folder::new("Overview recovery");
        let file = folder.put("Plan.md", "# Plans");
        let ctx = Context::default();
        let mut app = open(&folder, &ctx);
        let pdf = folder.0.join("Plan.pdf");
        let mut draft = Options::new(&app);
        draft.label = "Earlier".into();
        let mut editor = Editor::restore(&app, draft.clone(), true);
        editor.paper = Some(editor.options.render(&app));
        assert!(!folder.0.join(project::FILE).exists());
        editor.write(&mut app, &pdf).unwrap();
        assert_eq!(Options::new(&app).label, "Earlier");

        draft.label = "Stale".into();
        let mut editor = Editor::restore(&app, draft, false);
        editor.options.title = "Updated".into();
        editor.paper = Some(editor.options.render(&app));
        editor.write(&mut app, &pdf).unwrap();
        assert_eq!(Options::new(&app).label, "Earlier");
        assert_eq!(Options::new(&app).title, "Updated");

        let saved = project::Project::open(&folder.0).unwrap();
        app.library = Library::scan(&file, |_| true).unwrap();
        app.root = Some(file);
        let mut editor = Editor::new(&app);
        assert_eq!(editor.options.title, "Plan");
        editor.options.title = "Just once".into();
        editor.paper = Some(editor.options.render(&app));
        editor.write(&mut app, &pdf).unwrap();
        saved.verify().unwrap();
    }

    #[test]
    fn overview_pages_in_every_style_and_orientation() {
        let folder = Folder::new("Overview series");
        let groups = ["Architecture", "Engineering", "Operations", "Quality"];
        for i in 0..100 {
            let group = groups[i / 25];
            let name = [
                "Equipment and facilities",
                "Emergency planning",
                "Inspection and maintenance",
                "Access to restricted areas",
                "Operator responsibilities",
            ][i % 5];
            folder.put(
                &format!("{group}/Procedure {i:03}.md"),
                &format!("# {name} QX{i:03}"),
            );
        }
        let mut app = open(&folder, &Context::default());
        for (i, e) in app.library.entries.iter_mut().enumerate() {
            e.fields.number = format!("PR-{i:03}");
            e.fields.revision = "A".into();
        }
        let mut opts = Options::new(&app);
        opts.title = "North Harbour".into();
        opts.fields[0] = true;
        opts.fields[1] = true;
        for style in DocumentStyle::ALL {
            for landscape in [false, true] {
                opts.style = style;
                opts.landscape = landscape;
                let paper = opts.render(&app);
                assert!(paper.page_count() > 1);
                assert_eq!(paper.dimensions().0 > paper.dimensions().1, landscape);
                let pdf = paper.pdf().unwrap();
                if let Some(root) = std::env::var_os("ARK_STUDIO_SAMPLES") {
                    let root = PathBuf::from(root).join("Overviews");
                    fs::create_dir_all(&root).unwrap();
                    fs::write(
                        root.join(format!(
                            "{}-{}.pdf",
                            style.label(),
                            if landscape { "landscape" } else { "portrait" }
                        )),
                        &pdf,
                    )
                    .unwrap();
                }
                let pages = (0..paper.page_count())
                    .map(|page| native::pdf_page_text(&pdf, page))
                    .collect::<Vec<_>>();
                for text in &pages {
                    assert!(text.contains("QX"), "{style:?}: {text}");
                    assert!(
                        groups.iter().any(|group| text.contains(group)),
                        "{style:?}: {text}"
                    );
                }
                let all = pages.join("").split_whitespace().collect::<String>();
                for i in 0..100 {
                    assert_eq!(
                        all.matches(&format!("QX{i:03}")).count(),
                        1,
                        "{style:?} {landscape} {i}"
                    );
                }
            }
        }
    }

    #[test]
    fn field_examples_counts_and_rendering_follow_the_included_files() {
        let folder = Folder::new("Field coverage");
        folder.put("01-short.md", "# A different title");
        folder.put("02-other.md", "# Other");
        let mut app = open(&folder, &Context::default());
        let p = &mut app.library.entries[0].fields;
        p.number = "01-short".into();
        p.revision = "Rev. 1.0".into();
        p.author = "Anna".into();
        p.owner = "Alice".into();
        p.tags = "Safety".into();
        p.revision_date = "2026-12-01".into();
        p.valid_from = "2027-01-05".into();
        p.review_date = "2027-10-01".into();
        p.approved_by = "Lee".into();
        p.approval_date = "2026-12-09".into();
        let mut o = Options::new(&app);
        let stats = Coverage::new(o.entries(&app));
        assert_eq!(stats.total, 2);
        assert_eq!(stats.counts, [1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1]);
        assert_eq!(stats.examples[0], "01-short");
        assert_eq!(stats.examples[6], "12/01/2026");
        for (i, label) in fields().iter().enumerate() {
            o.fields[i] = true;
            let index = o.directory(&app);
            let row = &index.groups[0].items[0];
            let other = &index.groups[0].items[1];
            assert_eq!(row.title, "A different title");
            assert_eq!(row.path, "01-short.md");
            assert!(!row.reference.contains("Rev. Rev."));
            if i == 0 {
                assert_eq!(row.reference, "Document no.  01-short");
            }
            assert!(
                format!("{} {}", row.reference, row.detail).contains(&stats.examples[i]),
                "{label}"
            );
            assert_eq!(other.reference, "");
            assert_eq!(other.detail.is_empty(), i != 2);
            let pdf = o.render(&app).pdf().unwrap();
            let text = native::pdf_page_text(&pdf, 0)
                .split_whitespace()
                .collect::<String>();
            assert!(
                text.contains(&stats.examples[i].replace(' ', "")),
                "{label} {text}"
            );
            o.fields[i] = false;
        }
        app.marked.insert(1);
        o.scope = Scope::Selected;
        let stats = Coverage::new(o.entries(&app));
        assert_eq!(stats.total, 1);
        assert_eq!(stats.counts, [0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(stats.examples[0].is_empty());
    }

    #[test]
    fn narrow_overview_keeps_controls_in_view() {
        let folder = Folder::new("Narrow");
        folder.put("File.md", "# Heading");
        for dark in [true, false] {
            let ctx = Context::default();
            let mut app = open(&folder, &ctx);
            ctx.set_visuals(if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
            app.panel = Some(Panel::Overview(Box::new(Editor::new(&app))));
            let mut output = egui::FullOutput::default();
            for _ in 0..6 {
                output = ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(690., 460.),
                        )),
                        ..Default::default()
                    },
                    |root| app.frame(root),
                );
            }
            for label in [
                "Documents",
                "Include",
                "Style",
                "Portrait",
                "Export PDF",
                "Cancel",
            ] {
                assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==label && s.clip_rect.contains_rect(egui::Rect::from_min_size(t.pos,t.galley.size())))),"{label}");
            }
        }
    }
}
