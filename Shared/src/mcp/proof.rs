//! Inspect one saved page independently of source pagination.
use super::*;
use eframe::egui::ColorImage;
use sha2::{Digest, Sha256};

const LIMIT: u64 = 128 * 1024 * 1024;

pub(super) fn tools() -> [Value; 2] {
    let fields = json!({"path":{"type":"string"},"page":{"type":"integer","minimum":1},"pdf_revision":{"type":"string","description":"Opaque token for matching a file revision. sha256 is the content checksum."}});
    let mut preview = fields.clone();
    preview["width"] = json!({"type":"integer","minimum":128,"maximum":1600});
    [
        tool(
            "inspect_pdf",
            "Read page count, SHA-256, metadata, tag tree presence, H1–H6 counts and skipped levels in document order, PDF/X output intent, embedded profile SHA-256 and explicit trim and bleed box counts, PDF/X preflight (image placements, effective ppi, detected colour spaces, transparency and incomplete pages), font embedding, fonts without explicit ToUnicode streams, link count, bookmark presence, size and available text on one saved PDF page. Windows reads tagged ActualText. Empty extraction does not imply a blank page.",
            fields,
            &["path"],
            true,
        ),
        tool(
            "preview_pdf",
            "Render a page from a saved PDF on disk. Page numbering starts at 1.",
            preview,
            &["path"],
            true,
        ),
    ]
}
pub(crate) struct Proof {
    pub count: usize,
    pub size: [f64; 2],
    pub text: String,
    pub method: &'static str,
    pub image: Option<ColorImage>,
}
pub(crate) fn proof_height(w: usize, x: f64, y: f64) -> io::Result<usize> {
    let h = (w as f64 * y / x).ceil();
    if !(1.0..=4096.).contains(&h) || x <= 0. || y <= 0. {
        return Err(Error::other("Invalid or oversized page."));
    }
    Ok(h as usize)
}
fn snapshot(input: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = vec![];
    input.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT || !bytes.starts_with(b"%PDF-") {
        return Err(Error::other("Choose a PDF up to 128 MiB."));
    }
    Ok(bytes)
}

pub(super) fn read_pdf(root: &Path, name: &str, args: &Value) -> io::Result<Value> {
    let path = resolve(root, args["path"].as_str().unwrap(), &["pdf"])?;
    let rev = file_io::revision(&path)?;
    if args["pdf_revision"]
        .as_str()
        .is_some_and(|r| r != rev.token())
    {
        return Err(file_io::changed());
    }
    let bytes = snapshot(file_io::open_regular(&path)?)?;
    if file_io::revision(&path)? != rev {
        return Err(file_io::changed());
    }
    let number = args["page"].as_u64().unwrap_or(1) as usize;
    let width = (name == "preview_pdf").then(|| args["width"].as_u64().unwrap_or(900) as usize);
    #[cfg(target_os = "macos")]
    let (mut report, picture) = background_page(&bytes, number, width)?;
    #[cfg(windows)]
    let (mut report, picture) = page(&bytes, number, width)?;
    report["path"] = json!(path);
    report["pdf_revision"] = json!(rev.token());
    report["sha256"] = json!(format!("{:x}", Sha256::digest(&bytes)));
    report["bytes"] = json!(bytes.len());
    let mut result = text(report);
    if let Some(picture) = picture {
        result["content"].as_array_mut().unwrap().push(picture);
    }
    Ok(result)
}

fn page(bytes: &[u8], number: usize, width: Option<usize>) -> io::Result<(Value, Option<Value>)> {
    let proof = crate::native::stored_page(bytes, number - 1, width)?;
    let mut report = json!({
        "pages": proof.count, "page": number, "size_pt": proof.size,
        "text": proof.text.chars().take(100000).collect::<String>(),
        "truncated": proof.text.chars().count() > 100000, "extraction": proof.method,
    });
    if width.is_none() {
        report["pdf_details"] =
            crate::pdf::inspect(bytes).unwrap_or_else(|error| json!({"error":error.to_string()}));
    }
    let picture = proof.image.as_ref().map(image_content).transpose()?;
    Ok((report, picture))
}

// PDFKit registers its process with Launch Services. Even with the Dock icon
// disabled, macOS can then route a Finder launch to a server waiting on stdin.
// Give PDFKit only the checked bytes, and reap it before replying to the client.
#[cfg(target_os = "macos")]
pub(super) const WORKER: &str = "--read-pdf-page";

#[cfg(target_os = "macos")]
fn background_page(
    bytes: &[u8],
    number: usize,
    width: Option<usize>,
) -> io::Result<(Value, Option<Value>)> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--mcp", WORKER])
        .arg(number.to_string())
        .arg(width.unwrap_or(0).to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let sent = child.stdin.take().unwrap().write_all(bytes);
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(Error::other("Could not inspect the PDF page."));
    }
    sent?;
    let result: Result<_, String> = serde_json::from_slice(&output.stdout)?;
    result.map_err(Error::other)
}

#[cfg(target_os = "macos")]
pub(super) fn worker() -> io::Result<()> {
    let mut args = std::env::args_os().skip(3);
    let mut next = || args.next()?.to_str()?.parse::<usize>().ok();
    let (Some(number @ 1..), Some(width @ (0 | 128..=1600))) = (next(), next()) else {
        return Err(Error::other("Invalid PDF page or width."));
    };
    let bytes = snapshot(io::stdin().lock())?;
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(30));
        std::process::exit(1);
    });
    let result = page(&bytes, number, (width != 0).then_some(width)).map_err(|e| e.to_string());
    serde_json::to_writer(io::stdout().lock(), &result)?;
    Ok(())
}
