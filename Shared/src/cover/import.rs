use super::*;
use crate::{document::PaperSize, locale, paper::Paper};
use hayro_syntax::{
    Pdf,
    object::{Array, Dict, Name, Object},
};
use std::{
    ffi::OsStr,
    io::Write,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

static DESKTOP: AtomicBool = AtomicBool::new(false);
const FLAG: &str = "--prepare-pdf-cover";

// The worker has no document path, output path or UI. Receive one bounded
// snapshot on stdin, send a freshly generated PDF or a diagnostic to stdout.
pub(crate) fn worker(first: Option<&OsStr>) -> io::Result<bool> {
    if first != Some(OsStr::new(FLAG)) {
        DESKTOP.store(true, Ordering::Relaxed);
        return Ok(false);
    }
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(12));
        std::process::exit(1);
    });
    let mut input = io::stdin().lock();
    let mut header = [0; 21];
    input.read_exact(&mut header)?;
    if header[0] == 1 {
        locale::Locale {
            language: locale::Language::Bokmal,
            ..Default::default()
        }
        .install();
    }
    let size = (
        f64::from_le_bytes(header[1..9].try_into().unwrap()),
        f64::from_le_bytes(header[9..17].try_into().unwrap()),
    );
    let mut bytes = vec![];
    input.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(invalid());
    }
    let mut output = io::stdout().lock();
    match convert_page(
        bytes,
        size,
        u32::from_le_bytes(header[17..].try_into().unwrap()) as usize,
    ) {
        Ok((pdf, count)) => {
            output.write_all(&(count as u32).to_le_bytes())?;
            output.write_all(&pdf)?
        }
        Err(e) => write!(output, "ERR:{e}")?,
    }
    Ok(true)
}

pub(super) fn prepare(bytes: Vec<u8>, size: (f64, f64)) -> io::Result<Vec<u8>> {
    Ok(prepare_page(bytes, size, 0)?.0)
}

pub(super) fn prepare_page(
    bytes: Vec<u8>,
    size: (f64, f64),
    number: usize,
) -> io::Result<(Vec<u8>, usize)> {
    // Library tests run without the application's command-line entry point.
    if !DESKTOP.load(Ordering::Relaxed) {
        return convert_page(bytes, size, number);
    }
    let mut child = Command::new(std::env::current_exe()?)
        .arg(FLAG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let sent = (|| -> io::Result<()> {
        let mut input = child.stdin.take().ok_or_else(invalid)?;
        input.write_all(&[u8::from(locale::bokmal())])?;
        input.write_all(&size.0.to_le_bytes())?;
        input.write_all(&size.1.to_le_bytes())?;
        input.write_all(&(number as u32).to_le_bytes())?;
        input.write_all(&bytes)
    })();
    let output = child.wait_with_output()?;
    if sent.is_err() || !output.status.success() {
        return Err(invalid());
    }
    if let Some(message) = output.stdout.strip_prefix(b"ERR:") {
        return Err(io::Error::other(
            String::from_utf8_lossy(message).into_owned(),
        ));
    }
    if output.stdout.get(4..9) != Some(b"%PDF-") {
        return Err(invalid());
    }
    let count = u32::from_le_bytes(output.stdout[..4].try_into().unwrap()) as usize;
    Ok((output.stdout[4..].to_vec(), count))
}

#[cfg(test)]
fn convert(bytes: Vec<u8>, size: (f64, f64)) -> io::Result<Vec<u8>> {
    Ok(convert_page(bytes, size, 0)?.0)
}

// Zero retains the strict single-page cover contract. Inserts use one-based pages.
fn convert_page(bytes: Vec<u8>, size: (f64, f64), number: usize) -> io::Result<(Vec<u8>, usize)> {
    let layout = PaperSize::ALL
        .into_iter()
        .flat_map(|paper| {
            [false, true].map(|landscape| PageLayout {
                paper,
                landscape,
                ..Default::default()
            })
        })
        .find(|l| dimensions(l) == size)
        .ok_or_else(invalid)?;
    if bytes.windows(8).any(|s| s == b"/Encrypt") {
        return Err(invalid());
    }
    let pdf = Pdf::new(Arc::new(bytes)).map_err(|_| invalid())?;
    let count = pdf.pages().len();
    if count == 0 || count > 128 || number > count {
        return Err(invalid());
    }
    let index = number.saturating_sub(1);
    validate(&pdf, size, index, number == 0)?;
    let page = Page::source(pdf, size, index)?;
    // Use the normal page writer, discarding catalog entries, annotations,
    // outlines and actions from the source.
    let doc = Document::from_template(
        Settings {
            layout,
            title_page: TitlePage {
                enabled: true,
                ..Default::default()
            },
            ..Default::default()
        },
        String::new(),
    );
    let mut paper = Paper::compose(&doc, &[], "", None, None);
    paper.covers.insert(
        TitlePage::FRONT,
        Ok(Cover {
            page: Rc::new(page),
            source: None,
        }),
    );
    let result = paper.pdf()?;
    if result.len() as u64 > LIMIT * 2 {
        return Err(invalid());
    }
    Ok((result, count))
}

fn validate(pdf: &Pdf, (width, height): (f64, f64), index: usize, single: bool) -> io::Result<()> {
    let root = pdf
        .xref()
        .get::<Dict>(pdf.xref().root_id())
        .ok_or_else(invalid)?;
    let pages = root.get::<Dict>(b"Pages".as_slice()).ok_or_else(invalid)?;
    if (single && pdf.pages().len() != 1)
        || pages.get::<i32>(b"Count".as_slice()) != Some(pdf.pages().len() as i32)
    {
        return Err(io::Error::other(tr(
            "Choose a PDF with exactly one page.",
            "Velg en PDF med nøyaktig én side.",
        )));
    }
    let page = &pdf.pages()[index];
    let raw = page.raw();
    if pdf.version() > hayro_syntax::PdfVersion::Pdf17 {
        return Err(io::Error::other(tr(
            "Use PDF 1.7 or earlier for the cover.",
            "Bruk PDF 1.7 eller eldre for forsiden.",
        )));
    }
    if pdf.len() > 50_000
        || (raw.contains_key(b"UserUnit".as_slice())
            && raw.get::<f32>(b"UserUnit".as_slice()) != Some(1.))
    {
        return Err(invalid());
    }
    // Never accept the reader's default A4 for a missing media box.
    let mut node = pages;
    let mut remaining = index;
    let mut found = false;
    for _ in 0..64 {
        if node.contains_key(b"MediaBox".as_slice()) {
            node.get::<hayro_syntax::object::Rect>(b"MediaBox".as_slice())
                .ok_or_else(invalid)?;
            found = true;
        }
        if node.contains_key(b"Rotate".as_slice())
            && node
                .get::<u32>(b"Rotate".as_slice())
                .is_none_or(|n| n % 90 != 0)
        {
            return Err(invalid());
        }
        if !node.contains_key(b"Kids".as_slice()) {
            break;
        }
        let kids = node.get::<Array>(b"Kids".as_slice()).ok_or_else(invalid)?;
        node = kids
            .iter::<Dict>()
            .find(|child| {
                let count = child.get::<u32>(b"Count".as_slice()).unwrap_or(1) as usize;
                if count > remaining {
                    true
                } else {
                    remaining -= count;
                    false
                }
            })
            .ok_or_else(invalid)?;
    }
    if !found || remaining != 0 || node.contains_key(b"Kids".as_slice()) {
        return Err(invalid());
    }
    let media = page.media_box();
    let crop = page.crop_box();
    let same = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    if !same(media.x0, crop.x0)
        || !same(media.y0, crop.y0)
        || !same(media.x1, crop.x1)
        || !same(media.y1, crop.y1)
    {
        return Err(io::Error::other(tr(
            "The PDF's visible area must match its paper size.",
            "Det synlige området i PDF-en må samsvare med papirstørrelsen.",
        )));
    }
    let (w, h) = page.render_dimensions();
    if !matches_size((w.into(), h.into()), (width, height))
        || !matches_size(
            (media.width(), media.height()),
            (crop.width(), crop.height()),
        )
    {
        let mm = |n: f64| (n * 25.4 / 72.).round() as i32;
        return Err(io::Error::other(tr_format!(
            "PDF cover is {} × {} mm. Expected {} × {} mm.",
            "PDF-forsiden er {} × {} mm. Forventet {} × {} mm.",
            mm(w.into()),
            mm(h.into()),
            mm(width),
            mm(height)
        )));
    }
    if root.contains_key(b"AcroForm".as_slice())
        || root.contains_key(b"Collection".as_slice())
        || root.get::<Dict>(b"Names".as_slice()).is_some_and(|d| {
            d.contains_key(b"JavaScript".as_slice()) || d.contains_key(b"EmbeddedFiles".as_slice())
        })
        || raw.contains_key(b"AA".as_slice())
        || raw.get::<Array>(b"Annots".as_slice()).is_some_and(|a| {
            a.iter::<Dict>().any(|d| {
                d.get::<Name>(b"Subtype".as_slice())
                    .is_none_or(|n| &*n != b"Link")
            })
        })
    {
        return Err(io::Error::other(tr(
            "Choose a static PDF without forms, attachments or comments.",
            "Velg en statisk PDF uten skjemaer, vedlegg eller kommentarer.",
        )));
    }
    // Walk the reachable dictionaries with explicit bounds. Avoid enumerating
    // the whole xref table, which can include obsolete versions of objects.
    Resources::default().visit(Object::Dict(root), 0)?;
    if page.page_stream().is_none_or(|b| b.len() > LIMIT as usize) {
        return Err(invalid());
    }
    Ok(())
}

#[derive(Default)]
struct Resources {
    visited: std::collections::HashSet<(*const u8, usize)>,
    pixels: u64,
    count: usize,
}
impl Resources {
    fn visit(&mut self, object: Object<'_>, depth: usize) -> io::Result<()> {
        self.count += 1;
        if depth > 64 || self.count > 250_000 {
            return Err(invalid());
        }
        let d = match object {
            Object::Dict(d) => d,
            Object::Stream(s) => s.dict().clone(),
            Object::Array(a) => {
                for item in a.iter::<Object>() {
                    self.visit(item, depth + 1)?;
                }
                return Ok(());
            }
            _ => return Ok(()),
        };
        if !self.visited.insert((d.data().as_ptr(), d.data().len())) {
            return Ok(());
        }
        if d.contains_key(b"JS".as_slice())
            || d.contains_key(b"EF".as_slice())
            || d.get::<Name>(b"S".as_slice()).is_some_and(|n| {
                matches!(
                    &*n,
                    b"Launch" | b"JavaScript" | b"SubmitForm" | b"ImportData"
                )
            })
        {
            return Err(invalid());
        }
        if d.get::<Name>(b"Subtype".as_slice())
            .is_some_and(|name| &*name == b"Image")
        {
            let w = d.get::<u32>(b"Width".as_slice()).ok_or_else(invalid)?;
            let h = d.get::<u32>(b"Height".as_slice()).ok_or_else(invalid)?;
            self.pixels = self.pixels.saturating_add(u64::from(w) * u64::from(h));
            if self.pixels > 64_000_000 {
                return Err(invalid());
            }
        }
        for key in d.keys() {
            if let Some(child) = d.get::<Object>(&*key) {
                self.visit(child, depth + 1)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A minimal PDF with inherited geometry, independent of either platform
    // writer. The authoring application is deliberately unspecified.
    fn pdf(media: &str, page: &str, catalog: &str) -> Vec<u8> {
        let mut data = b"%PDF-1.5\n".to_vec();
        let mut offsets = Vec::new();
        for (i, object) in [
            format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
            format!("<< /Type /Pages /Count 1 /Kids [3 0 R] {media} >>"),
            format!("<< /Type /Page /Parent 2 0 R /Resources << >> /Contents 4 0 R {page} >>"),
            "<< /Length 17 >>\nstream\n10 20 30 40 re f\nendstream".into(),
        ]
        .iter()
        .enumerate()
        {
            offsets.push(data.len());
            writeln!(data, "{} 0 obj\n{object}\nendobj", i + 1).unwrap();
        }
        let xref = data.len();
        writeln!(data, "xref\n0 5\n0000000000 65535 f ").unwrap();
        for offset in offsets {
            writeln!(data, "{offset:010} 00000 n ").unwrap();
        }
        writeln!(
            data,
            "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
        )
        .unwrap();
        data
    }

    #[test]
    fn pdf_cover_checks_physical_size_orientation_and_static_content() {
        let a4 = PaperSize::A4.dimensions();
        let media = "/MediaBox [0 0 595 842]";
        for (geometry, page, catalog) in [
            ("/MediaBox [0 0 842 1191]", "/CropBox [0 0 595 842]", ""),
            ("", "", ""),
            (media, "/UserUnit 2", ""),
            (media, "/CropBox [10 10 585 832]", ""),
            (media, "/Rotate 90", ""),
            (media, "/Rotate 45", ""),
            (media, "", "/AcroForm << /Fields [] >>"),
            (media, "", "/OpenAction << /S /JavaScript /JS () >>"),
            (media, "", "/Names << /EmbeddedFiles << >> >>"),
        ] {
            assert!(
                convert(pdf(geometry, page, catalog), a4).is_err(),
                "{geometry} {page} {catalog}"
            );
        }
        for paper in PaperSize::ALL {
            let (w, h) = paper.dimensions();
            for (rotation, expected) in [(0, (w, h)), (90, (h, w)), (180, (w, h)), (270, (h, w))] {
                let media = format!(
                    "/MediaBox [10 20 {} {}] /Rotate {rotation}",
                    w + 10.,
                    h + 20.
                );
                let data = convert(pdf(&media, "", ""), expected).unwrap();
                let output = Pdf::new(Arc::new(data)).unwrap();
                let (width, height) = output.pages()[0].render_dimensions();
                assert!(matches_size((width.into(), height.into()), expected));
            }
        }
    }
}
