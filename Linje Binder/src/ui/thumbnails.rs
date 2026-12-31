//! First pages of saved documents. The gallery asks only for visible cells.
use super::*;
use ark_desktop::{file_io::Revision, platform};
use std::{collections::HashMap, sync::mpsc};

// Keep both large Retina previews and failed reads bounded.
const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_TILES: usize = 512;

struct Sheet<T> {
    image: T,
    pages: usize,
    warning: Option<String>,
}

type Pixels = io::Result<Sheet<egui::ColorImage>>;

fn render(source: &Source, date: &str, bounds: egui::Vec2) -> Pixels {
    // Same checked read, project defaults and approved images as load_entry.
    // The gallery does not need the search offsets into the original text.
    let preview = Preview::load(source, date)?;
    let pages = preview.paper.page_count();
    if pages == 0 {
        return Err(io::Error::other(tr("No pages", "Ingen sider")));
    }
    let (width, height) = preview.paper.dimensions();
    let pixels = bounds.x.min(bounds.y * (width / height) as f32);
    Ok(Sheet {
        image: preview
            .paper
            .preview(0, pixels.ceil().clamp(64., 512.) as usize),
        pages,
        warning: preview.issues.into_iter().next(),
    })
}

struct Request {
    source: Source,
    date: String,
    bounds: egui::Vec2,
    reply: mpsc::Sender<Pixels>,
}

// Keep paper, fonts and native drawing on one worker. It sleeps between
// requests and exits when the gallery drops its sender.
fn worker(ctx: Context) -> io::Result<mpsc::Sender<Request>> {
    let (tx, rx) = mpsc::channel::<Request>();
    std::thread::Builder::new()
        .name("Binder thumbnails".into())
        .spawn(move || {
            for job in rx {
                let result = platform::pool(|| render(&job.source, &job.date, job.bounds));
                if job.reply.send(result).is_ok() {
                    ctx.request_repaint();
                }
            }
        })?;
    Ok(tx)
}

struct Tile {
    path: PathBuf,
    stamp: Revision,
    date: String,
    seen: u64,
    page: Option<Result<Sheet<egui::TextureHandle>, String>>,
}

#[derive(Default)]
pub(super) struct Thumbnails {
    tiles: HashMap<usize, Tile>,
    sender: Option<mpsc::Sender<Request>>,
    pending: Option<(usize, mpsc::Receiver<Pixels>)>,
}

impl Thumbnails {
    pub(super) fn clear(&mut self) {
        // An in-flight result can only update its existing tile. Leave the
        // worker busy until it replies so repeated refreshes never queue up.
        self.tiles.clear();
    }

    fn request(&mut self, ctx: &Context, job: Request) -> io::Result<()> {
        let sender = match &self.sender {
            Some(sender) => sender,
            None => self.sender.insert(worker(ctx.clone())?),
        };
        if sender.send(job).is_err() {
            self.sender = None;
            return Err(io::Error::other(tr(
                "Preview stopped",
                "Forhåndsvisningen stoppet",
            )));
        }
        Ok(())
    }

    fn poll(&mut self, ctx: &Context) {
        let Some((index, receiver)) = &self.pending else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.sender = None;
                Err(io::Error::other(tr(
                    "Preview stopped",
                    "Forhåndsvisningen stoppet",
                )))
            }
        };
        let index = *index;
        self.pending = None;
        let Some(tile) = self.tiles.get_mut(&index) else {
            return;
        };
        tile.page = Some(
            result
                .map(|sheet| Sheet {
                    image: ctx.load_texture(
                        "Binder page",
                        sheet.image,
                        egui::TextureOptions::LINEAR,
                    ),
                    pages: sheet.pages,
                    warning: sheet.warning,
                })
                .map_err(|error| error.to_string()),
        );
        self.trim();
    }

    fn trim(&mut self) {
        let bytes = |tile: &Tile| match &tile.page {
            Some(Ok(sheet)) => sheet.image.byte_size(),
            _ => 0,
        };
        let mut total = self.tiles.values().map(bytes).sum::<usize>();
        while total > MAX_BYTES || self.tiles.len() > MAX_TILES {
            let Some((&i, tile)) = self
                .tiles
                .iter()
                .filter(|(_, t)| t.page.is_some())
                .min_by_key(|(_, t)| t.seen)
            else {
                break;
            };
            total -= bytes(tile);
            self.tiles.remove(&i);
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        area: egui::Rect,
        index: usize,
        entry: &Entry,
        date: &str,
    ) -> Option<usize> {
        if !ui.is_rect_visible(area) {
            return None;
        }
        self.poll(ui.ctx());
        let source = &entry.source;
        let seen = ui.ctx().cumulative_pass_nr();
        if let Some(tile) = self.tiles.get_mut(&index) {
            if tile.path == source.path && tile.stamp == source.stamp && tile.date == date {
                tile.seen = seen;
                if let Some(page) = &tile.page {
                    return paint(ui, area, index, page);
                }
            } else {
                self.tiles.remove(&index);
            }
        }
        // No backlog of files from rows that have already scrolled away.
        if self.pending.is_none() {
            let (reply, receiver) = mpsc::channel();
            // On very large screens keep enough capacity for the entire
            // viewport plus the partially visible rows above and below.
            let scale = ui
                .ctx()
                .pixels_per_point()
                .min((MAX_BYTES as f32 / 8. / ui.ctx().content_rect().area()).sqrt());
            let job = Request {
                source: source.clone(),
                date: date.into(),
                bounds: area.size() * scale,
                reply,
            };
            let page = match self.request(ui.ctx(), job) {
                Ok(()) => {
                    self.pending = Some((index, receiver));
                    None
                }
                Err(error) => {
                    ui.ctx().request_repaint();
                    Some(Err(error.to_string()))
                }
            };
            self.tiles.insert(
                index,
                Tile {
                    path: source.path.clone(),
                    stamp: source.stamp.clone(),
                    date: date.into(),
                    seen,
                    page,
                },
            );
            if self.tiles.len() > MAX_TILES {
                self.trim();
            }
        }
        ui.painter().text(
            area.center(),
            egui::Align2::CENTER_CENTER,
            tr("Loading…", "Laster…"),
            egui::FontId::proportional(12.),
            chrome::color("muted", false),
        );
        None
    }
}

fn paint(
    ui: &Ui,
    area: egui::Rect,
    index: usize,
    page: &Result<Sheet<egui::TextureHandle>, String>,
) -> Option<usize> {
    let p = ui.painter();
    let ink = chrome::color("error", false);
    let hint = |rect, message: &str| {
        if ui.rect_contains_pointer(rect) {
            egui::Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                ui.make_persistent_id(("page-warning", index)),
                rect,
            )
            .at_pointer()
            .show(|ui| ui.label(message));
        }
    };
    let sheet = match page {
        Ok(sheet) => sheet,
        Err(error) => {
            p.text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                tr("No preview", "Ingen visning"),
                egui::FontId::proportional(12.),
                ink,
            );
            hint(area, error);
            return None;
        }
    };
    let size = sheet.image.resolution_vec2();
    let scale = (area.width() / size.x).min(area.height() / size.y);
    let rect = egui::Rect::from_center_size(area.center(), size * scale);
    p.image(
        sheet.image.id(),
        rect,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
        egui::Color32::WHITE,
    );
    if let Some(warning) = &sheet.warning {
        let center = area.right_top() + vec2(-11., 11.);
        p.circle_filled(center, 9., ink);
        p.text(
            center,
            egui::Align2::CENTER_CENTER,
            "!",
            egui::FontId::proportional(13.),
            egui::Color32::WHITE,
        );
        hint(
            egui::Rect::from_center_size(center, vec2(22., 22.)),
            warning,
        );
    }
    Some(sheet.pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    #[test]
    fn gallery_matches_the_saved_preview_and_rejects_an_outdated_scan() {
        let root = Folder::new("first page");
        let path = root.put("Åpen prøve.md", "# Notat\n\nInnhold");
        let library = root.scan();
        let entry = &library.entries[0];
        let expected = Preview::load_entry(entry, "Today").unwrap();
        let page = render(&entry.source, "Today", vec2(240., 600.)).unwrap();
        assert_eq!(page.pages, expected.paper.page_count());
        assert!(page.image == expected.paper.preview(0, 240));
        std::fs::write(&path, "# Another version").unwrap();
        assert!(render(&entry.source, "Today", vec2(240., 600.)).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "# Another version");
    }

    #[test]
    fn only_one_visible_page_is_requested_and_clearing_rejects_its_late_reply() {
        let root = Folder::new("gallery refresh");
        root.put("A.md", "# A");
        root.put("B.md", "# B");
        let library = root.scan();
        let ctx = Context::default();
        let (sender, requests) = mpsc::channel();
        let mut gallery = Thumbnails {
            sender: Some(sender),
            ..Default::default()
        };
        let _ = ark_desktop::desktop::test_frame(&ctx, Default::default(), |ui| {
            let area = egui::Rect::from_min_size(ui.min_rect().min, vec2(160., 240.));
            for (i, x) in [(0, -900.), (1, 0.), (0, 180.)] {
                let cell = area.translate(vec2(x, 0.));
                gallery.show(ui, cell, i, &library.entries[i], "Today");
            }
        });
        let request = requests.try_recv().unwrap();
        assert_eq!(request.source.path, library.entries[1].source.path);
        assert!(requests.try_recv().is_err());
        gallery.clear();
        request
            .reply
            .send(Err(io::Error::other("old error")))
            .unwrap();
        gallery.poll(&ctx);
        assert!(gallery.pending.is_none());
        assert!(gallery.tiles.is_empty());
    }
}
