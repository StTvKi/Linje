//! Explicit per-window access. Only the GUI may apply a proposal, using the
//! application's usual history and recovery path. There is no remote Save.
mod channel;
use super::*;
use crate::{dialog, locale::pick as tr, native::Product};
use eframe::egui::{self, Context, Id, Ui};
use sha2::{Digest, Sha256};
use std::sync::Arc;

const READ: &str = "read_open_document";
const PROJECT: &str = "inspect_open_project";
const EDIT: &str = "propose_open_edit";

fn product(name: &str) -> Option<Product> {
    match name {
        "linje-writer" => Some(Product::Linje),
        "linje-solve" => Some(Product::Tall),
        "linje-layout" => Some(Product::Folio),
        "linje-binder" => Some(Product::Studio),
        _ => None,
    }
}
pub(super) fn tools(name: &str) -> Vec<Value> {
    let s = json!({"type":"string"});
    match product(name) {
        None => vec![],
        Some(Product::Studio) => vec![tool(
            PROJECT,
            "Inspect the selection in a Binder window shared through Settings. No changes or approvals.",
            json!({"folder":s}),
            &["folder"],
            true,
        )],
        Some(_) => vec![
            tool(
                READ,
                "Read the current editor text and selection (Unicode character offsets), including unsaved changes. Enable MCP sharing in Settings for this saved file first.",
                json!({"path":s}),
                &["path"],
                true,
            ),
            tool(
                EDIT,
                "Propose one unique replacement in an explicitly shared window. Requires live_revision. The user reviews it in the app. Never claim it was applied until read back.",
                json!({"path":s,"live_revision":s,"find":s,"replace":s}),
                &["path", "live_revision", "find", "replace"],
                false,
            ),
        ],
    }
}
fn endpoint(product: Product, path: &Path) -> io::Result<PathBuf> {
    let full = path.canonicalize()?;
    let id = Sha256::digest(full.as_os_str().as_encoded_bytes());
    Ok(product
        .directory()
        .join(".codex-live")
        .join(format!("{id:x}")))
}
pub(super) fn dispatch(
    server: &Server,
    root: &Path,
    name: &str,
    args: &Value,
) -> io::Result<Value> {
    if !matches!(name, READ | EDIT | PROJECT) {
        return (server.call)(root, name, args);
    }
    let product = product(server.name).ok_or_else(|| Error::other("Unknown application."))?;
    let path = if product == Product::Studio {
        folder(root, args["folder"].as_str().unwrap())?
    } else {
        let ext = match product {
            Product::Folio => &["layout", "folio", "md", "markdown", "txt"][..],
            Product::Tall => &["solve", "tall"],
            _ => crate::native::MARKDOWN_EXTENSIONS,
        };
        let path = resolve(root, args["path"].as_str().unwrap(), ext)?;
        file_io::open_regular(&path)?;
        path
    };
    let payload = json!({"method":name,"live_revision":args["live_revision"],"find":args["find"],"replace":args["replace"]});
    Ok(text(channel::request(
        &endpoint(product, &path)?,
        &payload,
    )?))
}

#[derive(Default)]
pub struct Live {
    connection: Option<(PathBuf, channel::Channel)>,
    proposal: Option<Value>,
    error: Option<String>,
}
fn revision(src: &str) -> String {
    format!("{:x}", Sha256::digest(src.as_bytes()))
}
fn proposed(data: &Value, source: &str) -> io::Result<String> {
    let find = data["find"].as_str().unwrap_or_default();
    let replace = data["replace"]
        .as_str()
        .ok_or_else(|| Error::other("Missing replacement."))?;
    if data["live_revision"] != revision(source) {
        return Err(file_io::changed());
    }
    if find.is_empty()
        || find == replace
        || find.len() + replace.len() > 32000
        || replace.contains('\0')
        || source.find(find).is_none()
        || source.find(find) != source.rfind(find)
    {
        return Err(Error::other(
            "Provide one unique excerpt and a different replacement, up to 32 KB combined.",
        ));
    }
    let next = source.replacen(find, replace, 1);
    if next.len() > MAX_SOURCE {
        return Err(Error::other("Document exceeds 4 MiB."));
    }
    Ok(next)
}
impl Live {
    pub fn settings(&mut self, ui: &mut Ui, product: Product, path: Option<&Path>) {
        let mut active = self.connection.is_some();
        let label = if product == Product::Studio {
            tr(
                "Share project selection via MCP",
                "Del prosjektvalget via MCP",
            )
        } else {
            tr(
                "Share open text and selection via MCP",
                "Del åpen tekst og markering via MCP",
            )
        };
        let response=ui.add_enabled(path.is_some(),egui::Checkbox::new(&mut active,label))
            .on_disabled_hover_text(tr("Save or open a file first.","Lagre eller åpne en fil først."))
            .on_hover_text(tr("This window only, including unsaved edits. Review any suggestion before applying it.","Bare dette vinduet, inkludert ulagrede endringer. Se gjennom hvert forslag før bruk."));
        if response.changed() {
            *self = Self::default();
            if active && let Some(path) = path {
                match endpoint(product, path).and_then(|p| channel::start(ui.ctx(), p)) {
                    Ok(c) => self.connection = Some((path.to_owned(), c)),
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        }
        if let Some(e) = &self.error {
            crate::dialog::report_error(ui, e);
        }
    }
    fn poll(
        &mut self,
        path: Option<&Path>,
        mut handle: impl FnMut(&Value, &mut Option<Value>) -> io::Result<Value>,
    ) {
        if let Some((bound, session)) = &self.connection {
            if Some(bound.as_path()) != path {
                *self = Self::default();
                return;
            }
            if let Ok(req) = session.incoming.try_recv() {
                let reply = handle(&req.data, &mut self.proposal)
                    .unwrap_or_else(|e| json!({"error":e.to_string()}));
                if req.reply.send(reply).is_err() && req.data["method"] == EDIT {
                    self.proposal = None;
                }
            }
        }
    }
    pub fn project(&mut self, path: Option<&Path>, details: impl Fn() -> Value) {
        self.poll(path, |_, _| Ok(details()));
    }
    pub fn editor(
        &mut self,
        ctx: &Context,
        path: Option<&Path>,
        id: Id,
        source: &str,
    ) -> Option<String> {
        self.poll(path, |data, pending| {
            if source.len() > MAX_SOURCE {
                return Err(Error::other("Document exceeds 4 MiB."));
            }
            if data["method"] == EDIT {
                if pending.is_some() {
                    return Err(Error::other("A proposal is already awaiting review."));
                }
                proposed(data, source)?;
                *pending = Some(data.clone());
                return Ok(json!({"pending": true, "applied": false}));
            }
            let selection = egui::text_edit::TextEditState::load(ctx, id)
                .and_then(|s| s.cursor.char_range())
                .map(|range| {
                    let [a, b] = range.sorted_cursors();
                    a.index.0..b.index.0
                });
            Ok(json!({
                "source":source, "live_revision":revision(source),
                "selection":selection, "pending":pending.is_some()
            }))
        });
        let p = self.proposal.as_ref()?;
        let mut apply = false;
        let mut dismiss = false;
        let valid = p["live_revision"] == revision(source);
        dialog::floating(
            ctx,
            tr("MCP suggestion", "Forslag via MCP"),
            dialog::Size::Small,
        )
        .collapsible(false)
        .show(ctx, |ui| {
            let ui = &mut dialog::bounded_content(ui);
            let mut body = dialog::editor_body(ui);
            egui::ScrollArea::vertical().show(&mut body, |ui| {
                for (title, key) in [
                    (tr("Current", "Nå"), "find"),
                    (tr("Suggested", "Forslag"), "replace"),
                ] {
                    ui.strong(title);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(p[key].as_str().unwrap_or_default()).monospace(),
                        )
                        .wrap(),
                    );
                    ui.separator();
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                apply = ui
                    .add_enabled(valid, egui::Button::new(tr("Apply edit", "Bruk endring")))
                    .clicked();
                dismiss = ui.button(tr("Dismiss", "Avvis")).clicked();
                let status = if valid {
                    tr("Review the suggested edit.", "Se gjennom forslaget.")
                } else {
                    tr(
                        "The text has changed. Request a new suggestion.",
                        "Teksten er endret. Be om et nytt forslag.",
                    )
                };
                dialog::footer_status(ui, status, !valid);
            });
        });
        if apply || dismiss {
            let p = self.proposal.take()?;
            if apply {
                return proposed(&p, source).ok();
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        thread,
        time::{Duration, Instant},
    };
    #[test]
    fn shared_window_serves_unsaved_text_without_writing_or_applying_suggestions() {
        let dir = std::env::temp_dir().join(format!("Linje ø live-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let endpoint = dir.join("session");
        let path = dir.join("Å.md");
        fs::write(&path, "Saved").unwrap();
        let ctx = Context::default();
        let mut live = Live {
            connection: Some((
                path.clone(),
                channel::start(&ctx, endpoint.clone()).unwrap(),
            )),
            ..Default::default()
        };
        let source = "Åpen tekst";
        let mut exercise = |data: Value| {
            let p = endpoint.clone();
            let client = thread::spawn(move || channel::request(&p, &data));
            let start = Instant::now();
            while !client.is_finished() {
                assert!(start.elapsed() < Duration::from_secs(6));
                let _ = crate::desktop::test_frame(&ctx, Default::default(), |root| {
                    let ctx = &root.ctx().clone();
                    assert!(
                        live.editor(ctx, Some(&path), Id::unique("source"), source)
                            .is_none()
                    );
                });
                thread::sleep(Duration::from_millis(10));
            }
            client.join().unwrap()
        };
        let read = exercise(json!({"method":READ})).unwrap();
        assert_eq!(read["source"], source);
        let mut proposal =
            json!({"method":EDIT,"live_revision":"old","find":"Åpen","replace":"Redigert"});
        assert!(exercise(proposal.clone()).is_err());
        proposal["live_revision"] = read["live_revision"].clone();
        assert!(exercise(proposal.clone()).unwrap()["pending"] == true);
        assert!(exercise(proposal.clone()).is_err());
        assert_eq!(proposed(&proposal, source).unwrap(), "Redigert tekst");
        assert!(proposed(&proposal, "Ny tekst").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "Saved");
        live.editor(&ctx, None, Id::unique("source"), source);
        assert!(live.proposal.is_none() && !endpoint.exists());
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
