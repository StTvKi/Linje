use super::*;
use std::{fmt::Write, time::Duration};

#[derive(Default)]
pub(super) struct Panel {
    pub open: bool,
    feedback: Option<(&'static str, f64)>,
}

fn count(n: usize) -> String {
    if ark_desktop::locale::bokmal() {
        return format!("{n} feil");
    }
    format!("{n} {}", if n == 1 { "error" } else { "errors" })
}

// Both the clipboard and text export use the same ordered diagnostics as the preview.
fn report(doc: &Document, issues: &[source::Issue]) -> String {
    let mut text = format!("{} — {}\n\n", doc.filename(), count(issues.len()));
    for issue in issues {
        writeln!(&mut text, "{issue}").unwrap();
    }
    text
}

fn write_report(doc: &Document, path: &Path, text: &str) -> io::Result<()> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
        || doc
            .path
            .iter()
            .chain(&doc.original)
            .any(|src| file_io::same_path(src, path))
    {
        return Err(io::Error::other(tr(
            "Choose a separate .txt file for the error report.",
            "Velg en egen .txt-fil for feilrapporten.",
        )));
    }
    let expected = file_io::destination(path)?;
    file_io::write_checked(path, text.as_bytes(), expected.as_ref())?;
    Ok(())
}

impl Panel {
    pub(super) fn toggle(&mut self, ui: &mut Ui, n: usize, menu: Option<&native::Menu>) {
        let label = RichText::new(count(n))
            .size(12.)
            .color(chrome::color("error", ui.visuals().dark_mode));
        if ui
            .add(egui::Button::new(label).selected(self.open))
            .on_hover_ui(|ui| {
                ui.label(tools::hint_with_shortcut(
                    menu,
                    Action::Errors,
                    tr(
                        "Show or hide all document errors",
                        "Vis eller skjul alle feil i dokumentet",
                    ),
                ));
            })
            .clicked()
        {
            self.open = !self.open;
        }
    }

    fn row(&mut self, ui: &mut Ui, issue: &source::Issue) -> bool {
        let mut jump = false;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button(tr("Copy", "Kopier"))
                    .on_hover_text(ark_desktop::tr_format!(
                        "Copy error on line {}",
                        "Kopier feil på linje {}",
                        issue.line
                    ))
                    .clicked()
                {
                    ui.ctx().copy_text(issue.to_string());
                    self.notify(ui.ctx(), tr("Error copied", "Feil kopiert"));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let ink = chrome::color("error", ui.visuals().dark_mode);
                    let line = egui::Label::new(
                        RichText::new(ark_desktop::tr_format!("Line {}", "Linje {}", issue.line))
                            .color(ink),
                    )
                    .sense(egui::Sense::click());
                    let number = ui.add_sized(vec2(72., 20.), line);
                    let message = ui.add(
                        egui::Label::new(&issue.message)
                            .wrap()
                            .sense(egui::Sense::click()),
                    );
                    jump = number
                        .union(message)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr("Go to this line", "Gå til denne linjen"))
                        .clicked();
                });
            });
        });
        jump
    }

    fn notify(&mut self, ctx: &Context, message: &'static str) {
        self.feedback = Some((message, ctx.input(|i| i.time) + 2.));
        ctx.request_repaint();
        ctx.request_repaint_after(Duration::from_secs(2));
    }
}

impl Editor {
    pub(super) fn show_errors(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        let issues = &self.paper.issues;
        let mut save = false;
        // Keep the tools accessible at the minimum window size.
        let available = root.available_rect_before_wrap().height();
        let max_height = (available * 0.44).min(available - 260.).max(100.);
        egui::Panel::bottom("document_errors")
            .resizable(true)
            .default_size(168_f32.min(max_height))
            .size_range(100. ..=max_height)
            .frame(chrome::bar_frame(ctx, 7))
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(tr("Document Errors", "Feil i dokumentet"));
                    if !issues.is_empty() {
                        let lines = issues.chunk_by(|a, b| a.line == b.line).count();
                        let unit = if lines == 1 {
                            tr("line", "linje")
                        } else {
                            tr("lines", "linjer")
                        };
                        ui.label(chrome::status_text(
                            ui,
                            ark_desktop::tr_format!(
                                "{} on {lines} {unit}",
                                "{} på {lines} {unit}",
                                count(issues.len())
                            ),
                        ));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(tr("Close", "Lukk")).clicked() {
                            self.errors.open = false;
                        }
                        ui.separator();
                        ui.add_enabled_ui(!issues.is_empty(), |ui| {
                            save = ui
                                .button(tr("Save Report…", "Lagre rapport…"))
                                .on_hover_text(tr(
                                    "Save a separate text file",
                                    "Lagre en egen tekstfil",
                                ))
                                .clicked();
                            if ui.button(tr("Copy All", "Kopier alt")).clicked() {
                                ctx.copy_text(report(&self.doc, issues));
                                self.errors
                                    .notify(ctx, tr("Report copied", "Rapport kopiert"));
                            }
                        });
                        if let Some((message, until)) = self.errors.feedback
                            && ctx.input(|i| i.time) < until
                        {
                            ui.label(chrome::status_text(ui, message));
                        }
                    });
                });
                ui.separator();
                if issues.is_empty() {
                    ui.label(tr(
                        "No errors in this document.",
                        "Ingen feil i dokumentet.",
                    ));
                    ui.allocate_space(ui.available_size());
                    return;
                }
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                ui.spacing_mut().item_spacing.y = 2.;
                ui.spacing_mut().interact_size.y = 20.;
                egui::ScrollArea::vertical()
                    .id_salt(("document_errors", self.generation))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for issue in issues {
                            if self.errors.row(ui, issue) {
                                self.pdf_only = false;
                                self.jump = Some(issue.line);
                            }
                        }
                    });
            });
        if save {
            self.begin_panel(ctx);
            if let Some(path) = native::save_panel_in(
                &ark_desktop::tr_format!("{} - Errors.txt", "{} - Feil.txt", self.doc.name()),
                native::SaveKind::Report,
                self.doc.path.as_deref().and_then(Path::parent),
            ) {
                match write_report(&self.doc, &path, &report(&self.doc, &self.paper.issues)) {
                    Ok(()) => self
                        .errors
                        .notify(ctx, tr("Report saved", "Rapport lagret")),
                    Err(e) => Self::report(Err(e)),
                }
            }
        }
    }
}

#[test]
fn report_preserves_multiple_messages_per_line_and_protects_source_files() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("folio-errors-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("Åpen.txt");
    fs::write(&path, "Original").unwrap();
    let mut doc = Document::read(path.clone()).unwrap();
    let issues = ["First", "Second"].map(|message| source::Issue {
        line: 5,
        message: message.into(),
    });
    let text = report(&doc, &issues);
    assert_eq!(
        text,
        "Åpen.txt — 2 errors\n\nLine 5 · First\nLine 5 · Second\n"
    );
    let target = dir.join("Report.txt");
    write_report(&doc, &target, &text).unwrap();
    assert_eq!(fs::read_to_string(target).unwrap(), text);
    assert!(write_report(&doc, &dir.join("Report.layout"), &text).is_err());
    assert!(write_report(&doc, &path, &text).is_err());
    doc.original = doc.path.take();
    assert!(write_report(&doc, &path, &text).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "Original");
    fs::remove_dir_all(dir).unwrap();
}
