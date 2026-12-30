//! Windows menu, preferences and modeless tools.
use super::*;
use ark_desktop::native::Product;
pub use ark_desktop::native::next_open_file;
use eframe::egui::{self, Context, Key, Modifiers};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
};

fn prefs() -> serde_json::Map<String, serde_json::Value> {
    ark_desktop::preferences::load(&Product::Folio.directory()).unwrap_or_default()
}
pub fn preference(key: &str) -> isize {
    prefs()
        .get(key)
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0) as isize
}
pub fn preferred_paper() -> &'static str {
    let settings = prefs();
    crate::source::PAPERS
        .iter()
        .find(|p| {
            settings
                .get("FolioNewPaper")
                .and_then(serde_json::Value::as_str)
                == Some(p.name)
        })
        .map_or("A4", |p| p.name)
}
fn update(key: &str, value: serde_json::Value) {
    let mut local = prefs();
    let mut snapshot = ark_desktop::preferences::Snapshot::new(&local);
    local.insert(key.to_owned(), value);
    if let Err(e) = snapshot.save(&Product::Folio.directory().join("Settings.json"), &local) {
        ark_desktop::native::document_message(
            ark_desktop::locale::pick("Cannot save settings", "Kan ikke lagre innstillingene"),
            &e.to_string(),
        );
    }
}
pub fn store(key: &str, value: isize) {
    update(key, value.into());
}
pub fn store_paper(value: &str) {
    update("FolioNewPaper", value.into());
}
pub fn terminate_after_event(ctx: &Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}
pub fn choose_file(_: &[&str], _: &str) -> Option<PathBuf> {
    ark_desktop::native::open_panel(Product::Folio)
}
#[cfg(test)]
thread_local! {
    pub(crate) static CANCEL_EXPORT: Cell<bool> = const { Cell::new(false) };
}

pub fn save_panel_in(title: &str, kind: SaveKind, directory: Option<&Path>) -> Option<PathBuf> {
    // The export pointer tests explicitly cancel their next PDF dialog.
    #[cfg(test)]
    if matches!(kind, SaveKind::Pdf) && CANCEL_EXPORT.replace(false) {
        return None;
    }
    let (label, ext) = match kind {
        SaveKind::Pdf | SaveKind::Cover => ("PDF", "pdf"),
        SaveKind::Document => ("Linje Layout", "layout"),
        SaveKind::Image(ext) => (ark_desktop::locale::pick("Image", "Bilde"), ext),
        SaveKind::Report => (ark_desktop::locale::pick("Text", "Tekst"), "txt"),
    };
    let mut dialog = rfd::FileDialog::new()
        .add_filter(label, &[ext])
        .set_file_name(title);
    if matches!(kind, SaveKind::Cover) {
        dialog = dialog.set_title(ark_desktop::locale::pick(
            "Save PDF and Insert Cover",
            "Lagre PDF og sett inn forside",
        ));
    }
    if let Some(dir) = directory {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file()
}
pub fn confirmation(title: &str, message: &str, buttons: &[&str]) -> isize {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
    let [first, cancel, last] = buttons else {
        ark_desktop::native::document_message(title, message);
        return 0;
    };
    match MessageDialog::new()
        .set_title(title)
        .set_description(message)
        .set_buttons(MessageButtons::YesNoCancelCustom(
            (*first).into(),
            (*last).into(),
            (*cancel).into(),
        ))
        .show()
    {
        MessageDialogResult::Custom(s) if s == *first => 0,
        MessageDialogResult::Custom(s) if s == *last => 2,
        _ => 1,
    }
}

fn shortcuts() -> impl Iterator<Item = (Modifiers, Key, Action)> {
    use Action::*;
    let ctrl = Modifiers::CTRL;
    let shift = ctrl | Modifiers::SHIFT;
    std::iter::once((shift, Key::F, Format)).chain(
        ark_desktop::windows_shortcuts()
            .filter_map(|(m, k, action)| {
                use ark_desktop::Action as A;
                Some((
                    m,
                    k,
                    match action {
                        A::New => New,
                        A::Find => Find,
                        A::FindNext => FindNext,
                        A::FindPrevious => FindPrevious,
                        A::Save => Save,
                        A::SaveAs => SaveAs,
                        A::Open => Open,
                        A::Export => Export,
                        A::Close => Close,
                        A::Preferences => Settings,
                        A::FullScreen => FullScreen,
                        A::Markdown => Source,
                        A::Split => Split,
                        A::Help => Help,
                        _ => return None,
                    },
                ))
            })
            .chain([
                (ctrl, Key::Num3, Outline),
                (ctrl, Key::Num4, Errors),
                (ctrl, Key::Num5, Values),
                (shift, Key::H, Guides),
                (ctrl, Key::Num0, Fit),
                (ctrl, Key::Plus, Larger),
                (ctrl, Key::Minus, Smaller),
                (shift, Key::B, Add),
                (shift, Key::R, Row),
                (shift, Key::K, Columns),
                (shift, Key::L, Layers),
            ]),
    )
}
fn shortcut(a: Action) -> String {
    match a {
        Action::Undo => return "Ctrl+Z".into(),
        Action::Redo => return "Ctrl+Shift+Z".into(),
        Action::Cut => return "Ctrl+X".into(),
        Action::Copy => return "Ctrl+C".into(),
        Action::Paste => return "Ctrl+V".into(),
        Action::SelectAll => return "Ctrl+A".into(),
        _ => {}
    }
    shortcuts()
        .find(|s| s.2 == a)
        .map_or_else(String::new, |(m, k, _)| {
            format!(
                "{}{}{}",
                if m.ctrl { "Ctrl+" } else { "" },
                if m.shift { "Shift+" } else { "" },
                k.name()
            )
        })
}
pub fn actions(root: &mut egui::Ui, modal: bool) -> Vec<Action> {
    let ctx = &root.ctx().clone();
    use Action::*;
    let mut actions = vec![];
    if !modal {
        ctx.input_mut(|i| {
            for (m, k, a) in shortcuts() {
                if ark_desktop::desktop::consume_windows_key(i, m, k) {
                    actions.push(a);
                }
            }
        });
    }
    let groups: &[(&str, &[(&str, Action)])] = &[
        (
            "File",
            &[
                ("New", New),
                ("New from Corporate", Corporate),
                ("New from Editorial", Editorial),
                ("New from Minimal", Minimal),
                ("Open…", Open),
                ("Open Example", Example),
                ("Save", Save),
                ("Save As…", SaveAs),
                ("Export PDF…", Export),
                ("Export PDF/A-2b…", ExportArchive),
                ("Export PDF/X-4…", ExportPress),
                ("Export PNG…", ExportPng),
                ("Export JPEG…", ExportJpeg),
                ("Export WebP…", ExportWebp),
                ("Export SVG…", ExportSvg),
                ("Settings…", Settings),
                ("Close Window", Close),
            ],
        ),
        (
            "Edit",
            &[
                ("Undo", Undo),
                ("Redo", Redo),
                ("Cut", Cut),
                ("Copy", Copy),
                ("Paste", Paste),
                ("Select All", SelectAll),
                ("Find…", Find),
                ("Find Next", FindNext),
                ("Find Previous", FindPrevious),
                ("Typography…", Typography),
                ("Format Document", Format),
                ("Format Selection", FormatSelection),
            ],
        ),
        (
            "Insert",
            &[
                ("Document Defaults", Defaults),
                ("Text Box", Add),
                ("Shape…", Shape),
                ("Row of Boxes", Row),
                ("Layers", Layers),
                ("Two Columns", Columns),
                ("Image…", Image),
                ("Line", Divider),
            ],
        ),
        (
            "View",
            &[
                ("Source Only", Source),
                ("Split View", Split),
                ("Navigator", Outline),
                ("Document Errors", Errors),
                ("Styles & Values", Values),
                ("Box Guides", Guides),
                ("Zoom In", Larger),
                ("Zoom Out", Smaller),
                ("Fit Page", Fit),
                ("Full Screen", FullScreen),
            ],
        ),
        (
            "Help",
            &[
                ("Linje Layout User Guide", Help),
                ("Syntax Cheat Sheet", Syntax),
                ("About Linje Layout", About),
            ],
        ),
    ];
    egui::Panel::top("windows-menus").show(root, |ui| {
        ui.add_enabled_ui(!modal, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                for &(name, items) in groups {
                    ui.menu_button(label(name), |ui| {
                        for &(title, action) in items {
                            if ui
                                .add(
                                    egui::Button::new(label(title)).shortcut_text(shortcut(action)),
                                )
                                .clicked()
                            {
                                actions.push(action);
                                ui.close();
                            }
                        }
                    });
                }
            })
        });
    });
    actions
}

#[derive(Default)]
pub struct Menu {
    guide: Cell<Option<bool>>,
    typography: RefCell<Option<Typography>>,
}
struct Typography {
    title: String,
    fields: [String; 9],
    hints: [String; 9],
    status: String,
    error: bool,
    field_error: bool,
    typing: ark_desktop::dialog::PendingEdit,
    ready: bool,
    apply: bool,
}
pub fn menu(_: &Context) -> Option<Menu> {
    (!cfg!(test)).then(Menu::default)
}
impl Menu {
    pub fn shortcut(&self, a: Action) -> String {
        shortcut(a)
    }
    pub fn show_guide(&self) {
        self.guide.set(Some(false));
    }
    pub fn syntax(&self) {
        self.guide.set(Some(true));
    }
    pub fn open_type(&self, title: &str, fields: &[String; 9], hints: [String; 9]) {
        self.typography.replace(Some(Typography {
            title: title.into(),
            fields: fields.clone(),
            hints,
            status: String::new(),
            error: false,
            field_error: false,
            typing: Default::default(),
            ready: false,
            apply: false,
        }));
    }
    pub fn close_type(&self) {
        self.typography.replace(None);
    }
    pub fn type_input(&self) -> Option<([String; 9], bool)> {
        let mut panel = self.typography.borrow_mut();
        let form = panel.as_mut()?;
        Some((form.fields.clone(), std::mem::take(&mut form.apply)))
    }
    pub fn type_status(&self, sizes: [String; 9], error: &str, ready: bool, field_error: bool) {
        if let Some(form) = self.typography.borrow_mut().as_mut() {
            form.status = if error.is_empty() {
                sizes.join("  ")
            } else {
                error.into()
            };
            form.ready = ready;
            form.error = !error.is_empty();
            form.field_error = field_error;
        }
    }
    pub fn panels(&self, ctx: &Context) {
        use ark_desktop::dialog;
        if let Some(sheet) = self.guide.get() {
            let mut open = true;
            let (title, source) = if sheet {
                ("Syntax Cheat Sheet", guide(true))
            } else {
                ("Linje Layout User Guide", guide(false))
            };
            dialog::floating(ctx, label(title), dialog::Size::Large)
                .open(&mut open)
                .vscroll(true)
                .show(ctx, |ui| {
                    let text = reference_lines(source, true)
                        .map(|(_, line)| line)
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.add(egui::Label::new(text).selectable(true).wrap());
                });
            if !open {
                self.guide.set(None);
            }
        }
        let mut open = true;
        if let Some(form) = self.typography.borrow_mut().as_mut() {
            dialog::floating(ctx, &form.title, dialog::Size::Small)
                .open(&mut open)
                .show(ctx, |ui| {
                    let mut body = dialog::editor_body(ui);
                    let mut changed = false;
                    egui::ScrollArea::vertical().show(&mut body, |ui| {
                        for (i, name) in [
                            "Body size",
                            "Heading 1",
                            "Heading 2",
                            "Heading 3",
                            "Heading 4",
                            "Heading 5",
                            "Heading 6",
                            "Body font",
                            "Heading font",
                        ]
                        .iter()
                        .enumerate()
                        {
                            ui.horizontal(|ui| {
                                ui.label(label(name));
                                changed |= ui
                                    .add(
                                        egui::TextEdit::singleline(&mut form.fields[i])
                                            .hint_text(&form.hints[i]),
                                    )
                                    .changed();
                            });
                        }
                    });
                    let editing = form.typing.active(ctx, changed);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                form.ready && !changed,
                                ark_desktop::chrome::primary(label("Apply")),
                            )
                            .clicked()
                        {
                            form.apply = true;
                            ctx.request_repaint();
                        }
                        if form.field_error && editing || changed {
                            dialog::footer_status(
                                ui,
                                ark_desktop::locale::pick("Editing…", "Redigerer…"),
                                false,
                            );
                        } else {
                            dialog::footer_status(ui, &form.status, form.error);
                        }
                    });
                });
        }
        if !open {
            self.close_type();
        }
    }
}
#[cfg(test)]
pub mod pdfkit {
    pub use ark_desktop::native::pdf_page_text;
    pub fn page_count(pdf: &[u8]) -> usize {
        lopdf::Document::load_mem(pdf).unwrap().get_pages().len()
    }
    pub fn media_size(pdf: &[u8], page: usize) -> (f64, f64) {
        let doc = lopdf::Document::load_mem(pdf).unwrap();
        let dict = doc
            .get_dictionary(doc.get_pages()[&(page as u32 + 1)])
            .unwrap();
        let size = dict.get(b"MediaBox").unwrap().as_array().unwrap();
        (
            size[2].as_float().unwrap().into(),
            size[3].as_float().unwrap().into(),
        )
    }
}
