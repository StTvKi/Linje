//! The status message and the bottom panel show the same ordered diagnostics.
//! Each editor owns its list and handles navigation in its own coordinate system.
use crate::{
    chrome,
    locale::{pick as tr, tr_format},
    native, toolbar,
};
use eframe::egui::{self, Align, Context, Layout, RichText, Ui, vec2};
use std::{fmt::Write, path::PathBuf, time::Duration};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Errors,
    Warnings,
    Preview,
}

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Errors => tr("Document Errors", "Feil i dokumentet"),
            Self::Warnings => tr("Document Warnings", "Dokumentadvarsler"),
            Self::Preview => tr("Preview Warnings", "Advarsler i forhåndsvisningen"),
        }
    }
    fn count(self, n: usize) -> String {
        let unit = match (self, n) {
            (Self::Errors, 1) => tr("error", "feil"),
            (Self::Errors, _) => tr("errors", "feil"),
            (_, 1) => tr("warning", "advarsel"),
            _ => tr("warnings", "advarsler"),
        };
        format!("{n} {unit}")
    }
}

#[derive(Clone, Copy)]
pub struct Row<'a> {
    pub line: Option<usize>,
    pub message: &'a str,
}

impl Row<'_> {
    fn location(self) -> String {
        match self.line {
            Some(line) => tr_format!("Line {line}", "Linje {line}"),
            None => tr("Page layout", "Sideoppsett").into(),
        }
    }

    fn text(self, kind: Kind) -> String {
        if kind == Kind::Preview {
            self.message.to_owned()
        } else {
            format!("{} · {}", self.location(), self.message)
        }
    }
    fn hint(self) -> &'static str {
        if self.line.is_some() {
            tr("Go to this line", "Gå til denne linjen")
        } else {
            tr("Go to page settings", "Gå til sideoppsettet")
        }
    }
}

pub fn report(title: &str, kind: Kind, rows: &[Row<'_>]) -> String {
    let mut text = format!("{title} — {}\n\n", kind.count(rows.len()));
    for row in rows {
        writeln!(&mut text, "{}", row.text(kind)).unwrap();
    }
    text
}

pub enum Action {
    Jump(usize),
    Save(String),
}

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    feedback: Option<(&'static str, f64)>,
    saving: Option<native::Dialog<bool>>,
}

impl Panel {
    pub fn notify(&mut self, ctx: &Context, message: &'static str) {
        self.feedback = Some((message, ctx.input(|i| i.time) + 2.));
        ctx.request_repaint();
        ctx.request_repaint_after(Duration::from_secs(2));
    }

    pub fn toggle(&mut self, ui: &mut Ui, kind: Kind, n: usize) -> egui::Response {
        let label = RichText::new(kind.count(n))
            .size(12.)
            .color(chrome::color("error", ui.visuals().dark_mode));
        let response = ui.add(egui::Button::new(label).selected(self.open));
        if response.clicked() {
            self.open = !self.open;
        }
        response
    }

    /// Called in a right-to-left status row after the regular counts.
    pub fn status(&mut self, ui: &mut Ui, kind: Kind, count: usize, first: Row<'_>) -> bool {
        let key = crate::platform::shortcut("⌘4", "Ctrl+4");
        self.toggle(ui, kind, count)
            .on_hover_text(format!("{}  {key}", kind.title()));
        self.first_message(ui, kind, first)
    }

    pub fn first_message(&mut self, ui: &mut Ui, kind: Kind, first: Row<'_>) -> bool {
        let clicked = ui
            .with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().button_padding.x = 0.;
                let text = first.text(kind);
                let ink = chrome::color("error", ui.visuals().dark_mode);
                let hint = if kind == Kind::Preview {
                    kind.title()
                } else {
                    first.hint()
                };
                ui.add(
                    egui::Button::new(RichText::new(&text).size(12.5).color(ink))
                        .truncate()
                        .frame_when_inactive(false),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("{text}\n{hint}"))
                .clicked()
            })
            .inner;
        if clicked && kind == Kind::Preview {
            self.open = !self.open;
        }
        clicked
    }

    fn row(&mut self, ui: &mut Ui, kind: Kind, row: Row<'_>) -> bool {
        let mut jump = false;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button(tr("Copy", "Kopier"))
                    .on_hover_ui(|ui| {
                        ui.label(row.text(kind));
                    })
                    .clicked()
                {
                    ui.ctx().copy_text(row.text(kind));
                    self.notify(
                        ui.ctx(),
                        if kind == Kind::Errors {
                            tr("Error copied", "Feil kopiert")
                        } else {
                            tr("Warning copied", "Advarsel kopiert")
                        },
                    );
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if kind == Kind::Preview {
                        if row.line.is_some() {
                            jump = ui
                                .link(row.message)
                                .on_hover_text(tr(
                                    "Open chapter in Linje Writer",
                                    "Åpne kapittel i Linje Writer",
                                ))
                                .clicked();
                        } else {
                            ui.add(egui::Label::new(row.message).wrap());
                        }
                        return;
                    }
                    let ink = chrome::color("error", ui.visuals().dark_mode);
                    let label = egui::Button::new(RichText::new(row.location()).color(ink))
                        .frame_when_inactive(false);
                    let location = ui.add_sized(
                        vec2(if row.line.is_some() { 72. } else { 100. }, 20.),
                        label,
                    );
                    let message = ui.add(
                        egui::Button::new(row.message)
                            .wrap()
                            .frame_when_inactive(false),
                    );
                    jump = location
                        .union(message)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(row.hint())
                        .clicked();
                });
            });
        });
        jump
    }

    /// None means that the source has changed and the current diagnostics
    /// are still being calculated. Never offer stale jumps or reports.
    pub fn show(
        &mut self,
        root: &mut Ui,
        kind: Kind,
        revision: impl std::hash::Hash + std::fmt::Debug,
        title: &str,
        current: Option<&[Row<'_>]>,
    ) -> Option<Action> {
        let ctx = &root.ctx().clone();
        if let Some(result) = self.saving.as_ref().and_then(native::Dialog::take_result) {
            self.saving = None;
            if result {
                self.notify(ctx, tr("Report saved", "Rapport lagret"));
            }
        }
        let rows = current.unwrap_or_default();
        let mut action = None;
        let available = root.available_rect_before_wrap().height();
        let max_height = (available * 0.44).min(available - 260.).max(100.);
        egui::Panel::bottom("document_errors")
            .resizable(true)
            .default_size(168_f32.min(max_height))
            .size_range(100. ..=max_height)
            .frame(toolbar::bar_frame(ctx, 7))
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(kind.title());
                    if !rows.is_empty() && ui.available_width() > 405. {
                        let count = kind.count(rows.len());
                        let summary = if rows.iter().all(|row| row.line.is_some()) {
                            let lines = rows.chunk_by(|a, b| a.line == b.line).count();
                            let unit = if lines == 1 {
                                tr("line", "linje")
                            } else {
                                tr("lines", "linjer")
                            };
                            tr_format!("{count} on {lines} {unit}", "{count} på {lines} {unit}")
                        } else {
                            count
                        };
                        ui.label(toolbar::status_text(ui, summary));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(tr("Close", "Lukk")).clicked() {
                            self.open = false;
                        }
                        ui.separator();
                        ui.add_enabled_ui(!rows.is_empty(), |ui| {
                            if ui
                                .add_enabled(
                                    self.saving.is_none(),
                                    egui::Button::new(tr("Save Report…", "Lagre rapport…")),
                                )
                                .on_hover_text(tr(
                                    "Save a separate text file",
                                    "Lagre en egen tekstfil",
                                ))
                                .clicked()
                            {
                                action = Some(Action::Save(report(title, kind, rows)));
                            }
                            if ui.button(tr("Copy All", "Kopier alt")).clicked() {
                                ctx.copy_text(report(title, kind, rows));
                                self.notify(ctx, tr("Report copied", "Rapport kopiert"));
                            }
                        });
                        if let Some((message, until)) = self.feedback
                            && ctx.input(|i| i.time) < until
                            && ui.available_width() > 110.
                        {
                            ui.label(toolbar::status_text(ui, message));
                        }
                    });
                });
                ui.separator();
                if rows.is_empty() {
                    if current.is_none() {
                        ui.spinner();
                    } else {
                        ui.label(match kind {
                            Kind::Errors => {
                                tr("No errors in this document.", "Ingen feil i dokumentet.")
                            }
                            Kind::Warnings => tr(
                                "No warnings in this document.",
                                "Ingen advarsler i dokumentet.",
                            ),
                            Kind::Preview => tr(
                                "No warnings in this preview.",
                                "Ingen advarsler i forhåndsvisningen.",
                            ),
                        });
                    }
                    ui.allocate_space(ui.available_size());
                    return;
                }
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                ui.spacing_mut().item_spacing.y = 2.;
                ui.spacing_mut().interact_size.y = 20.;
                egui::ScrollArea::vertical()
                    .id_salt(("document_errors", revision))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (index, row) in rows.iter().enumerate() {
                            if self.row(ui, kind, *row) {
                                action = Some(Action::Jump(index));
                            }
                        }
                    });
            });
        action
    }

    pub fn save(
        &mut self,
        ctx: &Context,
        kind: Kind,
        title: &str,
        directory: Option<PathBuf>,
        protected: Vec<PathBuf>,
        report: String,
    ) {
        let stem = std::path::Path::new(title)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let suffix = if kind == Kind::Errors {
            tr("Errors", "Feil")
        } else {
            tr("Warnings", "Advarsler")
        };
        let name = format!("{stem} - {suffix}.txt");
        self.saving = Some(native::Dialog::show(ctx, move || {
            let Some(path) = native::report_panel(&name, directory.as_deref()) else {
                return false;
            };
            if let Err(error) = save_report(path, &protected, report) {
                native::document_message(kind.title(), &error.to_string());
                return false;
            }
            true
        }));
    }
}

fn save_report(path: PathBuf, protected: &[PathBuf], text: String) -> std::io::Result<()> {
    native::export_to(
        native::SaveTarget::inspect(path)?,
        "txt",
        protected.iter().map(PathBuf::as_path),
        || Ok(text.into_bytes()),
    )
}

#[test]
fn warning_reports_keep_locations_and_protect_open_files() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("Linje advarsler {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let source = dir.join("Åpen.md");
    let alias = dir.join("Kopi.txt");
    fs::write(&source, "Original").unwrap();
    fs::hard_link(&source, &alias).unwrap();
    let rows = [
        Row {
            line: Some(31),
            message: "Missing footnote · [^ø]",
        },
        Row {
            line: None,
            message: "Header",
        },
    ];
    let text = report("Åpen.md", Kind::Warnings, &rows);
    assert_eq!(
        text,
        "Åpen.md — 2 warnings\n\nLine 31 · Missing footnote · [^ø]\nPage layout · Header\n"
    );
    let protected = [source.clone()];
    assert!(save_report(alias, &protected, text.clone()).is_err());
    assert!(save_report(dir.join("Report.md"), &protected, text.clone()).is_err());
    let path = dir.join("Report.txt");
    save_report(path.clone(), &protected, text.clone()).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), text);
    assert_eq!(fs::read_to_string(source).unwrap(), "Original");
    assert_eq!(
        report("Book", Kind::Preview, &rows[1..]),
        "Book — 1 warning\n\nHeader\n"
    );
    fs::remove_dir_all(dir).unwrap();
}
