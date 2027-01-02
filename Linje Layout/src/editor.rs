use ark_desktop::locale::pick as tr;
mod actions;
mod completion;
pub(crate) mod cover;
mod element;
mod errors;
mod export;
mod files;
mod pictures;
mod recovery;
mod scroll;
mod settings;
mod status;
mod structure;
mod tools;
mod typography;
mod values;
use crate::{
    EXAMPLE, chrome, file_io,
    native::{self, Action},
    paper::Paper,
    source,
};
use eframe::egui::{
    self, Align, Color32, Context, FontId, Layout, RichText, Stroke, StrokeKind, Ui,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use std::{
    io,
    path::{Path, PathBuf},
};

const SELECTED_FRAME: Color32 = Color32::from_rgb(27, 151, 202);

#[derive(Default)]
struct Document {
    recovered: bool,
    pending_property: bool,
    crlf: bool,
    original: Option<PathBuf>,
    path: Option<PathBuf>,
    revision: Option<file_io::Revision>,
    text: String,
    saved: String,
}
impl Document {
    fn example() -> Self {
        Self {
            text: EXAMPLE.into(),
            saved: EXAMPLE.into(),
            ..Self::default()
        }
    }
    fn name(&self) -> String {
        self.path.as_deref().map(crate::title).unwrap_or_else(|| {
            if self.saved == EXAMPLE {
                "Tour".into()
            } else {
                tr("Untitled", "Uten navn").into()
            }
        })
    }
    fn filename(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{}.layout", self.name()))
    }
    fn dirty(&self) -> bool {
        self.recovered || self.saved != self.text
    }
}

pub struct Editor {
    live: ark_desktop::mcp::live::Live,
    outline: Vec<structure::Entry>,
    sync: ark_desktop::preview::ScrollSync,
    outline_open: bool,
    navigator: structure::Navigator,
    values_open: bool,
    value_form: Option<values::Form>,
    value_catalog: std::cell::OnceCell<values::Catalog>,
    element: Option<element::Draft>,
    image_export: Option<export::ImageExport>,
    pictures: Option<pictures::Picker>,
    errors: errors::Panel,
    saves: ark_desktop::autosave::Autosave<recovery::Recovery>,
    watch: ark_desktop::desktop::FileWatch,
    started: bool,
    doc: Document,
    completion: Option<completion::Menu>,
    design: Option<cover::Design>,
    settings_open: bool,
    settings_focus: ark_desktop::writing::SettingsFocus,
    about: Option<ark_desktop::about::About>,
    menu: Option<native::Menu>,
    paper: Paper,
    texture: Option<egui::TextureHandle>,
    extra_pages: std::collections::HashMap<usize, egui::TextureHandle>,
    preview_width: Option<(usize, f64)>,
    zoom: chrome::Zoom,
    geometry: Option<ark_desktop::preview::PreviewGeometry>,
    recent: ark_desktop::recent::Recent,
    pdf_only: bool,
    tools_open: bool,
    split: bool,
    guides: bool,
    typography: Option<typography::Dialog>,
    column: usize,
    tool_hint: Option<String>,
    prefs: settings::Preferences,
    line: usize,
    find: ark_desktop::writing::Find,
    search_selection: Option<CCursorRange>,
    jump: Option<usize>,
    select_inserted: Option<usize>,
    generation: usize,
    path: Option<PathBuf>,
    screenshot: Option<PathBuf>,
    frame: u32,
    closing: bool,
    after_panel: bool,
    #[cfg(target_os = "macos")]
    window_fill: Option<Color32>,
    title: String,
}

impl Editor {
    pub fn new(ctx: &Context, path: Option<PathBuf>, screenshot: Option<PathBuf>) -> Self {
        #[cfg(target_os = "macos")]
        ctx.add_plugin(ark_desktop::window::WindowRepaint);
        ark_desktop::fonts::install_fonts(ctx);
        let prefs = if !cfg!(test) {
            settings::Preferences::load()
        } else {
            Default::default()
        };
        if !cfg!(test) {
            prefs.locale.install();
        }
        let menu = native::menu(ctx);
        prefs.apply_theme(ctx);
        let doc = prefs.new_document();
        Self {
            live: Default::default(),
            outline: structure::outline(&doc.text, None),
            sync: ark_desktop::preview::ScrollSync::new(prefs.sync_paused),
            outline_open: false,
            navigator: Default::default(),
            values_open: false,
            value_form: None,
            value_catalog: Default::default(),
            element: None,
            image_export: None,
            pictures: None,
            errors: Default::default(),
            saves: Default::default(),
            watch: Default::default(),
            started: false,
            completion: None,
            design: None,
            settings_open: false,
            settings_focus: Default::default(),
            about: None,
            menu,
            paper: Paper::layout(&doc.text),
            texture: None,
            extra_pages: Default::default(),
            preview_width: None,
            zoom: chrome::Zoom::default(),
            geometry: None,
            recent: ark_desktop::recent::Recent::new(
                (!cfg!(test) && screenshot.is_none())
                    .then(|| ark_desktop::native::Product::Folio.directory())
                    .as_deref(),
            ),
            pdf_only: false,
            tools_open: true,
            split: true,
            guides: false,
            typography: None,
            column: 0,
            tool_hint: None,
            prefs,
            line: 1,
            find: Default::default(),
            search_selection: None,
            jump: Some(doc.text.lines().count() + 1),
            doc,
            select_inserted: None,
            generation: 0,
            path,
            screenshot,
            frame: 0,
            closing: false,
            after_panel: false,
            #[cfg(target_os = "macos")]
            window_fill: None,
            title: String::new(),
        }
    }
    fn layout(&self, text: &str) -> Paper {
        self.layout_editing(text, None)
    }
    fn layout_editing(&self, text: &str, pending: Option<usize>) -> Paper {
        Paper::editing(
            text,
            self.doc.path.as_deref().or(self.doc.original.as_deref()),
            Some(&self.paper),
            pending,
        )
    }
    fn refresh(&mut self, ctx: &Context) {
        // Saving or refreshing images leaves the source line numbers intact.
        let form = self.value_form.take();
        self.install(ctx, self.layout(&self.doc.text));
        self.value_form = form;
    }
    fn confirm(&mut self, ctx: &Context) -> io::Result<bool> {
        self.confirm_with(ctx, native::confirmation)
    }
    fn confirm_with(
        &mut self,
        ctx: &Context,
        ask: impl FnOnce(&str, &str, &[&str]) -> isize,
    ) -> io::Result<bool> {
        if !self.doc.dirty() {
            return Ok(true);
        }
        self.saves.checkpoint(ctx, true, &self.doc);
        match ask(
            &ark_desktop::tr_format!(
                "Save changes to “{}”?",
                "Lagre endringer i «{}»?",
                self.doc.name()
            ),
            tr(
                "Unsaved edits will be lost if you discard them.",
                "Hvis du forkaster endringene, går alt som ikke er lagret tapt.",
            ),
            &[
                tr("Save", "Lagre"),
                tr("Cancel", "Avbryt"),
                tr("Discard", "Forkast"),
            ],
        ) {
            0 => self.save_document(false),
            2 => Ok(true),
            _ => Ok(false),
        }
    }
    fn replace(&mut self, ctx: &Context, doc: Document) {
        self.saves.saved();
        self.watch.reset();
        self.live = Default::default();
        self.pictures = None;
        self.element = None;
        self.image_export = None;
        self.navigator = Default::default();
        self.close_type();
        if doc.path.is_none() || doc.text.trim().is_empty() {
            self.pdf_only = false;
        }
        self.doc = doc;
        self.recent.remember(self.doc.path.as_deref());
        self.value_form = None;
        self.generation += 1;
        self.find = Default::default();
        self.search_selection = None;
        self.errors = Default::default();
        self.sync.reset_document();
        self.jump = Some(1);
        self.select_inserted = None;
        self.line = 1;
        self.column = 0;
        self.zoom = chrome::Zoom::default();
        self.geometry = None;
        self.refresh(ctx);
    }
    fn open(&mut self, ctx: &Context, path: PathBuf) -> io::Result<()> {
        if self.confirm(ctx)? {
            self.replace(ctx, Document::read(path)?)
        }
        Ok(())
    }
    fn insert(&mut self, ctx: &Context, action: Action) -> io::Result<()> {
        let mut next = self.doc.text.clone();
        let insertion = if action == Action::Add {
            group_insertion(&next, self.line)
        } else {
            None
        };
        let line = if let Some((end, widths, kind)) = insertion {
            let member = if kind == source::Kind::Layers {
                actions::NEW_LAYER
            } else {
                "  Box\n\n    New box"
            };
            // Edit the later offset first. Preserve the user's earlier width entries.
            let separator = if next[..end].ends_with("\n\n") {
                ""
            } else {
                "\n"
            };
            let line = next[..end].lines().count() + 1 + usize::from(!separator.is_empty());
            next.insert_str(end, &format!("{separator}{member}\n\n"));
            if let Some(pos) = widths {
                next.insert_str(pos, ", auto");
            }
            line
        } else {
            if !next.is_empty() {
                if !next.ends_with('\n') {
                    next.push('\n')
                }
                if !next.ends_with("\n\n") {
                    next.push('\n')
                }
            }
            let line = next.lines().count() + 1;
            let mut headers = source::structure::scan(&self.doc.text);
            let defaults = headers.any(|l| l.kind == source::Kind::Defaults);
            let body = match action {
                Action::Layers => "Layers\n  height: auto\n\n  Box\n    fill: navy\n    pad: 9\n\n    **Background**\n\n  Box\n    width: 35%\n    anchor: middle right\n    fill: gold\n    opacity: 80%\n    pad: 4\n    align: center\n\n    **Front**\n\nEnd Layers".into(),
                Action::Row => {
                    let inherits_pad = defaults && headers
                        .take_while(|l| l.kind == source::Kind::Property)
                        .filter_map(|l| l.raw.split_once(':'))
                        .any(|(key, _)| key.trim().eq_ignore_ascii_case("pad"));
                    let pad = if inherits_pad { "" } else { "  pad: 5\n" };
                    format!("Row\n{pad}\nBox\n  fill: mist\n\n**First**\n\nBox\n  fill: mint\n\n**Second**\n\nBox\n  fill: sand\n\n**Third**\n\nEnd Row")
                }
                Action::Divider => {
                    "Box\n  height: 0.5\n  width: auto\n  fill: black\n  line style: solid".into()
                }
                Action::Columns => {
                    "Box\n  columns: 2\n\nWrite one continuous story. Linje Layout balances the lines across both columns and keeps the reading order from left to right.".into()
                }
                _ if defaults => "Box\n\n## New box\nChange this text.".into(),
                _ => "Box\n  fill: mist\n  pad: 5\n\n## New box\nChange this text.".into(),
            };
            next.push_str(&source::structure::format_document(&body));
            if !matches!(action, Action::Row | Action::Layers) {
                next.push_str("\n\nEnd Box");
            }
            next.push('\n');
            line
        };
        let page = self.layout(&next);
        if !page
            .blocks
            .iter()
            .any(|b| b.group_line == line || b.frame.line == line)
        {
            let detail = page
                .issues
                .first()
                .map(ToString::to_string)
                .unwrap_or_else(|| {
                    tr(
                        "Check for an unclosed code block.",
                        "Se etter en kodeblokk som ikke er avsluttet.",
                    )
                    .into()
                });
            return Err(io::Error::other(ark_desktop::tr_format!(
                "Cannot insert here. {detail}",
                "Kan ikke sette inn her. {detail}"
            )));
        }
        // Select the thickness of a new line so typing adjusts it directly.
        let target = line + usize::from(action == Action::Divider);
        self.transaction(ctx, next, page, Some(target));
        self.select_inserted = Some(target);
        Ok(())
    }
    fn perform(&mut self, ctx: &Context, a: Action) -> io::Result<()> {
        use Action::*;
        if self.about.is_some() || self.settings_open {
            if a == Close {
                self.about = None;
                self.settings_open = false;
            }
            return Ok(());
        }
        // AppKit can dispatch native menu items while an egui editor is modal.
        // Keep editing in its focused field and leave the source untouched.
        if self.element.is_some() || self.image_export.is_some() || self.pictures.is_some() {
            match a {
                Close => {
                    self.element = None;
                    self.image_export = None;
                    self.pictures = None;
                }
                Cut | Copy | Paste | Undo | Redo | SelectAll
                    if ctx
                        .memory(|m| m.focused())
                        .and_then(|id| ctx.read_response(id))
                        .is_some_and(|r| r.layer_id.order == egui::Order::Foreground) =>
                {
                    native::dispatch_edit(ctx, a)
                }
                _ => {}
            }
            return Ok(());
        }
        if matches!(a, Export | ExportArchive | ExportPress | Open | SaveAs)
            || (a == Save && self.doc.path.is_none())
            || (matches!(a, Close | New | Example | Corporate | Editorial | Minimal)
                && self.doc.dirty())
        {
            self.begin_panel(ctx);
        }
        match a {
            Corporate | Editorial | Minimal => {
                if self.confirm(ctx)? {
                    let source = match a {
                        Corporate => include_str!("../templates/Corporate.layout"),
                        Editorial => include_str!("../templates/Editorial.layout"),
                        _ => include_str!("../templates/Minimal.layout"),
                    };
                    self.replace(
                        ctx,
                        Document {
                            text: source.into(),
                            saved: source.into(),
                            ..Default::default()
                        },
                    );
                }
            }
            New | Example => {
                if self.confirm(ctx)? {
                    if a == Example {
                        self.replace(ctx, Document::example());
                    } else {
                        self.replace(ctx, self.prefs.new_document());
                        self.jump = Some(self.doc.text.lines().count() + 1);
                    }
                }
            }
            Open => {
                if let Some(path) = native::choose_file(native::SOURCE_TYPES, tr("Open", "Åpne")) {
                    self.open(ctx, path)?
                }
            }
            Save | SaveAs => {
                if self.save_document(a == SaveAs)? {
                    self.refresh(ctx);
                }
            }
            ExportPng | ExportJpeg | ExportWebp | ExportSvg => {
                use crate::paper::ImageFormat;
                let format = match a {
                    ExportPng => ImageFormat::Png,
                    ExportJpeg => ImageFormat::Jpeg,
                    ExportWebp => ImageFormat::Webp,
                    _ => ImageFormat::Svg,
                };
                self.start_image_export(ctx, format)?;
            }
            Export | ExportArchive | ExportPress => {
                if self.paper.blocks.is_empty() && self.paper.pages == 1 {
                    return Err(io::Error::other(tr(
                        "Add content before exporting.",
                        "Legg til innhold før eksport.",
                    )));
                }
                if self.paper.has_images() && self.paper.pending.is_none() {
                    self.refresh(ctx);
                }
                use ark_desktop::pdf::Format;
                let format = match a {
                    ExportPress => Format::PdfX4,
                    ExportArchive => Format::PdfA2b,
                    _ => Format::Standard,
                };
                if let Some(profile) = format.resolve()? {
                    self.doc.export(&self.paper, profile)?;
                }
            }
            Close => {
                if self.confirm(ctx)? {
                    self.saves.saved();
                    self.closing = true;
                    native::terminate_after_event(ctx)
                }
            }
            Cut | Copy | Paste | Undo | Redo | SelectAll => {
                let query = egui::Id::unique(("source", self.generation)).with("find-query");
                if !(self.find.open && ctx.memory(|m| m.has_focus(query)))
                    && (!self.values_open
                        || !self
                            .value_form
                            .as_ref()
                            .is_some_and(|form| form.focused(ctx)))
                {
                    ctx.memory_mut(|m| {
                        m.request_focus(egui::Id::unique(("source", self.generation)))
                    });
                }
                native::dispatch_edit(ctx, a)
            }
            Find | FindNext | FindPrevious => {
                self.pdf_only = false;
                self.find.open = true;
                self.jump = None;
                self.completion = None;
                if a == Find || self.find.query.is_empty() {
                    self.find.focus = true;
                } else {
                    self.advance_search(a == FindPrevious);
                }
            }
            Outline => {
                self.outline_open = self.pdf_only || !self.outline_open;
                self.pdf_only = false;
                self.values_open = false;
            }
            Values => {
                self.values_open = self.pdf_only || !self.values_open;
                self.pdf_only = false;
                self.outline_open = false;
            }
            Errors => self.errors.open = !self.errors.open,
            FormatSelection => self.format_selection(ctx),
            Format => {
                let next = source::structure::format_document(&self.doc.text);
                let page = self.layout(&next);
                self.transaction(ctx, next, page, None);
            }
            Add | Row | Layers | Columns | Divider => self.insert(ctx, a)?,
            Image => self.open_pictures(ctx),
            Source | Split => {
                self.pdf_only = false;
                self.split = a == Split;
            }
            Guides => {
                self.split = true;
                self.guides = !self.guides;
            }
            About => {
                self.about = Some(ark_desktop::about::About::new(
                    ark_desktop::native::Product::Folio,
                    env!("CARGO_PKG_VERSION"),
                    env!("CARGO_PKG_DESCRIPTION"),
                ))
            }
            FullScreen => ark_desktop::window::toggle_full_screen(ctx),
            Settings => {
                self.settings_focus.pause(
                    ctx,
                    egui::Id::unique(("source", self.generation)),
                    self.generation as u64,
                );
                self.settings_open = true;
            }
            Defaults | Shape => self.open_element(a, None),
            Geometry | Appearance => {
                let owner = self.owner();
                self.open_element(a, self.explicit(owner).then_some(owner));
            }
            Typography => self.type_at_caret(),
            Syntax => {
                if let Some(menu) = &self.menu {
                    menu.syntax()
                }
            }
            Help => {
                if let Some(menu) = &self.menu {
                    menu.show_guide()
                }
            }
            Larger | Smaller | Fit => {
                self.split = true;
                self.zoom.step(if a == Larger {
                    1
                } else if a == Smaller {
                    -1
                } else {
                    0
                });
            }
        }
        Ok(())
    }
    fn report(result: io::Result<()>) {
        if let Err(e) = result {
            native::confirmation("Linje Layout", &e.to_string(), &["OK"]);
        }
    }
    fn close_find(&mut self, ctx: &Context) {
        self.find.open = false;
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("source", self.generation))));
    }
    fn advance_search(&mut self, previous: bool) {
        self.find
            .ensure_current(&self.doc.text, self.generation as u64);
        if let Some(hit) = self.find.next(previous) {
            self.jump = None;
            self.search_selection = Some(CCursorRange::two(
                CCursor::new(hit.chars.start),
                CCursor::new(hit.chars.end),
            ));
        }
    }
    fn workspace(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        self.toolbar(root);
        if self.find.open {
            use ark_desktop::toolbar::{Navigation, find_controls};
            let id = egui::Id::unique(("source", self.generation));
            egui::Panel::top("find")
                .frame(chrome::bar_frame(ctx, 6))
                .show(root, |ui| {
                    match find_controls(
                        ui,
                        &mut self.find,
                        id,
                        &self.doc.text,
                        self.generation as u64,
                        !self.settings_open && self.about.is_none(),
                    ) {
                        Some(Navigation::Done) => self.close_find(ctx),
                        Some(nav) => self.advance_search(nav == Navigation::Previous),
                        None => {}
                    }
                });
        }
        self.status(root);
        // Give tools their full height even when Find and Errors are open together.
        if self.tools_open && !self.pdf_only {
            self.tools(root);
        } else {
            self.tool_hint = None;
        }
        if self.errors.open {
            self.show_errors(root);
        }
        if self.pdf_only {
            ark_desktop::preview::full_page(root, |ui| self.preview(ui));
        } else {
            let sidebar = self.outline_open || self.values_open;
            if sidebar {
                self.show_sidebar(root);
            }
            if self.split {
                chrome::page_panel(root, sidebar, |ui| self.preview(ui));
            }
            egui::CentralPanel::default()
                .frame(ark_desktop::preview::source_frame(root, 14))
                .show(root, |ui| self.edit(ui));
        }
        self.show_pictures(ctx);
        self.show_element(ctx);
        self.show_image_export(ctx);
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.menu {
            menu.sync(
                self.split,
                self.guides,
                self.outline_open,
                self.errors.open,
                self.values_open,
            );
        }
        let title = format!(
            "{}{} — Linje Layout",
            if self.doc.dirty() { "• " } else { "" },
            self.doc.name()
        );
        if self.title != title {
            self.title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title))
        }
        self.show_type(ctx);
    }
    fn source_lines(&self) -> usize {
        // The outline omits the empty line at the end of the editor.
        self.outline.len() + usize::from(self.doc.text.is_empty() || self.doc.text.ends_with('\n'))
    }
    fn edit(&mut self, ui: &mut Ui) {
        let id = egui::Id::unique(("source", self.generation));
        if !self.settings_open {
            self.settings_focus
                .resume(ui.ctx(), id, self.generation as u64);
        }
        let inserted = self.select_inserted.take();
        let search = self.search_selection.take();
        let jump = self
            .jump
            .take()
            .map(|line| jump_range(&self.doc.text, line, inserted == Some(line)))
            .or(search)
            .map(|range| {
                self.completion = None;
                let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
                state.cursor.set_char_range(Some(range));
                state.store(ui.ctx(), id);
                if search.is_none() {
                    ui.memory_mut(|m| m.request_focus(id));
                }
                range.primary.index.0
            });
        let dismiss =
            self.paper.pending.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape));
        // A paste or Undo can restore a complete legacy story ending with a
        // word like "Pad". Only direct typing starts a provisional property.
        let typing = ui.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Text(_)
                        | egui::Event::Key {
                            key: egui::Key::Enter | egui::Key::Backspace | egui::Key::Delete,
                            pressed: true,
                            ..
                        }
                )
            })
        });
        completion::Menu::input(&mut self.completion, ui.ctx(), id, &self.doc.text);
        indent_structure(ui.ctx(), id, &self.doc.text);
        let font = chrome::theme(ui).source_font(self.prefs.editor_size as f32);
        let margin =
            chrome::text_margin(ui, &font, self.prefs.numbers.then(|| self.source_lines()));
        let target = self.sync.editor_target(ui, id);
        let scroll = egui::ScrollArea::vertical()
            .animated(false)
            .id_salt(id)
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, viewport| {
                let out = egui::TextEdit::multiline(&mut self.doc.text)
                    .id(id)
                    .lock_focus(true)
                    .font(font.clone())
                    .layouter(&mut |ui, src, width| {
                        structure::highlight(ui, src.as_str(), width, &font, self.paper.pending)
                    })
                    .frame(egui::Frame::NONE.inner_margin(margin))
                    .desired_width(f32::INFINITY)
                    .desired_rows(40)
                    .hint_text(tr(
                        "Write Markdown or choose a tool on the left.",
                        "Skriv Markdown eller velg et verktøy til venstre.",
                    ))
                    .show(ui);
                if self.find.open && !out.response.changed() {
                    ark_desktop::writing::highlight(
                        ui,
                        &out,
                        &self.find.matches,
                        self.find.current,
                    );
                }
                if self.prefs.numbers {
                    chrome::paint_line_numbers(ui, &out, font.size - 2.);
                }
                structure::guides(
                    ui,
                    &out,
                    &self.outline,
                    self.owner(),
                    &self.paper.issues,
                    &font,
                    self.prefs.indents,
                );
                if let Some(cursor) = out.state.cursor.char_range() {
                    let caret = cursor.primary.index.0;
                    if out.response.changed() {
                        self.completion = completion::Menu::suggest(&self.doc.text, caret, false);
                    }
                    let byte = self
                        .doc
                        .text
                        .char_indices()
                        .nth(caret)
                        .map_or(self.doc.text.len(), |(i, _)| i);
                    let before = &self.doc.text[..byte];
                    let line = 1 + before.matches('\n').count();
                    let column = before.rsplit('\n').next().unwrap().len();
                    if (line, column) != (self.line, self.column) {
                        (self.line, self.column) = (line, column);
                        ui.ctx().request_repaint();
                    }
                }
                // Clicking the popup temporarily takes focus from the text edit.
                // Keep its anchor at the stored caret until the click is delivered.
                if let Some(menu) = &mut self.completion {
                    let cursor_rect = out
                        .galley
                        .pos_from_cursor(CCursor::new(menu.caret))
                        .translate(out.galley_pos.to_vec2());
                    if out
                        .cursor_range
                        .is_some_and(|c| !c.is_empty() || c.primary.index.0 != menu.caret)
                        || !ui.clip_rect().intersects(cursor_rect)
                        || !menu.show(ui.ctx(), id, cursor_rect)
                    {
                        self.completion = None;
                    }
                }
                let handled = self.sync.editor_response(ui, &out, viewport, target, jump);
                if let Some(index) = jump {
                    let rect = out
                        .galley
                        .pos_from_cursor(CCursor::new(index))
                        .translate(out.galley_pos.to_vec2());
                    ui.scroll_to_rect(rect.expand(10.), None);
                }
                if out.response.changed() {
                    let pending = if typing {
                        completion::pending_property(&self.doc.text, self.line)
                    } else {
                        None
                    };
                    let page = self.layout_editing(&self.doc.text, pending);
                    self.install(ui.ctx(), page);
                } else if self
                    .paper
                    .pending
                    .is_some_and(|line| line != self.line || dismiss)
                {
                    self.refresh(ui.ctx());
                }
                (out, viewport.top(), handled)
            });
        self.sync.editor_scrolled(ui, &scroll);
    }
    fn preview(&mut self, ui: &mut Ui) {
        if self.paper.blocks.is_empty() && self.paper.issues.is_empty() && self.paper.pages == 1 {
            if let Some(path) = self.recent.show(
                ui,
                self.doc.path.is_none() && !self.doc.dirty() && self.design.is_none(),
            ) {
                Self::report(self.open(ui.ctx(), path));
            }
            return;
        }
        let mut command = None;
        let area = ui.available_size();
        let sheet = self.paper.sheet;
        self.zoom.update_fit(
            ((area.x - 14.) / sheet.width as f32)
                .min((area.y - 10.) / sheet.height as f32)
                .max(0.05),
        );
        let viewport = ui.available_rect_before_wrap();
        let pointer = if ui.rect_contains_pointer(viewport) && self.zoom.wheel(ui) {
            ui.input(|i| i.pointer.hover_pos().map(|p| p - viewport.min))
        } else {
            None
        };
        let scale = self.zoom.scale();
        let paper = vec2(sheet.width as f32, sheet.height as f32);
        let size = paper * scale;
        let pixels = (size.x * ui.ctx().pixels_per_point()).ceil().clamp(
            64.,
            (ui.ctx().input(|i| i.max_texture_side.min(4096)) as f32
                * (sheet.width / sheet.height).min(1.) as f32)
                .floor()
                .min(2600.),
        ) as usize;
        // Scale the existing texture during live resize. Render at the final
        // resolution once the size settles, keeping hit targets live throughout.
        let now = ui.input(|i| i.time);
        if self.preview_width.is_none_or(|(width, _)| width != pixels) {
            self.preview_width = Some((pixels, now));
        }
        let delay = 0.08 - (now - self.preview_width.unwrap().1);
        let resizing = delay > 0.;
        if resizing {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(delay));
        }
        let stride = size.y + 18.;
        let total = size + vec2(0., stride * (self.paper.pages - 1) as f32);
        let mut visible = Vec::new();
        let owner = self.owner();
        let active = Some(owner);
        let follow = self.preview_target(ui, stride, scale, area.y);
        let mut area_scroll = egui::ScrollArea::both()
            .id_salt(("preview", self.generation))
            .animated(false)
            .auto_shrink([false, false]);
        let geometry = ark_desktop::preview::PreviewGeometry::new(area, paper, self.zoom, 18.);
        if let Some(old) = self.geometry.replace(geometry)
            && old != geometry
        {
            let id = ui.make_persistent_id(egui::IdSalt::new(("preview", self.generation)));
            let offset = egui::scroll_area::State::load(ui.ctx(), id)
                .unwrap_or_default()
                .clamped_offset();
            area_scroll = area_scroll.scroll_offset(
                geometry
                    .reanchor(old, offset, pointer)
                    .max(egui::Vec2::ZERO),
            );
        }
        if let Some(offset) = follow {
            area_scroll = area_scroll.vertical_scroll_offset(offset);
        }
        let mut open_element = None;
        let mut clicked = None;
        let scroll = area_scroll.show_viewport(ui, |ui, viewport| {
            let (space, _) =
                ui.allocate_exact_size(area.max(total + vec2(6., 6.)), egui::Sense::hover());
            let origin = space.center() - total * 0.5;
            for number in 0..self.paper.pages {
                let page =
                    egui::Rect::from_min_size(origin + vec2(0., number as f32 * stride), size);
                if !ui.is_rect_visible(page) {
                    continue;
                }
                visible.push(number);
                let load = || {
                    ui.ctx().load_texture(
                        ark_desktop::tr_format!("Page {}", "Side {}", number + 1),
                        if number == 0 {
                            self.paper.preview(pixels)
                        } else {
                            self.paper.preview_page(number, pixels)
                        },
                        Default::default(),
                    )
                };
                let tex = if number == 0 {
                    if self
                        .texture
                        .as_ref()
                        .is_none_or(|t| !resizing && t.resolution()[0] != pixels)
                    {
                        self.texture = Some(load());
                    }
                    self.texture.as_ref().unwrap().id()
                } else {
                    let t = self.extra_pages.entry(number).or_insert_with(load);
                    if !resizing && t.resolution()[0] != pixels {
                        *t = load();
                    }
                    t.id()
                };
                let painter = ui.painter();
                painter.rect_filled(
                    page.translate(vec2(0., 2.)).expand(1.),
                    1,
                    Color32::from_black_alpha(28),
                );
                painter.image(
                    tex,
                    page,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                    Color32::WHITE,
                );
                // A group header selects every member. A box header or body
                // selects just that box, including after a click on the page.
                for block in self.paper.blocks.iter().filter(|b| b.page == number) {
                    let f = &block.frame;
                    let r = f.rect;
                    let rect = egui::Rect::from_min_size(
                        page.min + vec2(r.x as f32, r.y as f32) * scale,
                        vec2(r.w as f32, r.h as f32) * scale,
                    );
                    let divider = f.line_style.is_some();
                    // A half-millimetre line can be less than a screen pixel.
                    let target = if divider {
                        rect.expand2(vec2(0., (4. - rect.height() / 2.).max(0.)))
                    } else {
                        rect
                    };
                    let hit = ui
                        .interact(
                            target,
                            ui.scope_id().with((number, f.line)),
                            egui::Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    hit.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            ark_desktop::tr_format!(
                                "Edit {} on page {}, source line {}",
                                "Rediger {} på side {}, kildelinje {}",
                                if divider {
                                    tr("line", "linje")
                                } else {
                                    tr("box", "boks")
                                },
                                number + 1,
                                f.line
                            ),
                        )
                    });

                    let explicit = self.explicit(f.line);
                    if explicit {
                        hit.context_menu(|ui| {
                            if let Some(edit) = actions::menu(
                                ui,
                                (f.line != block.group_line)
                                    .then(|| self.outline[block.group_line - 1].kind),
                                divider,
                            ) {
                                command = Some((f.line, edit));
                            }
                        });
                    }
                    if hit.double_clicked() && explicit {
                        open_element = Some(f.line);
                    }
                    if hit.clicked() || hit.secondary_clicked() {
                        clicked = Some(f.line);
                    }
                    let bad = self
                        .paper
                        .issues
                        .iter()
                        .any(|e| e.line == f.line || e.line == block.group_line);
                    if bad
                        || self.guides
                        || hit.hovered()
                        || active == Some(f.line)
                        || active == Some(block.group_line)
                    {
                        let color = if bad {
                            Color32::from_rgb(205, 54, 59)
                        } else if hit.hovered()
                            || active == Some(f.line)
                            || active == Some(block.group_line)
                        {
                            SELECTED_FRAME
                        } else {
                            Color32::from_rgb(147, 174, 193)
                        };
                        let stroke = Stroke::new(if bad { 2.0_f32 } else { 1.0_f32 }, color);
                        if divider {
                            for x in [rect.left(), rect.right()] {
                                painter.vline(x, rect.top() - 4. ..=rect.bottom() + 4., stroke);
                            }
                        } else {
                            box_guides(painter, f, rect, scale, stroke, self.guides);
                        }
                    }
                    hit.on_hover_text(ark_desktop::tr_format!(
                        "Line {}  ·  {:.1} × {:.1} mm\nClick to edit{}",
                        "Linje {}  ·  {:.1} × {:.1} mm\nKlikk for å redigere{}",
                        f.line,
                        r.w / source::MM,
                        r.h / source::MM,
                        if divider {
                            tr(
                                " · Right-click for line settings",
                                " · Høyreklikk for linjevalg",
                            )
                        } else if explicit {
                            tr(
                                " · Right-click for box actions",
                                " · Høyreklikk for boksvalg",
                            )
                        } else {
                            ""
                        }
                    ));
                }
            }
            viewport.top()
        });
        if let Some(line) = open_element {
            self.visual_edit(line);
        }
        if let Some(line) = clicked {
            self.completion = None;
            self.sync.preview_clicked(self.source_start(line));
        } else {
            self.follow_preview_scroll(ui, &scroll, stride, scale);
        }
        self.extra_pages.retain(|n, _| visible.contains(n));
        if !visible.contains(&0) {
            self.texture = None;
        }
        if let Some((line, edit)) = command {
            Self::report(self.layout_edit(ui.ctx(), line, edit));
        }
    }
}

// Navigation targets a line. Insertion selects the first editable value or
// label, leaving the generated indentation and Markdown delimiters intact.
fn jump_range(text: &str, line: usize, inserted: bool) -> CCursorRange {
    let mut start = 0;
    for (i, entry) in source::structure::scan(text).enumerate() {
        if i + 1 >= line {
            if !inserted {
                break;
            }
            let target = match entry.kind {
                source::Kind::Property if i + 1 == line => {
                    entry.raw.split_once(':').map(|(_, v)| v.trim())
                }
                source::Kind::Markdown if !entry.raw.trim().is_empty() => {
                    Some(entry.raw.trim().trim_start_matches("## ").trim_matches('*'))
                }
                source::Kind::EndBox | source::Kind::EndRow | source::Kind::EndLayers => break,
                _ => None,
            };
            if let Some(value) = target {
                // A property can contain its own value in the key (e.g. $navy: navy).
                let offset = if entry.kind == source::Kind::Property {
                    entry.raw.trim_end().len() - value.len()
                } else {
                    entry.raw.find(value).unwrap()
                };
                let from = start + entry.raw[..offset].chars().count();
                return CCursorRange::two(
                    CCursor::new(from),
                    CCursor::new(from + value.chars().count()),
                );
            }
        }
        start += entry.raw.chars().count();
    }
    CCursorRange::one(CCursor::new(start))
}

/// Return byte offsets in the original document, respecting fenced Markdown.
fn group_insertion(text: &str, caret: usize) -> Option<(usize, Option<usize>, source::Kind)> {
    use source::Kind::*;
    let mut widths = None;
    let mut offset = 0;
    for (index, entry) in source::structure::scan(text).enumerate() {
        let line = index + 1;
        match entry.kind {
            Row | Layers => widths = None,
            Property
                if entry.group == Some(entry.owner)
                    && entry
                        .raw
                        .split_once(':')
                        .is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case("widths")) =>
            {
                widths = Some(offset + entry.raw.trim_end().len());
            }
            EndRow | EndLayers if entry.group.is_some_and(|s| (s..=line).contains(&caret)) => {
                return Some(if entry.kind == EndLayers {
                    (offset, None, Layers)
                } else {
                    (offset, widths, Row)
                });
            }
            _ => {}
        }
        offset += entry.raw.len();
    }
    None
}

// Leave selection, IME input, literal code and mid-line edits to TextEdit.
fn indent_structure(ctx: &Context, id: egui::Id, text: &str) {
    use source::{Kind::*, structure::scan};
    if !ctx.memory(|m| m.has_focus(id))
        || !ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Paste(_)
                        | egui::Event::Key {
                            key: egui::Key::Enter,
                            pressed: true,
                            ..
                        }
                )
            })
        })
    {
        return;
    }
    let Some(mut state) = TextEditState::load(ctx, id) else {
        return;
    };
    let Some(range) = state.cursor.char_range() else {
        return;
    };
    if range.primary.index.0 != range.secondary.index.0 {
        return;
    }
    let byte = text
        .char_indices()
        .nth(range.primary.index.0)
        .map_or(text.len(), |(i, _)| i);
    if byte != text.len() && !text[byte..].starts_with('\n') {
        return;
    }
    let prefix = &text[..byte];
    if prefix.is_empty() || prefix.ends_with('\n') {
        if scan(prefix).last().is_none_or(|l| {
            l.kind != Fenced && (l.group.is_none() || matches!(l.kind, EndRow | EndLayers))
        }) {
            ctx.input_mut(|i| {
                for e in &mut i.events {
                    if let egui::Event::Paste(s) = e
                        && scan(s)
                            .next()
                            .is_some_and(|l| matches!(l.kind, Row | Layers))
                        && scan(s).any(|l| matches!(l.kind, EndRow | EndLayers))
                        && source::parse(s).1.is_empty()
                    {
                        *s = source::structure::format_document(s);
                    }
                }
            });
        }
        return;
    }
    let Some(l) = scan(prefix).last() else { return };
    let mut replacement = None;
    let marker = l.raw.trim();
    let depth = if l.group.is_some()
        && l.kind != Fenced
        && l.raw.starts_with("  ")
        && !l.raw.starts_with("     ")
        && (!l.raw.starts_with("    ")
            || (l.owner > 0
                && prefix
                    .lines()
                    .nth(l.owner - 1)
                    .is_some_and(|v| v.starts_with("  "))))
        && (marker.eq_ignore_ascii_case("end box")
            || marker.eq_ignore_ascii_case("end row")
            || marker.eq_ignore_ascii_case("end layers")
            || scan(marker).next().is_some_and(|e| e.kind == Box))
    {
        let close =
            marker.eq_ignore_ascii_case("end row") || marker.eq_ignore_ascii_case("end layers");
        let want = format!("{}{marker}", if close { "" } else { "  " });
        if want != l.raw {
            replacement = Some(want);
        }
        if close {
            0
        } else if marker.eq_ignore_ascii_case("end box") {
            1
        } else {
            2
        }
    } else {
        match l.kind {
            Defaults | Style | Box | Row | Layers => l.depth + 1,
            Property => l.depth,
            Markdown
                if l.depth == 2
                    && l.owner > 0
                    && prefix
                        .lines()
                        .nth(l.owner - 1)
                        .is_some_and(|v| v.starts_with("  ")) =>
            {
                2
            }
            Markdown if l.depth == 1 && l.group.is_some() => 1,
            _ => return,
        }
    };
    let mut select = false;
    ctx.input_mut(|i|{
        if let Some(e)=i.events.iter_mut().find(|e|matches!(e,egui::Event::Key{key:egui::Key::Enter,pressed:true,modifiers,..} if modifiers.is_none())){
            select=replacement.is_some();
            *e=egui::Event::Text(format!("{}\n{}",replacement.unwrap_or_default(),"  ".repeat(depth)));
        }
    });
    if select {
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(range.primary.index.0 - l.raw.chars().count()),
            range.primary,
        )));
        state.store(ctx, id);
    }
}

fn box_guides(
    painter: &egui::Painter,
    f: &source::Frame,
    rect: egui::Rect,
    scale: f32,
    stroke: Stroke,
    columns: bool,
) {
    use egui::emath::Rot2;
    let shape = f.shape_rect();
    let bounds =
        egui::Rect::from_center_size(rect.center(), vec2(shape.w as f32, shape.h as f32) * scale);
    let turn = Rot2::from_angle(f.rotation.to_radians() as f32);
    let rotated = |point: egui::Pos2| rect.center() + turn * (point - rect.center());
    let mut points = Vec::new();
    match f.shape {
        source::Shape::Rectangle => {
            egui::epaint::tessellator::path::rounded_rectangle(
                &mut points,
                egui::epaint::RoundedRect::new(bounds, f.corner_radius() as f32 * scale),
            );
        }
        source::Shape::Circle | source::Shape::Ellipse => {
            points.extend((0..96).map(|i| {
                let angle = i as f32 * std::f32::consts::TAU / 96.;
                bounds.center() + bounds.size() * vec2(angle.cos(), angle.sin()) * 0.5
            }));
        }
        polygon => points.extend(
            polygon
                .vertices()
                .iter()
                .map(|&(x, y)| bounds.min + bounds.size() * vec2(x as f32, y as f32)),
        ),
    }
    painter.add(egui::Shape::closed_line(
        points.into_iter().map(rotated).collect(),
        stroke,
    ));
    if columns {
        let inset = f.insets();
        let area = f.rect.inset(&inset);
        let origin = rect.min + vec2(inset.left as f32, inset.top as f32) * scale;
        let center = origin + vec2(area.w as f32, area.h as f32) * (scale * 0.5);
        let text_turn = Rot2::from_angle(f.text_rotation.to_radians() as f32);
        for col in 0..f.columns {
            let x = col as f64 * (f.column_width() + f.gap);
            let inner = egui::Rect::from_min_size(
                origin + vec2(x as f32 * scale, 0.),
                vec2(f.column_width() as f32, area.h as f32) * scale,
            );
            let corners = [
                inner.left_top(),
                inner.right_top(),
                inner.right_bottom(),
                inner.left_bottom(),
            ];
            let points = corners
                .into_iter()
                .map(|p| rotated(center + text_turn * (p - center)))
                .collect();
            painter.add(egui::Shape::closed_line(
                points,
                Stroke::new(0.7_f32, stroke.color.gamma_multiply(0.65)),
            ));
        }
    }
}

fn cancel_pointer(ctx: &Context) {
    // stop_dragging clears the widget capture but leaves the button and
    // press origin intact. Forget both without manufacturing a click.
    ctx.stop_dragging();
    ctx.input_mut(|i| i.pointer = Default::default());
}

impl Editor {
    fn begin_panel(&mut self, ctx: &Context) {
        cancel_pointer(ctx);
        self.after_panel = true;
        ctx.request_repaint();
    }

    #[cfg(any(test, target_os = "macos"))]
    fn reconcile_pointer(
        &mut self,
        ctx: &Context,
        events: &mut Vec<egui::Event>,
        buttons_down: impl FnOnce() -> usize,
    ) {
        use egui::Event::{PointerButton, PointerMoved};

        // AppKit can take mouse-up while winit still has mouse-down queued.
        // Wait through empty repaints. Keep complete clicks and fresh drags.
        if self.after_panel
            && events
                .iter()
                .any(|e| matches!(e, PointerMoved(_) | PointerButton { .. }))
        {
            self.after_panel = false;
            let mut down = buttons_down();
            // Walk backwards so a queued release vouches for its press.
            for i in (0..events.len()).rev() {
                if let PointerButton {
                    button, pressed, ..
                } = events[i]
                {
                    let bit = 1 << button as usize;
                    if !pressed {
                        down |= bit;
                    } else if down & bit == 0 {
                        events.remove(i);
                    } else {
                        down &= !bit;
                    }
                }
            }
        } else if ctx.input(|i| i.pointer.any_down())
            && events
                .iter()
                .any(|e| matches!(e, PointerMoved(_) | egui::Event::WindowFocused(_)))
            && !events
                .iter()
                .any(|e| matches!(e, PointerButton { pressed: false, .. }))
            && buttons_down() == 0
        {
            // A release can also be lost outside a panel, e.g. on focus loss.
            cancel_pointer(ctx);
        }
    }
}

impl eframe::App for Editor {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if !self.closing {
            self.saves.checkpoint(&Context::default(), true, &self.doc);
        }
    }

    fn raw_input_hook(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        if self.screenshot.is_some() {
            input.events.clear();
            return;
        }
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.menu {
            menu.filter_shortcuts(&mut input.events);
        }
        #[cfg(target_os = "macos")]
        self.reconcile_pointer(ctx, &mut input.events, native::mouse_buttons_down);
        #[cfg(windows)]
        if input
            .events
            .iter()
            .any(|e| matches!(e, egui::Event::WindowFocused(false)))
        {
            cancel_pointer(ctx);
        }
    }

    fn ui(&mut self, root: &mut eframe::egui::Ui, _: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        if self.closing {
            return;
        }
        if !self.settings_open
            && self.pictures.is_none()
            && self.element.is_none()
            && self.image_export.is_none()
            && let Some(next) = self.live.editor(
                ctx,
                self.doc.path.as_deref(),
                egui::Id::unique(("source", self.generation)),
                &self.doc.text,
            )
        {
            let page = self.layout(&next);
            self.transaction(ctx, next, page, None);
        }
        if !self.started && self.screenshot.is_none() {
            self.started = true;
            Self::report(self.start_recovery(ctx));
        }
        self.watch
            .update(ctx, self.doc.path.as_deref(), self.doc.revision.as_ref());
        #[cfg(target_os = "macos")]
        {
            let fill = ctx.global_style().visuals.panel_fill;
            if self.window_fill != Some(fill) && native::configure_live_resize(fill) {
                self.window_fill = Some(fill);
            }
        }
        let modal = self.settings_open
            || self.about.is_some()
            || self.pictures.is_some()
            || self.element.is_some()
            || self.image_export.is_some();
        let actions = native::actions(root, modal);
        let requested = ctx.input(|i| i.viewport().close_requested());
        if requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let close = requested || actions.contains(&Action::Close);
        if close && modal {
            Self::report(self.perform(ctx, Action::Close));
            return;
        }
        if !close
            && !self.settings_open
            && let Some(path) = self
                .path
                .take()
                .or_else(native::next_open_file)
                .or_else(|| {
                    ctx.input(|i| {
                        i.raw
                            .dropped_files
                            .first()
                            .map(|file| file.path().to_owned())
                    })
                })
        {
            Self::report(self.open(ctx, path));
        }
        for action in actions {
            if action == Action::Close {
                break;
            }
            Self::report(self.perform(ctx, action));
        }
        Self::report(self.cover_bar(root));
        self.workspace(root);
        // Include text received with the close request. Ask once, before any
        // pending Auto Save can run or a second close can dismiss the prompt.
        if close {
            Self::report(self.perform(ctx, Action::Close));
            return;
        }
        if self.settings_open {
            self.show_settings(ctx);
        }
        #[cfg(windows)]
        if let Some(menu) = &self.menu {
            menu.panels(ctx);
        }
        if self.about.as_mut().is_some_and(|about| about.show(ctx)) {
            self.about = None;
        }
        // Save the latest buffer after input and preference changes in this frame.
        // The status bar reports failures without interrupting typing.
        if self.screenshot.is_none() {
            let _ = self.saves.tick(ctx, self.prefs.auto_save, &mut self.doc);
        }
        if let Some(path) = &self.screenshot
            && chrome::capture_window(ctx, path, &mut self.frame)
        {
            self.closing = true;
            native::terminate_after_event(ctx)
        }
    }
}

#[cfg(test)]
mod panels_tests;

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn shape_document() -> Document {
        let text = include_str!("../tests/fixtures/ShapeEdits.layout");
        Document {
            text: text.into(),
            saved: text.into(),
            ..Default::default()
        }
    }

    pub(super) fn frame(
        ctx: &Context,
        editor: &mut Editor,
        size: egui::Vec2,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ark_desktop::desktop::test_frame(
            ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |root| {
                editor.workspace(root);
                if editor.settings_open {
                    editor.show_settings(root.ctx());
                }
            },
        )
    }

    #[test]
    fn keyboard_rows_outdent_markers_and_only_format_safe_pastes() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        let size = vec2(800., 600.);
        e.replace(&ctx, Document::default());
        frame(&ctx, &mut e, size, vec![]);
        for input in [
            "Row",
            "Box",
            "fill: mint",
            "",
            "First",
            "End Box",
            "Box",
            "Second",
            "End Row",
        ] {
            if !input.is_empty() {
                frame(&ctx, &mut e, size, vec![egui::Event::Text(input.into())]);
            }
            frame(&ctx, &mut e, size, vec![press(egui::Key::Enter)]);
        }
        assert!(e.doc.text.starts_with("Row\n  Box\n    fill: mint"));
        assert!(
            e.doc
                .text
                .ends_with("    First\n  End Box\n  Box\n    Second\nEnd Row\n"),
            "{:?}",
            e.doc.text
        );
        assert!(e.paper.issues.is_empty());
        let row = "Row\nBox\nAgain\nEnd Row\n";
        frame(&ctx, &mut e, size, vec![egui::Event::Paste(row.into())]);
        assert!(e.doc.text.ends_with("Row\n  Box\n    Again\nEnd Row\n"));
        frame(&ctx, &mut e, size, vec![egui::Event::Text("~~~\n".into())]);
        frame(&ctx, &mut e, size, vec![egui::Event::Paste(row.into())]);
        assert!(e.doc.text.ends_with(row));
    }

    #[test]
    fn only_visible_flow_pages_have_textures_and_outline_is_available() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        let size = vec2(960., 690.);
        let src = format!(
            "Defaults\n  mode: flow\n\nBox\n{}",
            "A story is here.\n\n".repeat(450)
        );
        e.replace(
            &ctx,
            Document {
                text: src,
                ..Default::default()
            },
        );
        e.zoom = chrome::Zoom::Fixed(0.42);
        e.perform(&ctx, Action::Outline).unwrap();
        for _ in 0..3 {
            frame(&ctx, &mut e, size, vec![]);
        }
        let out = frame(&ctx, &mut e, size, vec![]);
        assert!(e.paper.pages > 8);
        assert!(e.texture.is_some());
        assert!(e.extra_pages.contains_key(&1));
        assert!(!e.extra_pages.contains_key(&2));
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Navigator"))
        );
    }

    #[test]
    fn live_editing_in_a_narrow_window() {
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        editor.replace(&ctx, Document::default());
        let size = vec2(730., 490.);
        frame(&ctx, &mut editor, size, vec![]);
        frame(
            &ctx,
            &mut editor,
            size,
            vec![egui::Event::Text(
                "Box\n  at: 10, 10\n  size: 45, 5\n\n# Big".into(),
            )],
        );
        assert!(editor.doc.dirty());
        assert_eq!(editor.paper.issues.len(), 1);
        assert!(editor.paper.pdf("draft").is_err());
        frame(&ctx, &mut editor, size, vec![]);
        assert!(editor.texture.is_some());
        editor.replace(&ctx, Document::default());
        editor.insert(&ctx, Action::Add).unwrap();
        editor.insert(&ctx, Action::Add).unwrap();
        editor.insert(&ctx, Action::Columns).unwrap();
        assert_eq!(editor.paper.blocks.len(), 3);
        assert!(editor.paper.issues.is_empty(), "{:?}", editor.paper.issues);
        editor.guides = true;
        frame(&ctx, &mut editor, size, vec![]);
        assert!(editor.paper.pdf("New").is_ok());
    }

    #[test]
    fn startup_is_blank_and_open_example_loads_a_fresh_untitled_copy() {
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        frame(&ctx, &mut editor, vec2(960., 720.), vec![]);
        let blank = editor.prefs.new_document().text;
        assert_eq!(editor.doc.text, blank);
        assert!(blank.contains("body: Georgia"));
        assert!(editor.doc.path.is_none() && !editor.doc.dirty());
        assert_eq!(editor.paper.pages, 1);
        assert!(editor.paper.blocks.is_empty());
        assert_eq!(editor.line, blank.lines().count() + 1);
        for action in [Action::Example, Action::New, Action::Example] {
            editor.perform(&ctx, action).unwrap();
            assert!(editor.doc.path.is_none() && !editor.doc.dirty());
            if action == Action::New {
                assert_eq!(editor.doc.text, blank);
            } else {
                assert_eq!(editor.doc.text, EXAMPLE);
                assert_eq!(editor.doc.name(), "Tour");
                assert!(editor.paper.issues.is_empty());
            }
        }
    }

    #[test]
    fn tour_has_room_for_a_first_edit_without_manual_placement() {
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        editor.perform(&ctx, Action::Example).unwrap();
        let count = editor.paper.blocks.len();
        editor.perform(&ctx, Action::Add).unwrap();
        assert_eq!(editor.paper.blocks.len(), count + 1);
        assert!(editor.doc.dirty());
        assert!(editor.doc.path.is_none());
        assert!(
            editor.paper.pdf("Edited tour").is_ok(),
            "{:?}",
            editor.paper.issues
        );
    }

    #[test]
    fn preview_click_moves_to_the_box_header() {
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        editor.perform(&ctx, Action::Example).unwrap();
        let size = vec2(1180., 820.);
        frame(&ctx, &mut editor, size, vec![]);
        let out = frame(&ctx, &mut editor, size, vec![]);
        let page = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Mesh(m) if m.texture_id == editor.texture.as_ref().unwrap().id() => {
                    Some(m.calc_bounds())
                }
                _ => None,
            })
            .unwrap();
        assert!(page.height() > 600. && page.left() > 400.);
        // The tour changes with each release. Test the actual hit targets,
        // independent of which boxes happen to be near the top of the page.
        let targets: Vec<_> = editor
            .paper
            .blocks
            .iter()
            .map(|block| {
                let r = block.frame.rect;
                let fraction = vec2(
                    ((r.x + r.w * 0.5) / source::Page::default().width) as f32,
                    ((r.y + r.h * 0.5) / source::Page::default().height) as f32,
                );
                (page.min + page.size() * fraction, block.frame.line)
            })
            .collect();
        assert!(!targets.is_empty());
        for (pos, line) in targets {
            for pressed in [true, false] {
                frame(
                    &ctx,
                    &mut editor,
                    size,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            frame(&ctx, &mut editor, size, vec![]);
            assert_eq!(editor.line, line);
        }
    }
    #[test]
    fn insert_uses_existing_defaults_and_does_not_duplicate_them() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(&ctx, Document::default());
        e.doc.text = "Defaults\n  fill: navy\n\n".into();
        e.refresh(&ctx);
        e.perform(&ctx, Action::Defaults).unwrap();
        assert!(e.element.take().is_some());
        e.insert(&ctx, Action::Add).unwrap();
        e.insert(&ctx, Action::Columns).unwrap();
        assert_eq!(e.doc.text.matches("End Box").count(), 2);
        assert!(e.doc.text.ends_with("End Box\n"));
        assert_eq!(e.doc.text.matches("Defaults").count(), 1);
        assert_eq!(e.doc.text.matches("fill:").count(), 1);
        assert_eq!(e.paper.blocks[0].frame.fill, Some(source::NAVY));
        assert_eq!(e.paper.blocks[1].frame.columns, 2);
        assert!(e.paper.issues.is_empty());
    }

    #[test]
    fn return_indents_properties_and_exits_on_a_blank_line() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(&ctx, Document::default());
        let size = vec2(850., 560.);
        frame(&ctx, &mut e, size, vec![]);
        for key in ["Box", "", "font: 12", "", "", "Hello"] {
            let event = if key.is_empty() {
                egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }
            } else {
                egui::Event::Text(key.into())
            };
            frame(&ctx, &mut e, size, vec![event]);
            frame(&ctx, &mut e, size, vec![]);
        }
        assert_eq!(e.doc.text, "Box\n  font: 12\n  \nHello");
        assert_eq!(e.paper.blocks[0].frame.sizes.body, 12.);
    }

    #[test]
    fn theme_switch_keeps_document_and_print_colors() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.perform(&ctx, Action::Example).unwrap();
        let size = vec2(940., 700.);
        e.perform(&ctx, Action::Settings).unwrap();

        let paper = e.paper.preview(300);
        for theme in [egui::ThemePreference::Dark, egui::ThemePreference::Light] {
            ctx.set_theme(theme);
            frame(&ctx, &mut e, size, vec![]);
            let dark = theme == egui::ThemePreference::Dark;
            assert_eq!(
                ctx.global_style().visuals.panel_fill,
                ark_desktop::chrome::color("panel", dark)
            );
            assert_eq!(ctx.global_style().visuals.dark_mode, dark);
        }
        assert_eq!(paper.pixels(), e.paper.preview(300).pixels());
        assert!(!e.doc.dirty());
    }

    #[test]
    fn inserting_a_row_and_another_member_updates_the_preview() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(&ctx, Document::default());
        e.perform(&ctx, Action::Row).unwrap();
        let size = vec2(730., 490.);
        frame(&ctx, &mut e, size, vec![]);
        assert_eq!(e.paper.blocks.len(), 3);
        assert!(e.texture.is_some());
        let previous = e.paper.blocks[0].frame.rect.w;
        e.perform(&ctx, Action::Add).unwrap();
        assert!(e.texture.is_none());
        assert!(e.paper.issues.is_empty());
        assert_eq!(e.paper.blocks.len(), 4);
        assert!(e.paper.blocks[0].frame.rect.w < previous);
        assert!(e.doc.text.ends_with("New box\n\nEnd Row\n"));
        assert_eq!(e.jump, Some(e.paper.blocks[3].frame.line));
        frame(&ctx, &mut e, size, vec![]);
        assert!(e.texture.is_some());
    }

    #[test]
    fn insert_extends_the_active_list_and_keeps_following_content() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.doc.text =
            "Intro ø\n\nRow\n  widths: 30mm, 2\nBox\nFirst\nBox\nSecond\nEnd Row\n\nBox\nAfter"
                .into();
        e.line = 7;
        e.perform(&ctx, Action::Add).unwrap();
        assert!(e.doc.text.contains("widths: 30mm, 2, auto\n"));
        assert!(e.doc.text.ends_with("End Row\n\nBox\nAfter"));
        assert_eq!(e.paper.blocks.len(), 5);
        assert_eq!(e.jump, Some(e.paper.blocks[3].frame.line));
        let widths: Vec<_> = e.paper.blocks.iter().map(|b| b.frame.rect.w).collect();
        assert!((widths[2] - 2. * widths[3]).abs() < 0.0001);
        assert!(e.paper.issues.is_empty());
    }

    #[test]
    fn failed_row_insert_leaves_the_source_intact() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.doc.text = "Row\n  widths: 50%, 50%\nBox\nOne\nBox\nTwo\nEnd Row".into();
        e.line = 3;
        e.refresh(&ctx);
        let before = e.doc.text.clone();
        assert!(e.perform(&ctx, Action::Add).is_err());
        assert_eq!(e.doc.text, before);
        assert!(e.paper.issues.is_empty());
        assert_eq!(e.paper.blocks.len(), 2);
    }

    fn press(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn arrow_gesture_keeps_the_label_still_and_exports_the_edit() {
        use egui::{Event::Text, Key::*};
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(&ctx, shape_document());
        let size = vec2(1180., 820.);
        let initial = e.paper.preview(400);
        e.jump = Some(
            e.doc
                .saved
                .lines()
                .position(|line| line.trim() == "weight: 1.4")
                .unwrap()
                + 1,
        );
        for _ in 0..20 {
            frame(&ctx, &mut e, size, vec![]);
        }
        for event in [
            press(End),
            press(Enter),
            Text("b".into()),
            Text("o".into()),
            Text("r".into()),
        ] {
            frame(&ctx, &mut e, size, vec![event]);
            assert_eq!(initial.pixels(), e.paper.preview(400).pixels());
        }
        frame(&ctx, &mut e, size, vec![press(Tab)]);
        frame(&ctx, &mut e, size, vec![Text("navy".into())]);
        assert_eq!(
            e.doc.text,
            e.doc
                .saved
                .replacen("weight: 1.4", "weight: 1.4\n    border: navy", 1)
        );
        assert!(e.doc.dirty() && e.doc.path.is_none());
        assert_eq!(e.paper.pages, 1);
        assert!(e.paper.pdf("Arrow").is_ok());
        assert_ne!(e.paper.preview(400).pixels(), initial.pixels());
        assert_eq!(
            e.paper.preview(400).pixels(),
            Paper::layout(&e.doc.text).preview(400).pixels()
        );
    }

    #[test]
    fn escape_or_leaving_the_line_restores_ambiguous_prose() {
        use egui::Key::*;
        for escape in [true, false] {
            let ctx = Context::default();
            let mut e = Editor::new(&ctx, None, None);
            let size = vec2(950., 680.);
            let src = "Row\n  Box\n    \n\n    First\nEnd Row";
            e.replace(
                &ctx,
                Document {
                    text: src.into(),
                    ..Default::default()
                },
            );
            e.jump = Some(3);
            frame(&ctx, &mut e, size, vec![]);
            frame(&ctx, &mut e, size, vec![press(End)]);
            frame(&ctx, &mut e, size, vec![egui::Event::Text("Pad".into())]);
            assert_eq!(e.paper.pending, Some(3));
            if escape {
                frame(&ctx, &mut e, size, vec![press(Escape)]);
            } else {
                e.jump = Some(5);
                frame(&ctx, &mut e, size, vec![]);
            }
            assert!(e.paper.pending.is_none());
            assert!(e.paper.blocks[0].frame.text.contains("Pad"));
            assert_eq!(
                e.paper.preview(400).pixels(),
                Paper::layout(&e.doc.text).preview(400).pixels()
            );
        }
    }

    #[test]
    fn unfinished_property_never_becomes_a_label_during_completion() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        let size = vec2(1050., 740.);
        let src = "Row\n  Box\n    fill: mint\n    \n    border: navy\n\n    First\n  Box\n\n    Second\nEnd Row";
        e.replace(
            &ctx,
            Document {
                text: src.into(),
                ..Default::default()
            },
        );
        e.jump = Some(4);
        frame(&ctx, &mut e, size, vec![]);
        frame(&ctx, &mut e, size, vec![press(egui::Key::End)]);
        let expected = Paper::layout(&src.replace("    \n", "")).preview(400);
        for c in "rotation".chars() {
            frame(&ctx, &mut e, size, vec![egui::Event::Text(c.to_string())]);
            assert_eq!(e.paper.pending, Some(4), "{}", e.doc.text);
            assert_eq!(e.outline[3].kind, source::Kind::Property);
            assert_eq!(expected.pixels(), e.paper.preview(400).pixels());
            assert!(e.paper.pdf("Incomplete").is_err());
        }
        frame(&ctx, &mut e, size, vec![press(egui::Key::Tab)]);
        frame(&ctx, &mut e, size, vec![egui::Event::Text("15".into())]);
        assert_eq!(e.paper.pending, None);
        assert_eq!(e.paper.blocks[0].frame.rotation, 15.);
        assert!(e.paper.pdf("Ready").is_ok());
        assert_eq!(
            e.paper.preview(400).pixels(),
            Paper::layout(&e.doc.text).preview(400).pixels()
        );
        for text in [
            "Row\n  Box\n\n    rotatio",
            "Box\n\n  rotatio",
            "~~~\nBox\n  rotatio",
            "Row\n  Box\n    rotations",
        ] {
            assert!(completion::pending_property(text, text.lines().count()).is_none());
        }
    }

    #[test]
    fn complete_layout_with_keyboard_and_keep_typing_after_escape() {
        use egui::{Event::Text, Key::*};
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        editor.replace(&ctx, Document::default());
        let size = vec2(730., 490.);
        frame(&ctx, &mut editor, size, vec![]);
        for event in [
            Text("Ålesund\n\nBo".into()),
            press(Tab),
            press(Enter),
            Text("fi".into()),
            press(Tab),
            Text("mi".into()),
            press(ArrowDown),
            press(Enter),
            press(Enter),
            Text("bo".into()),
            press(Tab),
            Text("ge".into()),
            press(Tab),
            press(Enter),
            Text("ra".into()),
            press(Enter),
            Text("4".into()),
            press(Enter),
            press(Enter),
            Text("B".into()),
            press(Escape),
            Text("oats".into()),
        ] {
            frame(&ctx, &mut editor, size, vec![event]);
            frame(&ctx, &mut editor, size, vec![]);
        }
        assert_eq!(
            editor.doc.text,
            "Ålesund\n\nBox\n  fill: mint\n  body: Georgia\n  radius: 4\n  \nBoats"
        );
        assert!(editor.paper.issues.is_empty());
        assert_eq!(editor.paper.blocks[1].frame.body.name, "Georgia");
    }

    #[test]
    fn typed_color_shows_its_swatch_with_real_or_visual_indentation() {
        use egui::{Event::Text, Key::*};
        let size = vec2(900., 680.);
        for indent in ["  ", ""] {
            let ctx = Context::default();
            let mut editor = Editor::new(&ctx, None, None);
            let src = format!("Ålesund\n\nBox\n{indent}fill: \n\nEnd Box");
            editor.replace(
                &ctx,
                Document {
                    text: src.clone(),
                    ..Default::default()
                },
            );
            editor.jump = Some(4);
            frame(&ctx, &mut editor, size, vec![]);
            frame(&ctx, &mut editor, size, vec![press(End)]);
            for c in "blac".chars() {
                frame(&ctx, &mut editor, size, vec![Text(c.to_string())]);
                let output = frame(&ctx, &mut editor, size, vec![]);
                assert!(
                    output.shapes.iter().any(|s| matches!(&s.shape,
                        egui::Shape::Text(t) if t.galley.text() == "black"
                    )),
                    "missing black for {:?} after {c}",
                    editor.doc.text
                );
                assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::Rect(r) if r.fill.to_array()[..3] == [0;3] && r.rect.size() == vec2(15., 15.)
                )));
            }
            frame(&ctx, &mut editor, size, vec![press(Tab)]);
            assert_eq!(editor.doc.text, src.replace("fill: ", "fill: black"));
            assert!(editor.completion.is_none());
        }
    }

    #[test]
    fn tab_and_click_replace_only_the_active_color() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(&ctx, Document::default());
        let size = vec2(840., 600.);
        frame(&ctx, &mut e, size, vec![]);
        frame(
            &ctx,
            &mut e,
            size,
            vec![egui::Event::Text("Box\n  fill: navy".into())],
        );
        frame(&ctx, &mut e, size, vec![press(egui::Key::Tab)]);
        frame(&ctx, &mut e, size, vec![]);
        let out = frame(&ctx, &mut e, size, vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "mist" => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            frame(
                &ctx,
                &mut e,
                size,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        frame(&ctx, &mut e, size, vec![]);
        assert_eq!(e.doc.text, "Box\n  fill: mist");
        assert!(e.completion.is_none());
    }

    #[test]
    fn folio_document_round_trip_preserves_utf8_source() {
        let path =
            std::env::temp_dir().join(format!("Linje Layout Søndag {}.layout", std::process::id()));
        let text = include_str!("../tests/fixtures/Studio.layout");
        file_io::write_checked(&path, text.as_bytes(), None).unwrap();
        let mut doc = Document::read(path.clone()).unwrap();
        assert_eq!(doc.text, text);
        doc.text.push_str("\n\nÅlesund");
        assert!(doc.save(false).unwrap());
        assert_eq!(Document::read(path.clone()).unwrap().text, doc.text);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_release_lost_to_the_export_panel_cannot_extend_a_selection() {
        use egui::{Event, PointerButton, pos2};
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        editor.perform(&ctx, Action::Example).unwrap();
        let size = vec2(1180., 820.);
        frame(&ctx, &mut editor, size, vec![]);
        frame(&ctx, &mut editor, size, vec![]);
        let id = egui::Id::unique(("source", editor.generation));
        let selection = || {
            TextEditState::load(&ctx, id)
                .unwrap()
                .cursor
                .char_range()
                .unwrap()
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let start = pos2(208., 67.);
        frame(
            &ctx,
            &mut editor,
            size,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        let mut drag = vec![Event::PointerMoved(pos2(253., 87.))];
        editor.reconcile_pointer(&ctx, &mut drag, || 1);
        frame(&ctx, &mut editor, size, drag);
        let selected = selection();
        assert_ne!(selected.primary.index.0, selected.secondary.index.0);
        assert!(ctx.is_being_dragged(id));
        // No PointerButton release is delivered to Linje Layout. The next event is
        // just a hover over another line while the physical button is up.
        let mut hover = vec![Event::PointerMoved(pos2(278., 199.))];
        editor.reconcile_pointer(&ctx, &mut hover, || 0);
        frame(&ctx, &mut editor, size, hover);
        assert_eq!(selection(), selected);
        assert!(!ctx.is_being_dragged(id));
        assert!(!ctx.input(|i| i.pointer.any_down()));

        // A subsequent ordinary click, including a queued release, must work.
        frame(&ctx, &mut editor, size, vec![button(start, true)]);
        let mut release = vec![Event::PointerMoved(start), button(start, false)];
        editor.reconcile_pointer(&ctx, &mut release, || 0);
        assert!(ctx.input(|i| i.pointer.primary_down()));
        frame(&ctx, &mut editor, size, release);
        assert!(ctx.input(|i| i.pointer.primary_clicked()));
        assert_eq!(selection().primary.index, selection().secondary.index);
    }

    fn assert_counts(out: &egui::FullOutput, source: &str, preview: &str) {
        let bounds = |expected: &str| {
            let label = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == expected => Some(t),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {expected}"));
            assert_eq!(label.galley.rows.len(), expected.lines().count());
            label.visual_bounding_rect()
        };
        let source = bounds(source);
        assert!(source.left() >= 240., "No space for warnings: {source:?}");
        assert!(source.right() < bounds(preview).left());
    }

    #[test]
    fn status_stays_right_aligned_when_the_divider_moves() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(&ctx, Document::default());
        let size = vec2(1650., 820.);
        let mut previous = None;
        for fraction in [0.43_f32, 0.56, 0.78] {
            ctx.data_mut(|data| data.insert_temp(egui::Id::unique("page"), fraction));
            frame(&ctx, &mut e, size, vec![]);
            let out = frame(&ctx, &mut e, size, vec![]);
            assert_counts(
                &out,
                "Source 0 words   ·   Line 1 of 1",
                "Preview 0 words   ·   0 boxes",
            );
            let preview = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text().starts_with("Preview 0") => {
                        Some(t.pos.x)
                    }
                    _ => None,
                })
                .unwrap();
            assert!(preview > size.x / 2.);
            assert_eq!(*previous.get_or_insert(preview), preview);
        }
    }

    #[test]
    fn long_source_counts_fit_the_minimum_window_width() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        let layer =
            "  Box\n    size: 20, 20\n    shape: ellipse\n    fill: teal\n    offset: 0, 0\n\n";
        e.doc.text = format!(
            "Layers\n{}  Box\n\n    {}\nEnd Layers",
            layer.repeat(1280),
            "sea ".repeat(109)
        );
        e.refresh(&ctx);
        assert!(e.paper.issues.is_empty(), "{:?}", e.paper.issues);
        assert_eq!(e.paper.boxes, 1281);
        e.jump = Some(7685);
        let size = vec2(730., 490.);
        frame(&ctx, &mut e, size, vec![]);
        let out = frame(&ctx, &mut e, size, vec![]);
        assert_counts(
            &out,
            "Source 14193 words   ·   Line 7685 of 7685",
            "Preview 109 words   ·   1281 boxes",
        );
    }

    #[test]
    fn status_tracks_the_caret_and_both_word_counts_while_editing() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(&ctx, Document::default());
        e.prefs.numbers = false;
        let size = vec2(1180., 820.);
        let mut check = |events, source, preview| {
            frame(&ctx, &mut e, size, events);
            assert_counts(&frame(&ctx, &mut e, size, vec![]), source, preview);
        };
        check(
            vec![],
            "Source 0 words   ·   Line 1 of 1",
            "Preview 0 words   ·   0 boxes",
        );
        check(
            vec![egui::Event::Paste(
                "Box\n  fill: navy\n\n# Blue sea\n".into(),
            )],
            "Source 5 words   ·   Line 5 of 5",
            "Preview 2 words   ·   1 box",
        );
        check(
            vec![press(egui::Key::ArrowLeft)],
            "Source 5 words   ·   Line 4 of 5",
            "Preview 2 words   ·   1 box",
        );
        check(
            vec![press(egui::Key::Delete)],
            "Source 5 words   ·   Line 4 of 4",
            "Preview 2 words   ·   1 box",
        );
    }

    #[test]
    fn tour_font_completion_updates_the_preview_and_exports_a_searchable_page() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.perform(&ctx, Action::Example).unwrap();
        let size = vec2(1180., 820.);
        let line = EXAMPLE
            .lines()
            .position(|s| s.trim() == "body: Avenir Next")
            .unwrap()
            + 1;
        e.jump = Some(line);
        e.select_inserted = Some(line);
        let original = e.paper.preview(500);
        for _ in 0..20 {
            frame(&ctx, &mut e, size, vec![]);
        }
        for ch in "Gill".chars() {
            frame(&ctx, &mut e, size, vec![egui::Event::Text(ch.into())]);
            assert!(e.completion.is_some());
        }
        frame(&ctx, &mut e, size, vec![press(egui::Key::Tab)]);
        assert_eq!(
            e.doc.text,
            EXAMPLE.replacen("body: Avenir Next", "body: Gill Sans", 1)
        );
        assert!(e.doc.path.is_none() && e.doc.dirty());
        assert_eq!(e.paper.pages, 1);
        let pdf = e.paper.pdf("Font edit").unwrap();
        assert!(crate::native::pdfkit::pdf_page_text(&pdf, 0).contains("Markdown"));
        let edited = e.paper.preview(500);
        assert_ne!(original.pixels(), edited.pixels());
        assert_eq!(
            edited.pixels(),
            Paper::layout(&e.doc.text).preview(500).pixels()
        );
    }

    #[test]
    fn tour_word_edit_updates_both_counts_and_keeps_one_page() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.perform(&ctx, Action::Example).unwrap();
        let before = (e.paper.words, e.paper.source_words);
        let size = vec2(1180., 820.);
        let (prefix, _) = EXAMPLE.split_once("stone bridge").unwrap();
        e.jump = Some(prefix.lines().count());
        for _ in 0..20 {
            frame(&ctx, &mut e, size, vec![]);
        }
        for _ in prefix.lines().last().unwrap().chars() {
            frame(&ctx, &mut e, size, vec![press(egui::Key::ArrowRight)]);
        }
        frame(&ctx, &mut e, size, vec![egui::Event::Text("old ".into())]);
        assert_eq!(
            e.doc.text,
            EXAMPLE.replace("stone bridge", "old stone bridge")
        );
        assert!(e.doc.path.is_none() && e.doc.dirty());
        assert_eq!(
            (e.paper.words, e.paper.source_words),
            (before.0 + 1, before.1 + 1)
        );
        assert_eq!(e.paper.pages, 1);
        assert!(e.paper.pdf("Edited tour").is_ok());
        assert_eq!(
            e.paper.preview(600).pixels(),
            Paper::layout(&e.doc.text).preview(600).pixels()
        );
    }

    #[test]
    fn status_keeps_counts_on_the_right_and_prioritizes_clickable_errors() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        for (theme, size) in [
            (egui::ThemePreference::Dark, vec2(730., 490.)),
            (egui::ThemePreference::Light, vec2(1180., 820.)),
        ] {
            ctx.set_theme(theme);
            e.doc.text = "Box\n  border: navy\nHello".into();
            e.refresh(&ctx);
            let labels = |out: egui::FullOutput| {
                out.shapes
                    .into_iter()
                    .filter_map(|s| match s.shape {
                        egui::Shape::Text(t) => Some(t),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            frame(&ctx, &mut e, size, vec![]);
            let tools = labels(frame(&ctx, &mut e, size, vec![]));
            let center = |text: &str| {
                tools
                    .iter()
                    .find(|t| t.galley.text() == text)
                    .unwrap()
                    .visual_bounding_rect()
                    .center()
            };
            let defaults = center("Defaults");
            assert!(defaults.y < center("Edit Box").y);
            frame(
                &ctx,
                &mut e,
                size,
                vec![egui::Event::PointerMoved(defaults)],
            );
            let hints = labels(frame(&ctx, &mut e, size, vec![]));
            let hint = "Edit document settings";
            assert!(
                hints
                    .iter()
                    .any(|t| t.galley.text() == hint && t.pos.x < 20.)
            );
            e.doc.text = "Box\n  border: skye\nHello".into();
            e.refresh(&ctx);
            let texts = labels(frame(&ctx, &mut e, size, vec![]));
            assert!(!texts.iter().any(|t| t.galley.text() == hint));
            let warning = texts
                .iter()
                .find(|t| t.galley.text().contains("Unknown color"))
                .unwrap();
            let source = texts
                .iter()
                .find(|t| t.galley.text().starts_with("Source "))
                .unwrap();
            let preview = texts
                .iter()
                .find(|t| {
                    t.galley.text().starts_with("Preview 1 word")
                        && t.galley.text().ends_with("1 box")
                })
                .unwrap();
            let button = texts.iter().find(|t| t.galley.text() == "1 error").unwrap();
            assert!(warning.pos.x < 20. && warning.visual_bounding_rect().right() < button.pos.x);
            assert!(button.visual_bounding_rect().right() < source.pos.x);
            assert!(source.visual_bounding_rect().right() < preview.pos.x);
            assert!(
                texts
                    .iter()
                    .any(|t| t.galley.text().contains("A4") && t.pos.x > size.x / 2.)
            );
            assert_eq!(
                warning.galley.job.sections[0].format.color,
                ark_desktop::chrome::color("error", theme == egui::ThemePreference::Dark)
            );
            let pos = warning.pos + vec2(9., 5.);
            for pressed in [true, false] {
                frame(
                    &ctx,
                    &mut e,
                    size,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            assert_eq!(e.line, 2);
            e.jump = Some(1);
        }
    }
}

#[cfg(test)]
mod history_tests;
