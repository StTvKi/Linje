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

const CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

struct CachedImage {
    path: PathBuf,
    revision: Revision,
    image: Option<Bitmap>,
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
    mut reader: ImageReader<R>,
) -> Option<DynamicImage> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(CACHE_BYTES as u64);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if pixels * 4 > CACHE_BYTES as u64 || decoder.total_bytes() > CACHE_BYTES as u64 {
        return None;
    }
    DynamicImage::from_decoder(decoder).ok()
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

pub fn local_image(path: &Path) -> Option<Bitmap> {
    crate::mcp::check_asset(path).ok()?;
    let path = path.canonicalize().ok()?;
    let revision = file_io::image_revision(&path).ok()?;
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
        let image = (path.metadata().ok()?.len() <= MAX_FILE_BYTES)
            .then(|| {
                ImageReader::open(&path)
                    .ok()?
                    .with_guessed_format()
                    .ok()
                    .and_then(read_image)
            })
            .flatten()
            .map(graphics_image);
        #[cfg(target_os = "macos")]
        let bytes = image
            .as_ref()
            .map_or(0, |image| image.width() * image.height() * 4);
        #[cfg(windows)]
        let bytes = image.as_ref().map_or(0, |image| {
            image.width() as usize * image.height() as usize * 4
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
