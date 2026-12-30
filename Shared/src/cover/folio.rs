//! A response belongs to one open design form. Closing the form disconnects it.
use super::*;
use crate::{document::DocumentStyle, native::Product};
use eframe::egui;
use std::{
    io::BufRead,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
enum Reply {
    #[default]
    Waiting,
    Ready(PathBuf, String),
    Failed(String),
    Closed,
}
type Response = Arc<Mutex<Reply>>;

#[derive(Clone)]
struct Session {
    response: Response,
    initial: egui::Id,
    number: u32,
    last_pass: u64,
    automatic: bool,
}

fn linje_id() -> egui::Id {
    egui::Id::unique("linje-folio-cover")
}

pub fn linje_pending(ctx: &egui::Context) -> bool {
    ctx.data_mut(|data| data.get_temp::<Session>(linje_id()).is_some())
}

pub fn disconnect_linje(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<Session>(linje_id()));
}

fn receive(stream: impl Read) -> io::Result<Reply> {
    let mut line = String::new();
    if io::BufReader::new(stream.take(65536)).read_line(&mut line)? == 0 {
        return Ok(Reply::Closed);
    }
    let (path, token): (PathBuf, String) = serde_json::from_str(&line)?;
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        return Err(invalid());
    }
    Ok(Reply::Ready(path, token))
}

fn start(
    ctx: egui::Context,
    product: Product,
    layout: &PageLayout,
    owner: Option<&Path>,
    style: DocumentStyle,
) -> Response {
    let app = crate::companion::folio();
    let args = crate::companion::cover_arguments(product, layout, owner, style);
    let response = Response::default();
    if let Some(path) = &app
        && launch(path, &args, &ctx, &response).is_ok()
    {
        return response;
    }

    let reply = response.clone();
    let ask = move || {
        use crate::companion::{Choice, Task};
        if Arc::strong_count(&reply) == 1 {
            return;
        }
        let result = match Task::DesignCover.prompt(app.is_some()) {
            Choice::Cancel => Reply::Closed,
            Choice::Alternative => manual_cover(crate::native::cover_panel()),
            #[cfg(windows)]
            Choice::Located(path) => {
                if launch(&path, &args, &ctx, &reply).is_ok() {
                    return;
                }
                crate::native::document_message(
                    tr(
                        "Could not open Linje Layout",
                        "Kunne ikke åpne Linje Layout",
                    ),
                    tr(
                        "Check the installation or choose a one-page PDF.",
                        "Sjekk installasjonen eller velg en PDF med én side.",
                    ),
                );
                Reply::Closed
            }
        };
        *reply.lock().unwrap() = result;
        ctx.request_repaint();
    };
    #[cfg(target_os = "macos")]
    crate::native::after_event(ask);
    #[cfg(windows)]
    ask();
    response
}

// Bind the alternative to the same form and file revision as a Layout reply.
fn manual_cover(path: Option<PathBuf>) -> Reply {
    let Some(path) = path else {
        return Reply::Closed;
    };
    let inspect = || -> io::Result<Reply> {
        local(&path)?;
        let path = path.canonicalize()?;
        local(&path)?;
        if path.metadata()?.len() > LIMIT {
            return Err(invalid());
        }
        let stamp = file_io::revision(&path)?;
        Ok(Reply::Ready(path, stamp.token()))
    };
    inspect().unwrap_or_else(|error| Reply::Failed(error.to_string()))
}

fn launch(
    path: &Path,
    args: &[std::ffi::OsString; 5],
    ctx: &egui::Context,
    response: &Response,
) -> io::Result<()> {
    let mut child = Command::new(path)
        .arg("--design-cover")
        .args(args)
        .stdout(Stdio::piped())
        .stdin(Stdio::null())
        .spawn()?;
    let pipe = child.stdout.take().ok_or_else(invalid)?;
    let ctx = ctx.clone();
    let reply = response.clone();
    std::thread::Builder::new().spawn(move || {
        let mut received = receive(pipe).unwrap_or_else(|e| Reply::Failed(e.to_string()));
        if matches!(received, Reply::Closed) && !child.wait().is_ok_and(|s| s.success()) {
            received = Reply::Failed(
                tr(
                    "Linje Layout closed unexpectedly. Try again or choose a PDF.",
                    "Linje Layout ble uventet avsluttet. Prøv igjen eller velg en PDF.",
                )
                .into(),
            );
        }
        let focus = matches!(received, Reply::Ready(..));
        *reply.lock().unwrap() = received;
        if focus && Arc::strong_count(&reply) > 1 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        ctx.request_repaint();
        let _ = child.wait();
    })?;
    Ok(())
}

fn selected(
    path: &Path,
    token: &str,
    owner: Option<&Path>,
    layout: &PageLayout,
) -> io::Result<PdfCover> {
    if file_io::revision(path)?.token() != token {
        return Err(file_io::changed());
    }
    let cover = PdfCover::select(path, owner, layout)?;
    if file_io::revision(path)?.token() != token {
        return Err(file_io::changed());
    }
    Ok(cover)
}

/// Validate against the open title draft, including pages not inserted yet.
pub fn linje_return(
    ctx: &egui::Context,
    number: u32,
    title: &crate::document::TitlePage,
    owner: Option<&Path>,
    layout: &PageLayout,
) -> Option<io::Result<PdfCover>> {
    let session = ctx.data_mut(|d| d.get_temp::<Session>(linje_id()))?;
    let reply = session.response.lock().unwrap().clone();
    if matches!(reply, Reply::Waiting) {
        return None;
    }
    disconnect_linje(ctx);
    match reply {
        Reply::Ready(path, token) => {
            if number != session.number || session.initial != egui::Id::unique(title) {
                return Some(Err(io::Error::other(tr_format!(
                    "The title page changed while Linje Layout was open. Use Choose PDF to select {}.",
                    "Tittelsiden ble endret mens Linje Layout var åpen. Bruk Velg PDF for å hente {}.",
                    path.display()
                ))));
            }
            Some(selected(&path, &token, owner, layout))
        }
        Reply::Failed(message) => Some(Err(io::Error::other(message))),
        _ => None,
    }
}

// Binder can have several designs in progress. Never apply one silently
// to a reopened form, a different selection or a newly chosen cover.
#[derive(Clone, Default)]
struct StudioRequests(Vec<egui::Id>);

pub fn studio_notice(ctx: &egui::Context) -> Option<String> {
    let pass = ctx.cumulative_pass_nr();
    let mut notice = None;
    ctx.data_mut(|data| {
        let Some(mut requests) = data.remove_temp::<StudioRequests>(egui::Id::NULL) else { return };
        requests.0.retain(|&id| {
            let Some(session) = data.get_temp::<Session>(id) else { return false };
            if session.last_pass != pass {
                match &*session.response.lock().unwrap() {
                    Reply::Ready(path, _) => {
                        notice = Some(tr_format!(
                            "Linje Layout saved {}. Return to the original cover controls to insert it.",
                            "Linje Layout lagret {}. Gå tilbake til det opprinnelige forsidevalget for å sette den inn.",
                            path.display()
                        ));
                        return false;
                    }
                    Reply::Closed => {
                        data.remove::<Session>(id);
                        return false;
                    }
                    Reply::Failed(message) => {
                        notice = Some(message.clone());
                        data.remove::<Session>(id);
                        return false;
                    }
                    Reply::Waiting => {}
                }
            }
            true
        });
        if !requests.0.is_empty() { data.insert_temp(egui::Id::NULL, requests); }
    });
    if notice.is_some() {
        ctx.request_repaint();
    }
    notice
}

fn design_button(ui: &mut egui::Ui, product: Product) -> egui::Response {
    match product {
        Product::Linje => crate::page_layout::ActionIcon::External.button(
            ui,
            tr("Design in Linje Layout", "Lag i Linje Layout"),
            tr(
                "Open a matching cover in Linje Layout",
                "Åpne en tilpasset forside i Linje Layout",
            ),
        ),
        _ => ui.button(tr("Design in Linje Layout…", "Lag i Linje Layout…")),
    }
}

#[derive(Clone, Copy)]
pub enum Target {
    Linje(u32),
    Studio,
}

pub fn design(
    ui: &mut egui::Ui,
    target: Target,
    owner: Option<&Path>,
    layout: &PageLayout,
    style: DocumentStyle,
    scope: impl std::hash::Hash + std::fmt::Debug,
    current: impl std::hash::Hash + std::fmt::Debug,
) -> Option<PdfCover> {
    let (product, number) = match target {
        Target::Linje(n) => (Product::Linje, n),
        Target::Studio => (Product::Studio, 1),
    };
    let id = if product == Product::Linje {
        linje_id()
    } else {
        ui.make_persistent_id(("folio-design", owner, scope))
    };
    let pass = ui.ctx().cumulative_pass_nr();
    let mut request = ui.data_mut(|d| d.get_temp::<Session>(id));
    let mut link = None;
    if let Some(session) = request.as_mut() {
        session.automatic &=
            pass <= session.last_pass + 1 && session.initial == egui::Id::unique(&current);
        session.last_pass = pass;
        let reply = session.response.lock().unwrap().clone();
        let mut finished = false;
        match reply {
            Reply::Closed => finished = true,
            Reply::Ready(path, token) if product == Product::Studio => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if session.automatic
                    || ui
                        .button(tr_format!("Insert {name}", "Sett inn {name}"))
                        .on_hover_text(path.display().to_string())
                        .clicked()
                {
                    match selected(&path, &token, owner, layout) {
                        Ok(value) => {
                            link = Some(value);
                            finished = true;
                        }
                        Err(e) => *session.response.lock().unwrap() = Reply::Failed(e.to_string()),
                    }
                    ui.ctx().request_repaint();
                }
            }
            Reply::Failed(message) => {
                if product == Product::Linje
                    || ui
                        .stack()
                        .iter()
                        .any(|s| s.kind() == Some(egui::UiKind::Modal))
                {
                    crate::dialog::report_error(ui, &message);
                } else {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                }
            }
            _ => {
                ui.label(tr("Designing in Linje Layout", "Redigerer i Linje Layout"));
            }
        }
        if !finished {
            let label = tr("Dismiss", "Lukk");
            finished = if product == Product::Linje {
                ui.add(egui::Button::new(label).min_size(egui::vec2(ui.available_width(), 30.)))
            } else {
                ui.link(label)
            }
            .clicked();
        }
        if finished {
            request = None;
            ui.ctx().request_repaint();
        }
    } else if design_button(ui, product).clicked() {
        let response = start(ui.ctx().clone(), product, layout, owner, style);
        request = Some(Session {
            response,
            initial: egui::Id::unique(current),
            number,
            last_pass: pass,
            automatic: true,
        });
        if product == Product::Studio {
            ui.data_mut(|data| {
                data.get_temp_mut_or_default::<StudioRequests>(egui::Id::NULL)
                    .0
                    .push(id)
            });
        }
    }
    ui.data_mut(|d| {
        if let Some(s) = request {
            d.insert_temp(id, s);
        } else {
            d.remove::<Session>(id)
        }
    });
    link
}

#[test]
fn canceling_the_pdf_picker_releases_the_request_and_keeps_the_title() {
    let ctx = egui::Context::default();
    let title = TitlePage {
        title: "Ulagret tittel".into(),
        pdf: Some(PdfCover {
            path: "Første.pdf".into(),
            sha256: "saved".into(),
        }),
        enabled: true,
        ..Default::default()
    };

    ctx.data_mut(|data| {
        data.insert_temp(
            linje_id(),
            Session {
                response: Arc::new(Mutex::new(manual_cover(None))),
                initial: egui::Id::unique(&title),
                number: 2,
                last_pass: 0,
                automatic: true,
            },
        )
    });
    assert!(linje_pending(&ctx));
    assert!(linje_return(&ctx, 2, &title, None, &Default::default()).is_none());
    assert!(!linje_pending(&ctx));
}

#[test]
fn manual_fallback_rejects_a_replaced_pdf() {
    let path = std::env::temp_dir().join(format!("Linje manuell ø {}.pdf", std::process::id()));
    let stamp = file_io::write_checked(&path, b"initial", None).unwrap();
    let Reply::Ready(file, token) = manual_cover(Some(path.clone())) else {
        panic!()
    };
    assert_eq!(token, stamp.token());
    file_io::write_checked(&path, b"changed", Some(&stamp)).unwrap();
    assert!(selected(&file, &token, None, &Default::default()).is_err());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn replies_bind_to_one_absolute_pdf_revision() {
    let path =
        std::env::temp_dir().join(format!("Linje Layout retur ø {}.pdf", std::process::id()));
    let stamp = file_io::write_checked(&path, b"first", None).unwrap();
    let mut packet = vec![];
    crate::companion::send_cover(&mut packet, &path, &stamp).unwrap();
    let Reply::Ready(file, token) = receive(packet.as_slice()).unwrap() else {
        panic!()
    };
    assert_eq!(file, path);
    assert_eq!(token, stamp.token());
    file_io::write_checked(&path, b"other", Some(&stamp)).unwrap();
    assert!(selected(&file, &token, None, &Default::default()).is_err());
    std::fs::remove_file(path).unwrap();
    assert!(matches!(receive(&[][..]).unwrap(), Reply::Closed));
    assert!(receive(br#"["relative.pdf","a"]"#.as_slice()).is_err());
}

#[test]
fn linje_receives_once_and_checks_the_current_title_and_layout() {
    let ctx = egui::Context::default();
    let folder = std::env::temp_dir().canonicalize().unwrap();
    let path = folder.join(format!("Linje Layout Åpen {}.pdf", std::process::id()));
    let mut doc = Document::from_markdown("# Text");
    let blocks = crate::markdown::parse(&doc.text, None);
    let bytes = crate::paper::Paper::compose(&doc, &blocks, "Today", None, None)
        .pdf()
        .unwrap();
    let stamp = file_io::write_checked(&path, &bytes, None).unwrap();
    doc.settings.title_page.enabled = true;
    let initial = egui::Id::unique(&doc.settings.title_page);
    let request = |number| {
        ctx.data_mut(|data| {
            data.insert_temp(
                linje_id(),
                Session {
                    response: Arc::new(Mutex::new(Reply::Ready(path.clone(), stamp.token()))),
                    initial,
                    number,
                    last_pass: 0,
                    automatic: true,
                },
            )
        })
    };
    request(crate::document::TitlePage::FRONT);
    doc.path = Some(folder.join("Ny fil.md"));
    let receive = |number, doc: &Document| {
        linje_return(
            &ctx,
            number,
            doc.settings.title(number),
            doc.path.as_deref(),
            &doc.settings.layout,
        )
    };
    let cover = receive(0, &doc).unwrap().unwrap();
    assert_eq!(Path::new(&cover.path), path.file_name().unwrap());
    assert!(receive(0, &doc).is_none());
    request(0);
    doc.settings.title_page.title = "Changed".into();
    assert!(receive(0, &doc).unwrap().is_err());
    doc.settings.title_page.title.clear();
    request(0);
    doc.settings.layout.landscape = true;
    assert!(receive(0, &doc).unwrap().is_err());
    doc.settings.layout.landscape = false;
    doc.settings.title_mut(2).enabled = true;
    request(2);
    assert!(receive(2, &doc).unwrap().is_ok());
    request(2);
    assert!(receive(0, &doc).unwrap().is_err());
    request(2);
    disconnect_linje(&ctx);
    assert!(receive(2, &doc).is_none());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn studio_only_inserts_automatically_in_the_unchanged_open_form() {
    let path = std::env::temp_dir().join(format!("Binder Åpen {}.pdf", std::process::id()));
    let doc = Document::from_markdown("# Binder");
    let blocks = crate::markdown::parse(&doc.text, None);
    let bytes = crate::paper::Paper::compose(&doc, &blocks, "Today", None, None)
        .pdf()
        .unwrap();
    file_io::write_checked(&path, &bytes, None).unwrap();
    for (hide, changed) in [(false, false), (true, false), (false, true)] {
        let ctx = egui::Context::default();
        let response = Response::default();
        let mut received = None;
        let mut notice = None;
        let mut start = true;
        let mut frame = |visible, title| {
            let _ = crate::desktop::test_frame(&ctx, Default::default(), |root| {
                let ctx = &root.ctx().clone();
                if visible {
                    egui::CentralPanel::default().show(root, |ui| {
                        let id = ui.make_persistent_id(("folio-design", None::<&Path>, "test"));
                        if start {
                            start = false;
                            let session = Session {
                                response: response.clone(),
                                initial: egui::Id::unique(false),
                                number: 1,
                                last_pass: ctx.cumulative_pass_nr(),
                                automatic: true,
                            };
                            ui.data_mut(|data| {
                                data.insert_temp(id, session);
                                data.insert_temp(egui::Id::NULL, StudioRequests(vec![id]));
                            });
                        }
                        if let Some(pdf) = design(
                            ui,
                            Target::Studio,
                            None,
                            &doc.settings.layout,
                            doc.settings.style_id(),
                            "test",
                            title,
                        ) {
                            assert!(received.replace(pdf).is_none());
                        }
                    });
                }
                if let Some(message) = studio_notice(ctx) {
                    notice = Some(message);
                }
            });
        };
        frame(true, false);
        *response.lock().unwrap() = manual_cover(Some(path.clone()));
        frame(!hide, changed);
        frame(true, changed);
        assert_eq!(notice.is_some(), hide);
        assert_eq!(received.is_some(), !hide && !changed);
    }
    std::fs::remove_file(path).unwrap();
}
