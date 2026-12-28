use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(target_os = "macos")]
use core_graphics::{color_space::CGColorSpace, data_provider::CGDataProvider, image::CGImage};
#[cfg(target_os = "macos")]
pub type Bitmap = CGImage;
#[cfg(windows)]
pub type Bitmap = Arc<image::RgbaImage>;
use image::{DynamicImage, ImageDecoder, ImageReader};

use crate::file_io::{self, Revision};
use crate::locale::{pick as tr, tr_format};

const CACHE_BYTES: usize = 64 * 1024 * 1024;
// Local Markdown images can use a larger transient decode buffer. Only the
// reduced pixels enter the cache, preview and exports.
const LOCAL_BYTES: u64 = 256 * 1024 * 1024;
const LOCAL_EDGE: u32 = 16384;
const OUTPUT_EDGE: u32 = 4096;

struct CachedImage {
    path: PathBuf,
    revision: Revision,
    image: Result<LocalImage, String>,
    bytes: usize,
}

thread_local! {
    static LOCAL: RefCell<VecDeque<CachedImage>> = const { RefCell::new(VecDeque::new()) };
}

pub enum Status {
    Blocked,
    Loading,
    Failed,
    Loaded,
}

pub trait RemoteImages {
    fn image(&self, address: &str) -> Option<Bitmap>;
    fn status(&self, address: &str) -> Status;
}

pub fn read_image<R: std::io::BufRead + std::io::Seek>(
    reader: ImageReader<R>,
) -> Option<DynamicImage> {
    // Keep the original stricter budget for downloads and PDF previews.
    decode(reader, 8192, CACHE_BYTES as u64).ok()
}

fn decode<R: std::io::BufRead + std::io::Seek>(
    mut reader: ImageReader<R>,
    edge: u32,
    bytes: u64,
) -> Result<DynamicImage, String> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(edge);
    limits.max_image_height = Some(edge);
    limits.max_alloc = Some(bytes);
    reader.limits(limits);
    let too_large = || {
        let mib = bytes / (1024 * 1024);
        tr_format!(
            "Image exceeds the decode limit ({edge} px per side or {mib} MiB). Reduce its dimensions.",
            "Bildet overskrider grensen på {edge} piksler per side eller {mib} MiB dekodet. Reduser størrelsen."
        )
    };
    let problem = |error| match error {
        image::ImageError::Limits(_) => too_large(),
        image::ImageError::Unsupported(_) => tr(
            "Unsupported image format. Use PNG, JPEG or WebP.",
            "Ustøttet bildeformat. Bruk PNG, JPEG eller WebP.",
        )
        .to_owned(),
        _ => tr(
            "Cannot decode the image. Check for a damaged or incomplete file.",
            "Kan ikke lese bildet. Sjekk om filen er skadet eller ufullstendig.",
        )
        .to_owned(),
    };
    let decoder = reader.into_decoder().map_err(problem)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > bytes / 4 || decoder.total_bytes() > bytes {
        return Err(too_large());
    }
    DynamicImage::from_decoder(decoder).map_err(problem)
}

#[cfg(target_os = "macos")]
pub fn graphics_image(image: DynamicImage) -> CGImage {
    let bitmap = image.into_rgba8();
    let (width, height) = (bitmap.width() as usize, bitmap.height() as usize);
    rgba_image(width, height, Arc::new(bitmap.into_raw()))
}

#[cfg(target_os = "macos")]
pub(crate) fn rgba_image(width: usize, height: usize, bytes: Arc<Vec<u8>>) -> CGImage {
    let provider = CGDataProvider::from_buffer(bytes);
    // The decoded bitmap has straight (unpremultiplied) alpha in RGBA order.
    CGImage::new(
        width,
        height,
        8,
        32,
        width * 4,
        &CGColorSpace::create_device_rgb(),
        3,
        &provider,
        true,
        0,
    )
}
#[cfg(windows)]
pub fn graphics_image(image: DynamicImage) -> Bitmap {
    Arc::new(image.into_rgba8())
}

#[derive(Clone)]
pub struct LocalImage {
    pub bitmap: Bitmap,
    pub original_size: [u32; 2],
    pub revision: Revision,
}

impl LocalImage {
    pub fn thumbnail(&self) -> eframe::egui::ColorImage {
        let [w, h] = self.size();
        #[cfg(target_os = "macos")]
        let data = self.bitmap.data();
        #[cfg(target_os = "macos")]
        let pixels = data.bytes();
        #[cfg(windows)]
        let pixels = self.bitmap.as_raw().as_slice();
        let rgba = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(w, h, pixels)
            .expect("local bitmap contains RGBA pixels");
        let ratio = (900. / w.max(h) as f32).min(1.);
        let width = ((w as f32 * ratio).round() as u32).max(1);
        let height = ((h as f32 * ratio).round() as u32).max(1);
        let thumb = image::imageops::thumbnail(&rgba, width, height);
        eframe::egui::ColorImage::from_rgba_unmultiplied(
            [width as usize, height as usize],
            thumb.as_raw(),
        )
    }

    pub fn size(&self) -> [u32; 2] {
        #[cfg(target_os = "macos")]
        return [self.bitmap.width() as u32, self.bitmap.height() as u32];
        #[cfg(windows)]
        return [self.bitmap.width(), self.bitmap.height()];
    }
}

pub fn local_image(path: &Path) -> Option<Bitmap> {
    load_local_image(path).ok().map(|image| image.bitmap)
}

pub fn load_local_image(path: &Path) -> Result<LocalImage, String> {
    let problem = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::NotFound => {
            tr("Image file not found.", "Finner ikke bildefilen.").to_owned()
        }
        std::io::ErrorKind::PermissionDenied => tr(
            "Permission denied reading image.",
            "Mangler lesetilgang til bildet.",
        )
        .to_owned(),
        _ => error.to_string(),
    };
    crate::mcp::check_asset(path).map_err(problem)?;
    let path = path.canonicalize().map_err(problem)?;
    let revision = file_io::image_revision(&path).map_err(problem)?;
    LOCAL.with_borrow_mut(|cache| {
        if let Some(index) = cache
            .iter()
            .position(|entry| entry.path == path && entry.revision == revision)
        {
            let entry = cache.remove(index).unwrap();
            let image = entry.image.clone();
            cache.push_front(entry);
            return image;
        }
        let image = (|| {
            let reader = ImageReader::new(std::io::BufReader::new(
                file_io::open_regular(&path).map_err(problem)?,
            ))
            .with_guessed_format()
            .map_err(problem)?;
            let decoded = decode(reader, LOCAL_EDGE, LOCAL_BYTES)?;
            let original_size = [decoded.width(), decoded.height()];
            let scaled = if decoded.width().max(decoded.height()) > OUTPUT_EDGE {
                decoded.thumbnail(OUTPUT_EDGE, OUTPUT_EDGE)
            } else {
                decoded
            };
            Ok(LocalImage {
                bitmap: graphics_image(scaled),
                original_size,
                revision: revision.clone(),
            })
        })();
        let bytes = image.as_ref().map_or(0, |im| {
            let [w, h] = im.size();
            w as usize * h as usize * 4
        });
        let result = image.clone();
        cache.retain(|entry| entry.path != path);
        cache.push_front(CachedImage {
            path,
            revision,
            image,
            bytes,
        });
        let mut used = cache.iter().map(|entry| entry.bytes).sum::<usize>();
        while cache.len() > 32 || used > CACHE_BYTES {
            used -= cache.pop_back().unwrap().bytes;
        }
        result
    })
}

/// Encode just the decoded pixels of a local or approved remote image.
/// The original file can contain unrelated metadata, including GPS coordinates.
pub fn bitmap_png(image: &Bitmap) -> std::io::Result<Vec<u8>> {
    use image::{ImageEncoder, codecs::png::PngEncoder};
    #[cfg(target_os = "macos")]
    let data = image.data();
    #[cfg(target_os = "macos")]
    let (width, height, pixels) = (image.width() as u32, image.height() as u32, data.bytes());
    #[cfg(windows)]
    let (width, height, pixels) = (image.width(), image.height(), image.as_raw().as_slice());
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(pixels, width, height, image::ExtendedColorType::Rgba8)
        .map_err(std::io::Error::other)?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_images_scale_in_memory_and_report_the_reason_for_rejection() {
        let path = std::env::temp_dir().join(format!("Linje ø {} test.png", std::process::id()));
        let missing = load_local_image(&path).err().unwrap();
        image::RgbImage::new(10000, 50).save(&path).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_len(33 * 1024 * 1024).unwrap();
        let loaded = load_local_image(&path).unwrap();
        assert_eq!(loaded.original_size, [10000, 50]);
        assert_eq!((loaded.bitmap.width(), loaded.bitmap.height()), (4096, 20));
        assert_eq!(file_io::image_revision(&path).unwrap(), loaded.revision);
        file.set_len(128 * 1024 * 1024 + 1).unwrap();
        drop(file);
        assert!(load_local_image(&path).err().unwrap().contains("128 MiB"));
        image::RgbImage::new(LOCAL_EDGE + 1, 1).save(&path).unwrap();
        assert!(load_local_image(&path).err().unwrap().contains("256 MiB"));
        std::fs::write(&path, b"invalid format").unwrap();
        let format = load_local_image(&path).err().unwrap();
        assert!(format.contains("WebP"));
        std::fs::write(&path, b"\x89PNG\r\n\x1a\n").unwrap();
        let broken = load_local_image(&path).err().unwrap();
        assert_ne!(missing, broken);
        assert_ne!(format, broken);
        std::fs::remove_file(path).unwrap();
    }
}
