//! Decode local raster images once per file revision. ImageIO applies EXIF
//! orientation and limits the decoded long edge before Quartz draws the image.
use super::*;
use ark_desktop::assets::Bitmap;
#[cfg(target_os = "macos")]
use core_foundation::number::CFNumber;
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

#[cfg(target_os = "macos")]
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: CFStringRef;
    static kCGImageSourceCreateThumbnailWithTransform: CFStringRef;
    static kCGImageSourceThumbnailMaxPixelSize: CFStringRef;
    fn CGImageSourceCreateWithData(data: Native, options: Native) -> Native;
    fn CGImageSourceCreateThumbnailAtIndex(
        source: Native,
        index: usize,
        options: CFDictionaryRef,
    ) -> *mut core_graphics::sys::CGImage;
    fn CGImageSourceGetStatusAtIndex(source: Native, index: usize) -> i32;
}

#[cfg(target_os = "macos")]
fn decode(data: &[u8]) -> Result<Bitmap, String> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n")
        && !data.starts_with(&[255, 216, 255])
        && !(data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP"))
    {
        return Err(ark_desktop::locale::pick(
            "Choose a PNG, JPEG or WebP image.",
            "Velg et PNG-, JPEG- eller WebP-bilde.",
        )
        .into());
    }
    let bytes = CFData::from_buffer(data);
    let error = ark_desktop::locale::pick(
        "The image is incomplete or unreadable.",
        "Bildet er ufullstendig eller uleselig.",
    );
    // Both Create calls transfer ownership. The source remains alive until
    // ImageIO has checked the entire first frame.
    unsafe {
        let source = CGImageSourceCreateWithData(bytes.as_CFTypeRef(), null());
        if source.is_null() {
            return Err(error.into());
        }
        let source = CFType::wrap_under_create_rule(source);
        let yes = CFBoolean::true_value();
        let options = CFDictionary::from_CFType_pairs(&[
            (
                CFString::wrap_under_get_rule(kCGImageSourceCreateThumbnailFromImageAlways),
                yes.as_CFType(),
            ),
            (
                CFString::wrap_under_get_rule(kCGImageSourceCreateThumbnailWithTransform),
                yes.as_CFType(),
            ),
            (
                CFString::wrap_under_get_rule(kCGImageSourceThumbnailMaxPixelSize),
                CFNumber::from(3000i32).as_CFType(),
            ),
        ]);
        let image = CGImageSourceCreateThumbnailAtIndex(
            source.as_CFTypeRef(),
            0,
            options.as_concrete_TypeRef(),
        );
        if image.is_null() {
            return Err(error.into());
        }
        let image = core_graphics::image::CGImage::from_ptr(image);
        if CGImageSourceGetStatusAtIndex(source.as_CFTypeRef(), 0) != 0
            || image.width() == 0
            || image.height() == 0
        {
            return Err(error.into());
        }
        Ok(image)
    }
}

#[cfg(windows)]
fn decode(data: &[u8]) -> Result<Bitmap, String> {
    let error = ark_desktop::locale::pick(
        "Choose a complete PNG, JPEG or WebP.",
        "Velg en fullstendig PNG-, JPEG- eller WebP-fil.",
    );
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| error)?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    use image::ImageDecoder;
    let mut decoder = reader.into_decoder().map_err(|_| error)?;
    if decoder.total_bytes() > 64 * 1024 * 1024 {
        return Err(error.into());
    }
    let orientation = decoder.orientation().map_err(|_| error)?;
    let mut image = image::DynamicImage::from_decoder(decoder).map_err(|_| error)?;
    image.apply_orientation(orientation);
    if image.width().max(image.height()) > 3000 {
        image = image.thumbnail(3000, 3000);
    }
    Ok(ark_desktop::assets::graphics_image(image))
}
type FileStamp = ark_desktop::file_io::Revision;
#[derive(Default)]
pub(super) struct Images {
    files: HashMap<PathBuf, (FileStamp, Bitmap)>,
}
impl Images {
    fn load(
        &mut self,
        previous: Option<&Images>,
        doc: Option<&Path>,
        name: &str,
    ) -> Result<Bitmap, String> {
        let parent = doc.and_then(Path::parent).ok_or(ark_desktop::locale::pick(
            "Save the document beside its images first.",
            "Lagre dokumentet ved siden av bildene først.",
        ))?;
        if name.contains("://")
            || Path::new(name)
                .components()
                .any(|c| !matches!(c, Component::CurDir | Component::Normal(_)))
        {
            return Err(ark_desktop::locale::pick(
                "Use a relative image path inside the document folder.",
                "Bruk en relativ bildesti i dokumentmappen.",
            )
            .into());
        }
        let mut path = parent.to_owned();
        for part in Path::new(name).components() {
            path.push(part);
            #[cfg(windows)]
            if part.as_os_str().to_string_lossy().contains(':') || fs::read_link(&path).is_ok() {
                return Err(ark_desktop::locale::pick(
                    "Choose an ordinary image in the document folder.",
                    "Velg en vanlig bildefil i dokumentmappen.",
                )
                .into());
            }
            if path.is_symlink() {
                return Err(ark_desktop::locale::pick(
                    "Use an image inside the document folder without symbolic links.",
                    "Bruk et bilde i dokumentmappen uten symbolske lenker.",
                )
                .into());
            }
        }
        ark_desktop::mcp::check_asset(&path).map_err(|e| e.to_string())?;
        let meta = fs::metadata(&path).map_err(|e| {
            ark_desktop::tr_format!("Cannot open image. {e}", "Kan ikke åpne bildet. {e}")
        })?;
        const MAX: u64 = 32 * 1024 * 1024;
        if !meta.is_file() || meta.len() > MAX {
            return Err(ark_desktop::locale::pick(
                "Use a regular PNG, JPEG or WebP file up to 32 MB.",
                "Bruk en vanlig PNG-, JPEG- eller WebP-fil på opptil 32 MB.",
            )
            .into());
        }
        let stamp = ark_desktop::file_io::image_revision(&path).map_err(|e| e.to_string())?;
        let found = self
            .files
            .get(&path)
            .or_else(|| previous?.files.get(&path))
            .filter(|(key, _)| *key == stamp);
        let image = if let Some((_, image)) = found {
            image.clone()
        } else {
            let mut bytes = Vec::new();
            fs::File::open(&path)
                .and_then(|file| file.take(MAX + 1).read_to_end(&mut bytes))
                .map_err(|e| e.to_string())?;
            if bytes.len() as u64 != meta.len() {
                return Err(ark_desktop::locale::pick(
                    "Image changed during loading. Try again.",
                    "Bildet ble endret under innlasting. Prøv igjen.",
                )
                .into());
            }
            decode(&bytes)?
        };
        self.files.insert(path, (stamp, image.clone()));
        Ok(image)
    }
    pub(super) fn prepare(
        &mut self,
        previous: Option<&Images>,
        doc: Option<&Path>,
        f: &mut Frame,
    ) -> Result<Option<Photo>, Issue> {
        let Some((line, name)) = &f.image.file else {
            return Ok(None);
        };
        let image = self.load(previous, doc, name).map_err(|e| Issue {
            line: *line,
            message: ark_desktop::tr_format!("Image '{name}'. {e}", "Bilde «{name}». {e}"),
        })?;
        let edges = f.safe_insets();
        let width = f.rect.w - edges.left - edges.right;
        let available = f.rect.h - edges.top - edges.bottom;
        let caption = !f.text.trim().is_empty();
        let gap = if caption { f.sizes.body * 0.8 } else { 0. };
        let room = available - gap - if caption { f.sizes.body * 1.49 } else { 0. };
        let natural = width * image.height() as f64 / image.width() as f64;
        let height = f.image.height.unwrap_or_else(|| {
            let max = if f.auto_height {
                room.min(65. * MM)
            } else {
                room
            };
            if f.image.cover { max } else { max.min(natural) }
        });
        if height <= 0. || height + gap > available + 0.001 {
            return Err(Issue {
                line: *line,
                message: ark_desktop::locale::pick(
                    "Image exceeds the box. Reduce image height or padding.",
                    "Bildet går utenfor boksen. Reduser bildehøyde eller innvendig marg.",
                )
                .into(),
            });
        }
        f.image.reserve = height + gap;
        Ok(Some(Photo {
            image,
            height,
            top: edges.top,
            offset: 0.,
        }))
    }
}

pub(super) struct Photo {
    pub(super) image: Bitmap,
    pub(super) height: f64,
    pub(super) top: f64,
    pub offset: f64,
}
#[cfg(target_os = "macos")]
impl Photo {
    pub(super) fn draw(&self, canvas: &CGContext, f: &Frame, sheet: Page) {
        let inset = f.safe_insets();
        let w = f.rect.w - inset.left - inset.right;
        let x = f.rect.x + inset.left;
        let y = sheet.height - f.rect.y - self.top - self.offset - self.height;
        let sx = w / self.image.width() as f64;
        let sy = self.height / self.image.height() as f64;
        let scale = if f.image.cover {
            sx.max(sy)
        } else {
            sx.min(sy)
        };
        let iw = self.image.width() as f64 * scale;
        let ih = self.image.height() as f64 * scale;
        canvas.save();
        canvas.clip_to_rect(CGRect::new(
            &CGPoint::new(x, y),
            &CGSize::new(w, self.height),
        ));
        canvas.draw_image(
            CGRect::new(
                &CGPoint::new(x + (w - iw) * f.align, y + (self.height - ih) * 0.5),
                &CGSize::new(iw, ih),
            ),
            &self.image,
        );
        canvas.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    #[test]
    fn webp_is_readable_by_both_image_loaders() {
        let dir = std::env::temp_dir().join(format!("ark-webp-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("Blå.webp");
        image::save_buffer(&file, &[0, 0, 255, 255], 1, 1, image::ColorType::Rgba8).unwrap();
        assert!(ark_desktop::assets::local_image(&file).is_some());
        let page = Paper::layout_at(
            "Box\n  image: Blå.webp\n  image height: 10\n",
            Some(&dir.join("page.layout")),
            None,
        );
        assert!(page.pdf("Blå").is_ok(), "{:?}", page.issues);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn local_image_and_searchable_caption_share_preview_and_pdf() {
        let dir = std::env::temp_dir().join(format!("folio-images-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let name = dir.join("My Logo.png");
        let document = dir.join("notes.layout");
        image::save_buffer(
            &name,
            &[255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255],
            4,
            1,
            image::ColorType::Rgb8,
        )
        .unwrap();
        let src = "Box\n  image: My Logo.png\n  image height: 30\n  align: right\n\nLogo caption";
        let p = Paper::layout_at(src, Some(&document), None);
        assert!(p.issues.is_empty(), "{:?}", p.issues);
        let bitmap = p.preview(840);
        assert_eq!(bitmap[(100, 125)], Color32::WHITE);
        assert_eq!(bitmap[(730, 125)], Color32::BLUE);
        let painted = Paper::layout_at(
            &src.replace("Box", "Box\n  fill: mint\n  border: navy\n  accent: gold"),
            Some(&document),
            Some(&p),
        );
        assert!(painted.issues.is_empty());
        let (a, b) = (&p.blocks[0], &painted.blocks[0]);
        assert_eq!(a.frame.rect, b.frame.rect);
        assert_eq!(a.frame.image.reserve, b.frame.image.reserve);
        assert_eq!((a.lines[0].x, a.lines[0].y), (b.lines[0].x, b.lines[0].y));
        assert_eq!(painted.preview(840)[(730, 125)], Color32::BLUE);
        let bytes = p.pdf("Photo").unwrap();
        assert!(crate::native::pdfkit::pdf_page_text(&bytes, 0).contains("Logo caption"));
        assert!(String::from_utf8_lossy(&bytes).contains("/Image"));
        let cover = Paper::layout_at(
            &src.replace("align: right", "fit: cover"),
            Some(&document),
            Some(&p),
        );
        assert_ne!(cover.preview(840)[(100, 125)], Color32::WHITE);
        assert_eq!(
            p.images.files[&name].1.as_ptr(),
            cover.images.files[&name].1.as_ptr()
        );
        let wide = Paper::layout_at(
            &format!("Defaults\n  paper: A5\n  orientation: landscape\n{src}"),
            Some(&document),
            Some(&p),
        );
        assert_eq!(wide.preview(840)[(730, 125)], Color32::BLUE);
        let pdf = wide.pdf("Landscape photo").unwrap();
        assert!(crate::native::pdfkit::pdf_page_text(&pdf, 0).contains("Logo caption"));
        // A quarter turn puts the photo on the right. Straightening its
        // caption must leave every pixel on that side unchanged.
        let turned = src.replace("Box", "Box\n  size: 100, 70\n  rotation: 90");
        let sideways = Paper::layout_at(&turned, Some(&document), Some(&p));
        let level = Paper::layout_at(
            &turned.replace("Box", "Box\n  text rotation: upright"),
            Some(&document),
            Some(&sideways),
        );
        assert!(sideways.issues.is_empty() && level.issues.is_empty());
        let (a, b) = (sideways.preview(840), level.preview(840));
        assert_ne!(a.pixels(), b.pixels());
        assert_eq!(a[(101 * 4, 84 * 4)], Color32::BLUE);
        for y in 18 * 4..88 * 4 {
            let start = y * 840 + 86 * 4;
            assert_eq!(
                a.pixels()[start..start + 128],
                b.pixels()[start..start + 128]
            );
        }
        let bytes = level.pdf("Rotated photo").unwrap();
        assert!(crate::native::pdfkit::pdf_page_text(&bytes, 0).contains("Logo caption"));
        fs::remove_file(&name).unwrap();
        let missing = Paper::layout_at(src, Some(&document), Some(&p));
        assert_eq!(missing.issues[0].line, 2);
        assert!(missing.pdf("Lost").is_err());
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn image_alternatives_preserve_the_page_and_searchable_caption() {
        let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sample.layout");
        for opacity in ["100%", "70%"] {
            for caption in ["", "Logo **caption**"] {
                let src = format!(
                    "Box\n  opacity: {opacity}\n  image: Linje Layout.png\n  image height: 20\n\n{caption}"
                );
                let original = Paper::layout_at(&src, Some(&doc), None);
                let bitmap = original.preview(320);
                for (prop, label) in [
                    ("", None),
                    ("\n  image decorative: yes", None),
                    ("\n  image alt: Blå båt: øst", Some("Blå båt: øst")),
                ] {
                    let paper = Paper::layout_at(
                        &src.replace("Linje Layout.png", &format!("Linje Layout.png{prop}")),
                        Some(&doc),
                        Some(&original),
                    );
                    assert!(paper.issues.is_empty(), "{:?}", paper.issues);
                    assert_eq!(paper.preview(320).pixels(), bitmap.pixels());
                    let bytes = paper.pdf("Photo").unwrap();
                    if !caption.is_empty() {
                        let text = crate::native::pdfkit::pdf_page_text(&bytes, 0);
                        assert!(text.contains("Logo caption"), "{prop}, {opacity}, {text:?}");
                    }
                    let pdf = lopdf::Document::load_mem(&bytes).unwrap();
                    let figures: Vec<_> = pdf
                        .objects
                        .values()
                        .filter_map(|o| o.as_dict().ok())
                        .filter(|d| {
                            d.get(b"S").and_then(lopdf::Object::as_name).ok() == Some(b"Figure")
                        })
                        .map(|d| lopdf::decode_text_string(d.get(b"Alt").unwrap()).unwrap())
                        .collect();
                    let expected = label.map(str::to_owned);
                    assert_eq!(
                        figures,
                        expected.into_iter().collect::<Vec<_>>(),
                        "{prop}, {opacity}, {caption}"
                    );
                }
            }
        }
    }

    #[test]
    fn translucent_images_keep_separate_parent_entries_and_caption_order() {
        let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sample.layout");
        let mut src = String::from("# Heading\n");
        for choice in [
            "image alt: East",
            "image decorative: yes",
            "image alt: West",
        ] {
            src.push_str(&format!("\nBox\n  opacity: 70%\n  image: Linje Layout.png\n  {choice}\n  image height: 15\n\nSame caption\n"));
        }
        let paper = Paper::layout_at(&src, Some(&doc), None);
        let bytes = paper.pdf("Photos").unwrap();
        let pdf = lopdf::Document::load_mem(&bytes).unwrap();
        let tree = pdf
            .catalog()
            .unwrap()
            .get_deref(b"StructTreeRoot", &pdf)
            .unwrap()
            .as_dict()
            .unwrap();
        let nums = tree
            .get_deref(b"ParentTree", &pdf)
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"Nums")
            .unwrap()
            .as_array()
            .unwrap();
        let mut ids = Vec::new();
        for (figure, obj) in &pdf.objects {
            let Ok(tag) = obj.as_dict() else { continue };
            if tag.get(b"S").and_then(lopdf::Object::as_name).ok() != Some(b"Figure") {
                continue;
            }
            let k = tag.get(b"K").unwrap().as_dict().unwrap();
            let form = k.get_deref(b"Stm", &pdf).unwrap().as_stream().unwrap();
            let key = form.dict.get(b"StructParents").unwrap();
            let parents = nums
                .as_chunks::<2>()
                .0
                .iter()
                .find(|pair| &pair[0] == key)
                .unwrap()[1]
                .as_array()
                .unwrap();
            let id = k.get(b"MCID").unwrap().as_i64().unwrap() as usize;
            assert_eq!(parents[id].as_reference().unwrap(), *figure);
            ids.push(id);
        }
        ids.sort_unstable();
        assert_eq!(ids, [1, 3]);
        assert_eq!(
            crate::native::pdfkit::pdf_page_text(&bytes, 0)
                .matches("Same caption")
                .count(),
            3
        );
    }

    #[test]
    fn invalid_image_alternatives_block_export() {
        for src in [
            "Box\n  image alt: Boat",
            "Defaults\n  image decorative: yes",
            "Style Hero\n  image alt: Boat",
            "Box\n  image: a.jpg\n  image alt:  ",
            "Box\n  image: a.jpg\n  image decorative: no",
            "Box\n  image: a.jpg\n  image decorative: yes\n  image alt: Boat",
            "Box\n  image: a.jpg\n  image alt: Boat\n  image alt: Car",
        ] {
            let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sample.layout");
            let paper =
                Paper::layout_at(&src.replace("a.jpg", "Linje Layout.png"), Some(&doc), None);
            assert!(!paper.issues.is_empty(), "{src}");
        }
    }

    #[test]
    fn malformed_unresolved_and_external_images_block_export() {
        for name in [
            "../other.png",
            "/tmp/file.png",
            "https://example.com/photo.png",
            "Cargo.toml",
            "missing.jpg",
        ] {
            let src = format!("Box\n  image: {name}");
            assert!(
                Paper::layout_at(&src, Some(Path::new("here.layout")), None)
                    .pdf("Invalid")
                    .is_err()
            );
        }
        assert!(
            Paper::layout("Box\n  image: file.png")
                .pdf("Untitled")
                .is_err()
        );
        assert!(
            Paper::layout("Defaults\n  image: file.png")
                .pdf("Invalid")
                .is_err()
        );
        assert!(decode(b"\xff\xd8\xffcorrupt").is_err());
    }
}
