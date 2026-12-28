//! A cover is a pinned local asset. Only the path and digest travel in Markdown.
//! Parsing and rewriting an unfamiliar PDF happens in a short-lived copy of the app.
use crate::{
    document::{Document, PageLayout, PdfCover, Settings, TitlePage},
    file_io,
    locale::{pick as tr, tr_format},
};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
};

pub mod folio;
mod import;
pub(crate) use import::worker;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::Page;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::Page;

const LIMIT: u64 = 32 * 1024 * 1024;

fn invalid() -> io::Error {
    io::Error::other(tr(
        "Could not read the PDF cover. Choose a static, unencrypted one-page PDF.",
        "Kunne ikke lese PDF-forsiden. Velg en statisk, ukryptert PDF med én side.",
    ))
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    crate::mcp::check_asset(path)?;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return Err(invalid());
    }
    let mut bytes = vec![];
    file_io::open_regular(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(io::Error::other(tr(
            "The cover PDF must be 32 MiB or smaller.",
            "PDF-forsiden kan være maks 32 MiB.",
        )));
    }
    if !bytes.starts_with(b"%PDF-") {
        return Err(invalid());
    }
    Ok(bytes)
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn local(path: &Path) -> io::Result<()> {
    let name = path.to_str().ok_or_else(invalid)?;
    #[cfg(windows)]
    let device = matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if !matches!(p.kind(),std::path::Prefix::Disk(_)|std::path::Prefix::VerbatimDisk(_)));
    #[cfg(not(windows))]
    let device = name.starts_with(r"\\");
    if device || name.is_empty() || name.starts_with("//") || name.contains("://") {
        return Err(io::Error::other(tr(
            "Choose a local PDF.",
            "Velg en lokal PDF.",
        )));
    }
    Ok(())
}

// Strip the Windows canonicalization prefix before comparing components.
// For an unsaved document or another drive keep the absolute reference.
fn portable(path: &Path) -> io::Result<PathBuf> {
    let path = path.to_str().ok_or_else(invalid)?;
    #[cfg(windows)]
    let path = path
        .strip_prefix(r"\\?\")
        .unwrap_or(path)
        .replace('\\', "/");
    Ok(PathBuf::from(path))
}

fn reference(path: &Path, owner: Option<&Path>) -> io::Result<String> {
    let path = portable(path)?;
    let mut value = path.clone();
    if let Some(parent) = owner.and_then(Path::parent) {
        let parent = portable(&std::path::absolute(parent)?)?;
        for (up, base) in parent.ancestors().enumerate() {
            if let Ok(tail) = path.strip_prefix(base) {
                value = (0..up).map(|_| "..").collect::<PathBuf>().join(tail);
                break;
            }
        }
    }
    Ok(portable(&value)?.to_string_lossy().into_owned())
}

impl PdfCover {
    pub fn resolve(&self, owner: Option<&Path>) -> io::Result<PathBuf> {
        let path = Path::new(&self.path);
        local(path)?;
        if path.is_absolute() {
            return Ok(path.to_owned());
        }
        let dir = owner.and_then(Path::parent).ok_or_else(invalid)?;
        let mut resolved = std::path::absolute(dir)?;
        for part in path.components() {
            match part {
                std::path::Component::Normal(p) => resolved.push(p),
                std::path::Component::CurDir => (),
                std::path::Component::ParentDir if resolved.pop() => (),
                _ => return Err(invalid()),
            }
        }
        local(&resolved)?;
        Ok(resolved)
    }

    pub fn rebase(&mut self, from: Option<&Path>, to: Option<&Path>) -> io::Result<()> {
        let path = self.resolve(from)?;
        self.path = reference(&path, to)?;
        Ok(())
    }

    pub fn select(path: &Path, owner: Option<&Path>, layout: &PageLayout) -> io::Result<Self> {
        local(path)?;
        let path = path.canonicalize()?;
        local(&path)?;
        let bytes = read(&path)?;
        let link = Self {
            path: reference(&path, owner)?,
            sha256: digest(&bytes),
        };
        load(&path, &link, layout, Some(bytes))?;
        Ok(link)
    }

    fn checked(&self, path: &Path) -> io::Result<Vec<u8>> {
        let bytes = read(path)?;
        if digest(&bytes) != self.sha256 {
            return Err(io::Error::other(tr(
                "The cover PDF has changed. Choose it again to review the new version.",
                "PDF-forsiden er endret. Velg den på nytt for å se den nye versjonen.",
            )));
        }
        Ok(bytes)
    }

    pub fn verify(&self, owner: Option<&Path>) -> io::Result<()> {
        self.checked(&self.resolve(owner)?)?;
        Ok(())
    }

    pub fn validate(&self, owner: Option<&Path>, layout: &PageLayout) -> io::Result<()> {
        let path = self.resolve(owner)?;
        load(&path, self, layout, Some(self.checked(&path)?))?;
        Ok(())
    }
}

impl Settings {
    /// Unplaced numbered pages keep their fields for reuse. Only verify linked
    /// artwork that is actually part of this document.
    pub fn active_covers(&self, text: &str) -> impl Iterator<Item = &PdfCover> {
        let mut ids = std::collections::BTreeSet::from([crate::document::TitlePage::FRONT]);
        if self.title_pages.values().any(|t| t.imported().is_some()) {
            let blocks = crate::markdown::parse_shared(text, None);
            ids.extend(
                blocks
                    .iter()
                    .filter_map(crate::markdown::Block::title_number),
            );
        }
        ids.into_iter().filter_map(|n| self.title(n).imported())
    }
}

impl Document {
    // History and templates outlive the current document location.
    pub fn settings_with_absolute_cover(&self) -> Settings {
        let mut settings = self.settings.clone();
        for pdf in settings.linked_pdfs_mut() {
            let _ = pdf.rebase(self.path.as_deref(), None);
        }
        settings
    }
}

const TOLERANCE: f64 = 0.5 * 72. / 25.4;
fn matches_size((w, h): (f64, f64), (width, height): (f64, f64)) -> bool {
    (w - width).abs() <= TOLERANCE && (h - height).abs() <= TOLERANCE
}
fn dimensions(layout: &PageLayout) -> (f64, f64) {
    let (w, h) = layout.paper.dimensions();
    if layout.landscape { (h, w) } else { (w, h) }
}

struct Cached {
    path: PathBuf,
    revision: file_io::Revision,
    sha256: String,
    size: (f64, f64),
    page: Rc<Page>,
}

thread_local! {
    static LAST: RefCell<Option<Cached>> = const { RefCell::new(None) };
}

fn load(
    path: &Path,
    link: &PdfCover,
    layout: &PageLayout,
    bytes: Option<Vec<u8>>,
) -> io::Result<Rc<Page>> {
    if !path.symlink_metadata()?.is_file() {
        return Err(invalid());
    }
    if path.metadata()?.len() > LIMIT {
        return Err(io::Error::other(tr(
            "The cover PDF must be 32 MiB or smaller.",
            "PDF-forsiden kan være maks 32 MiB.",
        )));
    }
    let revision = file_io::revision(path)?;
    let size = dimensions(layout);
    LAST.with_borrow_mut(|last| {
        if let Some(cached) = last
            && cached.path == path
            && cached.revision == revision
            && cached.sha256 == link.sha256
            && cached.size == size
        {
            return Ok(cached.page.clone());
        }
        let bytes = match bytes {
            Some(bytes) => bytes,
            None => link.checked(path)?,
        };
        let output = import::prepare(bytes, size)?;
        let page = Rc::new(Page::open(output, size)?);
        *last = Some(Cached {
            path: path.to_owned(),
            revision,
            sha256: link.sha256.clone(),
            size,
            page: page.clone(),
        });
        Ok(page)
    })
}

pub(crate) struct Cover {
    pub page: Rc<Page>,
    pub source: Option<(PathBuf, PdfCover)>,
}

impl Cover {
    pub fn load(document: &Document, link: &PdfCover) -> io::Result<Self> {
        let path = link.resolve(document.path.as_deref())?;
        let page = load(&path, link, &document.settings.layout, None)?;
        Ok(Self {
            page,
            source: Some((path, link.clone())),
        })
    }
    pub fn check(&self) -> io::Result<()> {
        if let Some((path, link)) = &self.source {
            link.checked(path).map_err(|e| problem(link, e))?;
        }
        Ok(())
    }
}

pub(crate) fn problem(link: &PdfCover, error: io::Error) -> io::Error {
    io::Error::other(tr_format!(
        "PDF cover · {} · {error}",
        "PDF-forside · {} · {error}",
        link.path
    ))
}

// Prepared static pages are held by the composed book. The original bytes
// never go to the desktop PDF viewer or to the final PDF writer.
#[derive(Default)]
pub struct Sheets(pub(crate) Vec<Page>);
impl Sheets {
    pub fn append(
        &mut self,
        bytes: Vec<u8>,
        layout: &PageLayout,
    ) -> io::Result<std::ops::Range<usize>> {
        let size = dimensions(layout);
        let start = self.0.len();
        if bytes.len() as u64 > LIMIT || !bytes.starts_with(b"%PDF-") {
            return Err(invalid());
        }
        let (page, count) = import::prepare_page(bytes.clone(), size, 1)?;
        if start + count > 128 {
            return Err(io::Error::other("Use up to 128 inserted PDF pages."));
        }
        #[cfg(windows)]
        self.0.push(Page::render(page, size, 96.)?);
        #[cfg(target_os = "macos")]
        self.0.push(Page::open(page, size)?);
        for n in 2..=count {
            let (page, _) = import::prepare_page(bytes.clone(), size, n)?;
            #[cfg(windows)]
            self.0.push(Page::render(page, size, 96.)?);
            #[cfg(target_os = "macos")]
            self.0.push(Page::open(page, size)?);
        }
        Ok(start..self.0.len())
    }
}
