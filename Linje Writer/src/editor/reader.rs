//! Saved PDFs share the Writer window, but have no Markdown path or edit actions.
use super::*;
use ark_desktop::pdf::reader::{
    self as pdf, Bookmark, Destination, Fields, Navigation, Target, Text,
};
use egui::{Key, Layout, Rect, Vec2, pos2, vec2};
use std::{collections::HashMap, ops::Range, path::Path};
use worker::{Deferred, Event, Job, Worker};
mod bookmarks;
mod info;
mod pages;
mod worker;

pub(super) fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
}
#[derive(Clone, Copy, PartialEq)]
enum Sidebar {
    Pages,
    Bookmarks,
}
struct Tile {
    width: usize,
    texture: Option<egui::TextureHandle>,
}
#[derive(Default)]
struct Find {
    open: bool,
    focus: bool,
    input: String,
    query: Arc<str>,
    next: usize,
    hits: Vec<(usize, Range<usize>)>,
    active: usize,
}
#[derive(Clone, Copy)]
enum Jump {
    Page(usize),
    Hit(usize),
    Destination(Destination, Option<usize>),
}
impl Jump {
    fn page(self) -> usize {
        match self {
            Self::Page(n) | Self::Hit(n) => n,
            Self::Destination(d, _) => d.page,
        }
    }
}

#[derive(Default)]
struct View {
    current: usize,
    goto: Option<Jump>,
    waiting_for: Option<Jump>,
    outline: bookmarks::Outline,
    input: String,
    zoom: toolbar::Zoom,
    width: bool,
    scale: f32,
    previous: Vec2,
    geometry: pages::Geometry,
    file_closed: bool,
    metadata_closed: bool,
    resize_until: f64,
    sizes: HashMap<usize, Vec2>,
    images: HashMap<usize, Tile>,
    thumbs: HashMap<usize, Tile>,
    text: HashMap<usize, Text>,
    selection: Option<(usize, usize, usize)>,
    find: Find,
    sidebar: Option<Sidebar>,
    info: bool,
    technical: bool,
}

pub(super) struct Reader {
    pub path: PathBuf,
    worker: Option<Worker>,
    doc: Option<worker::Document>,
    error: bool,
    remember: bool,
    view: View,
    info: Deferred<Fields>,
    technical: Deferred<Fields>,
    navigation: Deferred<Navigation>,
    links_requested: bool,
    check_file: bool,
    version: u64,
}
static EXPORTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(super) fn exported() {
    EXPORTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}
fn version() -> u64 {
    EXPORTS.load(std::sync::atomic::Ordering::Relaxed)
}

impl Reader {
    pub fn new(path: PathBuf) -> Box<Self> {
        Box::new(Self {
            path,
            worker: None,
            doc: None,
            error: false,
            remember: true,
            view: View::default(),
            info: Deferred::new(),
            technical: Deferred::new(),
            navigation: Deferred::new(),
            links_requested: false,
            check_file: false,
            version: version(),
        })
    }
    pub fn suspend(&mut self) {
        self.check_file = true;
        let page = self.view.current;
        self.view.images.retain(|i, _| *i == page);
        self.view.thumbs.clear();
        self.view.text.retain(|i, _| *i == page);
    }
    pub fn reload(&mut self) {
        let mut next = Self::new(self.path.clone());
        next.view.zoom = self.view.zoom;
        next.view.width = self.view.width;
        next.view.sidebar = self.view.sidebar;
        next.view.info = self.view.info;
        next.view.file_closed = self.view.file_closed;
        next.view.metadata_closed = self.view.metadata_closed;
        next.view.technical = self.view.technical;
        next.view.goto = Some(Jump::Page(self.view.current));
        *self = *next;
    }
    pub fn print(&self) -> Result<(), String> {
        let doc = self
            .doc
            .as_ref()
            .ok_or_else(|| tr("PDF unavailable.", "PDF-en er ikke tilgjengelig.").to_string())?;
        native::print_pdf(&doc.bytes, doc.count)
    }
    pub fn find(&mut self, action: Action) {
        let view = &mut self.view;
        view.find.open = true;
        if action == Action::Find || view.find.hits.is_empty() {
            view.find.focus = true
        } else {
            view.next_hit(action == Action::FindPrevious)
        }
    }
    fn poll(&mut self, ctx: &egui::Context, recent: &mut recent::Recent) {
        if self.check_file
            || self.version != version()
            || ctx.input(|i| i.events.contains(&egui::Event::WindowFocused(true)))
        {
            self.check_file = false;
            self.version = version();
            if self
                .doc
                .as_ref()
                .is_some_and(|doc| worker::Stamp::read(&self.path).is_some_and(|s| s != doc.stamp))
            {
                self.reload()
            }
        }
        if self.error {
            return;
        }
        let worker = self
            .worker
            .get_or_insert_with(|| Worker::start(self.path.clone(), ctx));
        let e = match worker.response.try_recv() {
            Ok(e) => e,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Event::Failed,
        };
        worker.busy = false;
        let v = &mut self.view;
        match e {
            Event::Failed => {
                self.error = true;
                self.doc = None;
            }
            Event::Open(doc) => {
                v.current = v.goto.map_or(0, Jump::page).min(doc.count - 1);
                v.goto = Some(Jump::Page(v.current));
                if self.remember {
                    recent.remember(Some(&self.path));
                    self.remember = false
                }
                self.doc = Some(doc);
            }
            Event::Page(i, width, thumb, dims, image) => {
                if v.sizes.insert(i, dims) != Some(dims)
                    && self.doc.as_ref().is_some_and(|d| d.first != dims)
                {
                    v.geometry.dirty = true;
                    // The first layout used an estimate. Reposition the bookmark
                    // once the actual crop size is known, unless the reader moved.
                    if let Some(jump @ Jump::Destination(dest, _)) = v.waiting_for
                        && dest.page == i
                        && v.goto.is_none()
                    {
                        v.goto = Some(jump);
                    }
                }
                let texture = image.map(|data| {
                    ctx.load_texture(format!("PDF {}", i + 1), data, egui::TextureOptions::LINEAR)
                });
                let cache = if thumb { &mut v.thumbs } else { &mut v.images };
                cache.insert(i, Tile { width, texture });
            }
            Event::Text(i, t) => {
                if matches!(v.waiting_for, Some(Jump::Hit(page)) if page == i)
                    && v.find.open
                    && v.goto.is_none()
                    && v.find.hits.get(v.find.active).is_some_and(|hit| hit.0 == i)
                {
                    v.goto = Some(Jump::Hit(i));
                }
                v.text.insert(i, t);
            }
            Event::Found(i, next, q, hits) => {
                if q == v.find.query && i == v.find.next {
                    if let Some((page, _)) = hits.first()
                        && v.find.hits.is_empty()
                    {
                        v.goto = Some(Jump::Hit(*page))
                    }
                    v.find
                        .hits
                        .extend(hits.into_iter().take(100_000 - v.find.hits.len()));
                    v.find.next = next;
                }
            }
        }
    }

    pub fn top(&mut self, root: &mut egui::Ui, interactive: bool) -> Result<(), String> {
        let ctx = root.ctx().clone();
        let compact = root.available_width() < 840.;
        let v = &mut self.view;
        let mut print = false;
        toolbar::top_panel(&ctx, "toolbar").show(root, |ui| {
            ui.add_enabled_ui(interactive, |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    for (item, title) in [
                        (Sidebar::Pages, tr("Pages", "Sider")),
                        (Sidebar::Bookmarks, tr("Bookmarks", "Bokmerker")),
                    ] {
                        let selected = v.sidebar == Some(item);
                        let response = if item == Sidebar::Pages {
                            toolbar::Button::side_panel(ui, title, false, selected)
                        } else {
                            ui.add(
                                egui::Button::selectable(selected, title)
                                    .min_size(vec2(0., toolbar::BUTTON_HEIGHT)),
                            )
                        };
                        if response.clicked() {
                            v.sidebar = (!selected).then_some(item);
                            v.outline.reveal = true;
                            if compact {
                                v.info = false
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toolbar::Button::side_panel(
                            ui,
                            tr("Document Info", "Dokumentinfo"),
                            true,
                            v.info,
                        )
                        .clicked()
                        {
                            v.info = !v.info;
                            if compact {
                                v.sidebar = None
                            }
                        }
                        if ui
                            .add_enabled(
                                self.doc.is_some(),
                                egui::Button::new(tr("Print…", "Skriv ut…"))
                                    .min_size(vec2(0., toolbar::BUTTON_HEIGHT)),
                            )
                            .clicked()
                        {
                            print = true
                        }
                        if toolbar::Button::Find(v.find.open).show(ui).clicked() {
                            v.find.open = !v.find.open;
                            v.find.focus = v.find.open
                        }
                    });
                });
            });
        });
        if print {
            self.print()?
        }
        Ok(())
    }
    pub fn show(
        &mut self,
        root: &mut egui::Ui,
        serial: u64,
        recent: &mut recent::Recent,
        interactive: bool,
    ) {
        let ctx = root.ctx().clone();
        self.poll(&ctx, recent);
        let (Some(doc), Some(worker)) = (&self.doc, &mut self.worker) else {
            let mut retry = false;
            preview::full_page(root, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.33);
                    if self.error {
                        ui.strong(tr("Could not open PDF", "Kunne ikke åpne PDF-en"));
                        ui.label(tr(
                            "Choose a readable, unlocked PDF up to 512 MiB and 100,000 pages.",
                            "Velg en lesbar, ulåst PDF på inntil 512 MiB og 100 000 sider.",
                        ));
                        retry = ui.button(tr("Try Again", "Prøv igjen")).clicked();
                    } else {
                        ui.spinner();
                        ui.label(tr("Opening PDF…", "Åpner PDF…"));
                    }
                });
            });
            if retry {
                self.reload();
                ctx.request_repaint()
            }
            return;
        };
        let v = &mut self.view;
        if v.info && root.available_width() < 840. {
            v.sidebar = None
        }
        if v.find.open {
            v.find_bar(root, doc.count, interactive)
        }
        v.status(root, doc, interactive);
        if v.info {
            self.info.load(&ctx, &doc.bytes, |b| pdf::details(b, false));
            info::show(
                root,
                &self.path,
                doc,
                v,
                &self.info,
                &self.technical,
                serial,
            );
            if v.technical {
                self.technical
                    .load(&ctx, &doc.bytes, |b| pdf::details(b, true));
            }
        }
        if v.sidebar == Some(Sidebar::Bookmarks) || self.links_requested {
            self.navigation.load(&ctx, &doc.bytes, pdf::navigation);
        }
        let mut thumbs = None;
        if let Some(panel) = v.sidebar {
            v.sidebar_panel(
                root,
                panel,
                &self.navigation,
                doc.count,
                &mut thumbs,
                serial,
            )
        }
        let mut job = None;
        preview::full_page(root, |ui| {
            if !interactive {
                ui.disable()
            }
            self.links_requested |= v.pages(
                ui,
                serial,
                doc,
                self.navigation.value.as_ref().and_then(|r| r.as_ref().ok()),
                &mut job,
            );
        });
        if let Some(job) = job.or(thumbs) {
            worker.send(job)
        } else if v.find.open
            && !v.find.query.is_empty()
            && v.find.next < doc.count
            && v.find.hits.len() < 100_000
        {
            worker.send(Job::Search(v.find.next, v.find.query.clone()))
        }
    }
}

impl View {
    fn next_hit(&mut self, back: bool) {
        let n = self.find.hits.len();
        if n == 0 {
            return;
        }
        self.find.active = (self.find.active + if back { n - 1 } else { 1 }) % n;
        self.goto = Some(Jump::Hit(self.find.hits[self.find.active].0));
    }
    fn find_bar(&mut self, root: &mut egui::Ui, count: usize, interactive: bool) {
        let ctx = root.ctx().clone();
        let mut navigate = None;
        let f = &mut self.find;
        egui::Panel::top("reader-find")
            .frame(toolbar::bar_frame(&ctx, 5))
            .show(root, |ui| {
                ui.add_enabled_ui(interactive, |ui| {
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut f.input)
                                .desired_width(205.)
                                .hint_text(tr("Find in PDF", "Finn i PDF")),
                        );
                        if std::mem::take(&mut f.focus) {
                            resp.request_focus()
                        }
                        if resp.changed() {
                            f.query = Arc::from(f.input.trim());
                            f.next = 0;
                            f.hits.clear();
                            f.active = 0;
                            self.selection = None;
                        }
                        let n = f.hits.len();
                        if resp.lost_focus()
                            && self.goto.is_none()
                            && ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            navigate = Some(ui.input(|i| i.modifiers.shift));
                            resp.request_focus()
                        }
                        for (arrow, label, back) in [
                            ("↑", tr("Previous match", "Forrige treff"), true),
                            ("↓", tr("Next match", "Neste treff"), false),
                        ] {
                            let button = ui.add_enabled(n > 0, egui::Button::new(arrow));
                            button.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Button,
                                    button.enabled(),
                                    label,
                                )
                            });
                            if button.on_hover_text(label).clicked() {
                                navigate = Some(back)
                            }
                        }
                        if !f.query.is_empty() {
                            if n > 0 {
                                ui.label(format!("{} / {n}", f.active + 1));
                            } else if f.next >= count {
                                ui.label(tr("No matches", "Ingen treff"));
                            }
                            if f.next < count && n < 100_000 {
                                ui.spinner();
                            }
                        }
                        if ui.button(tr("Done", "Ferdig")).clicked()
                            || (interactive && ui.input(|i| i.key_pressed(Key::Escape)))
                        {
                            f.open = false
                        }
                    });
                });
            });
        if let Some(back) = navigate {
            self.next_hit(back)
        }
    }
    fn status(&mut self, root: &mut egui::Ui, doc: &worker::Document, interactive: bool) {
        let ctx = root.ctx().clone();
        let count = doc.count;
        let size = self.sizes.get(&self.current).copied().unwrap_or(doc.first);
        let mm = (size * 25.4 / 72.).round();
        let a4 = (mm.x == 210. && mm.y == 297.) || (mm.x == 297. && mm.y == 210.);
        toolbar::status_panel(&ctx, "pdf-status").show(root, |ui| {
            if !interactive {
                ui.disable()
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.set_height(26.);
                if toolbar::page_zoom_controls(ui, &mut self.zoom, self.width) {
                    self.width = false;
                }
                ui.add_space(4.);
                let mut label = toolbar::status_text(ui, tr("Fit Width", "Tilpass bredde"));
                if self.width {
                    label = label.color(ui.visuals().selection.stroke.color);
                }
                if ui
                    .add(egui::Button::selectable(self.width, label).min_size(vec2(0., 26.)))
                    .on_hover_text(tr(
                        "Fit the page to a comfortable reading width. Use + to zoom in further.",
                        "Tilpass siden til en behagelig lesebredde. Bruk + for å zoome mer inn.",
                    ))
                    .clicked()
                {
                    self.width = !self.width;
                    self.zoom = toolbar::Zoom::Fit(self.zoom.scale());
                }
                ui.separator();
                if ui.available_width() > 360. {
                    ui.label(toolbar::status_text(
                        ui,
                        format!("{}{} × {} mm", if a4 { "A4  ·  " } else { "" }, mm.x, mm.y),
                    ));
                    ui.separator();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    if page_button(ui, false, self.current > 0) {
                        self.goto = Some(Jump::Page(self.current - 1));
                    }
                    if page_button(ui, true, self.current + 1 < count) {
                        self.goto = Some(Jump::Page(self.current + 1));
                    }
                    ui.add_space(5.);
                    let label = ui.label(toolbar::status_text(ui, tr("Page", "Side")));
                    let id = ui.make_persistent_id("reader-page");
                    if !ui.memory(|m| m.has_focus(id)) {
                        self.input = (self.current + 1).to_string()
                    }
                    let resp = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.input)
                                .id(id)
                                .font(egui::FontId::proportional(12.5))
                                .align(egui::Align2::CENTER_CENTER)
                                .min_size(vec2(0., 26.))
                                .desired_width(48.)
                                .char_limit(6),
                        )
                        .labelled_by(label.id);
                    if resp.gained_focus() {
                        let mut state = TextEditState::load(&ctx, id).unwrap_or_default();
                        state.cursor.set_char_range(Some(CCursorRange::two(
                            CCursor::new(0),
                            CCursor::new(self.input.chars().count()),
                        )));
                        state.store(&ctx, id);
                    }
                    if resp.lost_focus()
                        && self.goto.is_none()
                        && !ui.input(|i| i.key_pressed(Key::Escape))
                        && let Ok(n) = self.input.parse::<usize>()
                    {
                        self.goto = Some(Jump::Page(n.clamp(1, count) - 1))
                    }
                    ui.label(toolbar::status_text(
                        ui,
                        tr_format!("of {count}", "av {count}"),
                    ));
                    if ui.available_width() > 145. {
                        ui.separator();
                        ui.label(toolbar::status_text(ui, tr("Read-only", "Skrivebeskyttet")));
                    }
                });
            });
        });
    }
}

fn page_button(ui: &mut egui::Ui, next: bool, enabled: bool) -> bool {
    let label = if next {
        tr("Next page", "Neste side")
    } else {
        tr("Previous page", "Forrige side")
    };
    let response = ui
        .add_enabled(enabled, egui::Button::new("").min_size(vec2(36., 26.)))
        .on_hover_text(label);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label));
    let ink = ui.style().interact(&response).text_color();
    let center = response.rect.center();
    let x = if next { 2.5 } else { -2.5 };
    ui.painter().add(egui::Shape::line(
        vec![
            center + vec2(-x, -5.),
            center + vec2(x, 0.),
            center + vec2(-x, 5.),
        ],
        egui::Stroke::new(
            1.7,
            if response.enabled() {
                ink
            } else {
                ink.gamma_multiply(0.35)
            },
        ),
    ));
    response.clicked()
}

#[cfg(test)]
mod tests;
