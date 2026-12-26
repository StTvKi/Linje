//! Per-application shortcuts. Only record successful opens and saves.
use crate::{file_io, locale::pick as tr};
use eframe::egui::{self, Align, Layout, Stroke, vec2};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Recent {
    file: Option<PathBuf>,
    paths: Vec<PathBuf>,
    error: Option<String>,
}
impl Recent {
    pub fn new(root: Option<&Path>) -> Self {
        let mut this = Self {
            file: root.map(|p| p.join("Recent.json")),
            ..Default::default()
        };
        this.update(None, false);
        this
    }

    pub fn remember(&mut self, path: Option<&Path>) {
        self.update(path, false);
    }

    fn update(&mut self, path: Option<&Path>, clear: bool) {
        let Some(file) = &self.file else { return };
        let result = (|| -> io::Result<Vec<PathBuf>> {
            let _lock = if path.is_some() || clear {
                fs::create_dir_all(file.parent().unwrap())?;
                let lock = fs::File::options()
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(file.with_extension("lock"))?;
                lock.try_lock()?;
                Some(lock)
            } else {
                None
            };
            let (mut paths, rev) = match file_io::read(file) {
                Ok((text, rev)) => (serde_json::from_str::<Vec<PathBuf>>(&text)?, Some(rev)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => (vec![], None),
                Err(e) => return Err(e),
            };
            if clear {
                paths.clear();
            }
            if let Some(path) = path {
                if paths.first().is_some_and(|p| p == path) {
                    return Ok(paths);
                }
                paths.retain(|p| p != path);
                paths.insert(0, path.to_owned());
                paths.truncate(5);
            }
            if path.is_some() || clear {
                file_io::write_checked(file, &serde_json::to_vec(&paths)?, rev.as_ref())?;
            }
            Ok(paths)
        })();
        match result {
            Ok(paths) => {
                self.paths = paths;
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, untitled: bool) -> Option<PathBuf> {
        let mut open = None;
        egui::ScrollArea::vertical()
            .id_salt("recent")
            .show(ui, |ui| {
                ui.add_space(16.);
                if untitled && !self.paths.is_empty() {
                    open = ui
                        .vertical_centered(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width().min(480.), 0.),
                                Layout::top_down(Align::Min),
                                |ui| self.list(ui),
                            )
                            .inner
                        })
                        .inner;
                } else {
                    ui.weak(tr(
                        "Add content to preview the page.",
                        "Legg til innhold for å se siden.",
                    ));
                }
                if let Some(message) = &self.error {
                    ui.colored_label(ui.visuals().warn_fg_color, message);
                }
            });
        open
    }

    fn list(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        let mut open = None;
        let title = tr("Recent documents", "Nylige dokumenter");
        let header = ui
            .horizontal(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(title).heading()).wrap());
                ui.available_rect_before_wrap()
            })
            .inner;
        let line = ui.visuals().widgets.noninteractive.bg_stroke;
        egui::Frame::new()
            .fill(ui.visuals().panel_fill)
            .stroke(line)
            .corner_radius(8)
            .inner_margin(4)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                for (i, path) in self.paths.iter().enumerate() {
                    if i > 0 {
                        ui.painter().hline(
                            ui.max_rect().shrink(8.).x_range(),
                            ui.cursor().top(),
                            line,
                        );
                    }
                    if document_row(ui, path).clicked() {
                        open = Some(path.clone());
                    }
                }
            });
        // Keep Clear list after the files in the tab order, even when it fits beside the title.
        let clear = egui::Button::new(
            egui::RichText::new(tr("Clear list", "Tøm listen")).color(crate::secondary_ink(ui)),
        )
        .frame_when_inactive(false);
        const CLEAR_WIDTH: f32 = 84.;
        let response = if header.width() >= CLEAR_WIDTH {
            ui.place(header.with_min_x(header.right() - CLEAR_WIDTH), clear)
        } else {
            ui.with_layout(Layout::top_down(Align::Max), |ui| ui.add(clear))
                .inner
        };
        if response.clicked() {
            self.update(None, true);
        }
        open
    }
}

fn document_row(ui: &mut egui::Ui, path: &Path) -> egui::Response {
    let title = path.file_name().unwrap_or_default().to_string_lossy();
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 54.), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            response.enabled(),
            path.display().to_string(),
        )
    });
    let p = ui.painter();
    if response.hovered() || response.is_pointer_button_down_on() {
        p.rect_filled(rect, 5, ui.style().interact(&response).bg_fill);
    }
    if response.has_focus() {
        p.rect_stroke(
            rect,
            5,
            ui.visuals().selection.stroke,
            egui::StrokeKind::Inside,
        );
    }
    let mut left = rect.left() + 8.;
    if rect.width() >= 170. {
        let pen = Stroke::new(1.4, ui.visuals().hyperlink_color);
        crate::toolbar::sheet_icon(p, rect.left_center() + vec2(20., 0.), pen, 1.6);
        left += 32.;
    }
    let folder = path.parent().map(Path::to_string_lossy).unwrap_or_default();
    for (value, y, font, color) in [
        (
            title,
            -9.,
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
        ),
        (
            folder,
            10.,
            egui::FontId::proportional(12.),
            crate::secondary_ink(ui),
        ),
    ] {
        let mut job = egui::text::LayoutJob::simple_singleline(value.into_owned(), font, color);
        job.wrap.max_width = (rect.right() - left - 8.).max(1.);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let text = p.layout_job(job);
        let pos = egui::pos2(left, rect.center().y + y - text.size().y * 0.5);
        p.galley(pos, text, color);
    }
    response.on_hover_text(path.display().to_string())
}

#[test]
fn two_windows_merge_and_clear_shortcuts_without_deleting_documents() {
    let dir = std::env::temp_dir().join(format!("ark-recent-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut a = Recent::new(Some(&dir));
    let mut b = Recent::new(Some(&dir));
    let one = dir.join("Æ ø.md");
    fs::write(&one, "ok").unwrap();
    a.remember(Some(&one));
    b.remember(Some(&dir.join("other.md")));
    a.remember(Some(&one));
    assert_eq!(a.paths.len(), 2);
    assert_eq!(a.paths[0], one);
    a.update(None, true);
    assert!(Recent::new(Some(&dir)).paths.is_empty());
    assert_eq!(fs::read_to_string(one).unwrap(), "ok");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn files_precede_clear_in_wide_and_narrow_previews() {
    use egui::{Event, Key, Pos2, Rect};
    let dir = std::env::temp_dir().join(format!("ark-recent-ui-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for width in [155., 680.] {
        let ctx = egui::Context::default();
        crate::fonts::install_fonts(&ctx);
        crate::chrome::install(&ctx, width < 200.);
        let mut recent = Recent::new(Some(&dir));
        let first = dir.join("Årsmøte med et langt navn og flere mellomrom.md");
        let second = dir.join("Notater.md");
        recent.remember(Some(&second));
        recent.remember(Some(&first));
        let mut frame = |key: Option<Key>| {
            let mut open = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 450.))),
                events: key
                    .into_iter()
                    .map(|key| Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    })
                    .collect(),
                ..Default::default()
            };
            crate::desktop::test_frame(&ctx, input, |ui| open = recent.show(ui, true));
            open
        };
        frame(None);
        for expected in [Some(first), Some(second), None] {
            frame(Some(Key::Tab));
            frame(None);
            assert_eq!(frame(Some(Key::Enter)), expected);
        }
        assert!(Recent::new(Some(&dir)).paths.is_empty());
    }
    fs::remove_dir_all(dir).unwrap();
}
