//! Keep the native PDF and its streams on one thread. Only one request may be
//! outstanding. When scrolling, the next job always uses the latest viewport.
use super::*;
use std::{
    fs,
    io::{self, Read},
    path::Path,
    time::SystemTime,
};

#[derive(PartialEq, Eq, Clone, Copy)]
pub(super) struct Stamp(u64, Option<SystemTime>, Option<SystemTime>);
impl Stamp {
    pub(super) fn read(path: &Path) -> Option<Self> {
        fs::metadata(path)
            .ok()
            .map(|m| Self(m.len(), m.modified().ok(), m.created().ok()))
    }
}
pub(super) struct Document {
    pub bytes: Arc<Vec<u8>>,
    pub count: usize,
    pub stamp: Stamp,
    pub first: egui::Vec2,
}
pub(super) enum Job {
    Page(usize, usize, bool),
    Text(usize),
    Search(usize, Arc<str>),
}
pub(super) enum Event {
    Open(Document),
    Failed,
    Page(usize, usize, bool, egui::Vec2, Option<egui::ColorImage>),
    Text(usize, Text),
    Found(usize, usize, Arc<str>, Vec<(usize, Range<usize>)>),
}

fn size(source: &native::PdfSource, index: usize) -> io::Result<egui::Vec2> {
    let [w, h] = source.size(index)?;
    if [w, h]
        .iter()
        .any(|x| !x.is_finite() || *x < 1. || *x > 100_000.)
        || !(0.005..=200.).contains(&(w / h))
    {
        return Err(io::Error::other("Invalid page dimensions"));
    }
    Ok(egui::vec2(w, h))
}

fn open(path: &Path) -> io::Result<(native::PdfSource, Document)> {
    const LIMIT: u64 = 512 * 1024 * 1024;
    let invalid = || io::Error::other("Invalid or changed file");
    let stamp = Stamp::read(path).ok_or_else(invalid)?;
    if stamp.0 > LIMIT || !path.is_file() {
        return Err(invalid());
    }
    let mut data = Vec::with_capacity(stamp.0 as usize);
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 != stamp.0 || Some(stamp) != Stamp::read(path) {
        return Err(invalid());
    }
    let pdf = native::PdfSource::open(&data)?;
    let count = pdf.count();
    if !(1..=100_000).contains(&count) {
        return Err(invalid());
    }
    let first = size(&pdf, 0)?;
    Ok((
        pdf,
        Document {
            bytes: Arc::new(data),
            count,
            stamp,
            first,
        },
    ))
}

pub(super) struct Worker {
    request: mpsc::Sender<Job>,
    pub response: mpsc::Receiver<Event>,
    pub busy: bool,
}
impl Worker {
    pub fn start(path: PathBuf, ctx: &egui::Context) -> Self {
        let (request, rx) = mpsc::channel();
        let (tx, response) = mpsc::channel();
        let id = ctx.viewport_id();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let post = |e| {
                let ok = tx.send(e).is_ok();
                ctx.request_repaint_of(id);
                ok
            };
            let Ok((mut source, doc)) = open(&path) else {
                post(Event::Failed);
                return;
            };
            let count = doc.count;
            let bytes = doc.bytes.clone();
            let first = doc.first;
            if !post(Event::Open(doc)) {
                return;
            }
            for job in rx {
                let result = match job {
                    Job::Page(i, pixels, thumb) => {
                        let dims = size(&source, i);
                        let page = dims.as_ref().copied().unwrap_or(first);
                        let image = dims.ok().and_then(|s| {
                            let ratio = s.y / s.x;
                            let width = (pixels as f32)
                                .min(5120. / ratio)
                                .min((8_000_000. / ratio).sqrt())
                                .max(1.) as usize;
                            let height = (width as f32 * ratio).round().max(1.) as usize;
                            source.render(i, [width, height]).ok()
                        });
                        Event::Page(i, pixels, thumb, page, image)
                    }
                    Job::Text(i) => Event::Text(i, source.text(i, &bytes).unwrap_or_default()),
                    Job::Search(i, q) => {
                        // Yield quickly to a new query or a newly visible page.
                        let start = Instant::now();
                        let mut hits = vec![];
                        let mut next = i;
                        while next < count && next - i < 32 {
                            let text = source.search_text(next, &bytes).unwrap_or_default();
                            hits.extend(matches(&text, &q).into_iter().map(|r| (next, r)));
                            next += 1;
                            if hits.len() >= 10_000 || start.elapsed() >= Duration::from_millis(8) {
                                break;
                            }
                        }
                        Event::Found(i, next, q, hits)
                    }
                };
                if !post(result) {
                    break;
                }
            }
        });
        Self {
            request,
            response,
            busy: true,
        }
    }
    pub fn send(&mut self, job: Job) {
        if !self.busy {
            self.busy = self.request.send(job).is_ok()
        }
    }
}

pub(super) fn matches(text: &str, q: &str) -> Vec<std::ops::Range<usize>> {
    if q.is_empty() {
        return vec![];
    }
    // Map case-folded UTF-8 offsets back to the original character boxes.
    let mut lower = String::new();
    let mut map = Vec::new();
    for (i, c) in text.chars().enumerate() {
        lower.extend(c.to_lowercase());
        map.resize(lower.len(), i);
    }
    lower
        .match_indices(&q.to_lowercase())
        .take(10000)
        .map(|(i, s)| map[i]..map[i + s.len() - 1] + 1)
        .collect()
}

pub(super) struct Deferred<T> {
    rx: Option<mpsc::Receiver<io::Result<T>>>,
    pub value: Option<io::Result<T>>,
}
impl<T: Send + 'static> Deferred<T> {
    pub fn new() -> Self {
        Self {
            rx: None,
            value: None,
        }
    }
    pub fn load(
        &mut self,
        ctx: &egui::Context,
        bytes: &Arc<Vec<u8>>,
        f: impl FnOnce(&[u8]) -> io::Result<T> + Send + 'static,
    ) {
        if self.value.is_some() {
            return;
        }
        if let Some(rx) = &self.rx {
            self.value = match rx.try_recv() {
                Ok(v) => Some(v),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err(io::Error::other("PDF reader stopped")))
                }
                _ => None,
            };
            return;
        }
        let data = bytes.clone();
        let (tx, rx) = mpsc::channel();
        let id = ctx.viewport_id();
        let ctx = ctx.clone();
        self.rx = Some(rx);
        thread::spawn(move || {
            let result = f(&data);
            let _ = tx.send(result);
            ctx.request_repaint_of(id);
        });
    }
}
