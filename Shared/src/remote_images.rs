// The document only supplies the address. Each request starts after the user
// reviews the document's external images, and redirects require a new address.
use crate::assets::{self, Bitmap};
use eframe::egui;
use std::sync::{Arc, mpsc};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Instant,
};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos::Fetch;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::Fetch;
pub fn valid_address(address: &str) -> bool {
    #[cfg(windows)]
    return windows::allowed_url(address).is_some();
    #[cfg(target_os = "macos")]
    return macos::valid_address(address);
}

const MAX_DOWNLOAD: usize = 12 * 1024 * 1024;
const MAX_DECODED: usize = 64 * 1024 * 1024;

use crate::assets::{RemoteImages as ImageProvider, Status};
// Workers only share immutable pixels. Native graphics objects and network
// requests stay on the thread that created them.
#[derive(Clone, Default)]
pub struct ImageSet(Arc<HashMap<String, Pixels>>);
#[cfg(target_os = "macos")]
type Pixels = (usize, usize, Arc<Vec<u8>>);
#[cfg(windows)]
type Pixels = Bitmap;
impl ImageSet {
    fn insert(&mut self, address: String, image: image::DynamicImage) {
        #[cfg(target_os = "macos")]
        let pixels = (
            image.width() as usize,
            image.height() as usize,
            Arc::new(image.into_rgba8().into_raw()),
        );
        #[cfg(windows)]
        let pixels = assets::graphics_image(image);
        Arc::make_mut(&mut self.0).insert(address, pixels);
    }
    /// Fingerprint only pixels already loaded with the user's permission.
    pub fn fingerprint(&self, url: &str) -> Option<[u8; 32]> {
        use sha2::{Digest, Sha256};
        #[cfg(target_os = "macos")]
        let (w, h, rgba) = {
            let (w, h, data) = self.0.get(url)?;
            (*w as u32, *h as u32, data.as_slice())
        };
        #[cfg(windows)]
        let (w, h, rgba) = {
            let img = self.0.get(url)?;
            (img.width(), img.height(), img.as_raw().as_slice())
        };
        Some(
            Sha256::new()
                .chain_update(w.to_le_bytes())
                .chain_update(h.to_le_bytes())
                .chain_update(rgba)
                .finalize()
                .into(),
        )
    }
    pub fn contains(&self, url: &str) -> bool {
        self.0.contains_key(url)
    }
}
impl ImageProvider for ImageSet {
    fn image(&self, address: &str) -> Option<Bitmap> {
        #[cfg(target_os = "macos")]
        return self
            .0
            .get(address)
            .map(|(w, h, bytes)| assets::rgba_image(*w, *h, bytes.clone()));
        #[cfg(windows)]
        self.0.get(address).cloned()
    }
    fn status(&self, address: &str) -> Status {
        if self.contains(address) {
            Status::Loaded
        } else {
            Status::Blocked
        }
    }
}

#[derive(Default)]
pub struct RemoteImages {
    images: ImageSet,
    used: usize,
    // Metadata stays while editing, including for unsuccessful requests.
    attempted: HashSet<String>,
    queue: VecDeque<String>,
    active: Vec<Fetch>,
}

impl ImageProvider for RemoteImages {
    fn image(&self, address: &str) -> Option<Bitmap> {
        self.images.image(address)
    }

    fn status(&self, address: &str) -> Status {
        if self.images.contains(address) {
            Status::Loaded
        } else if self.active.iter().any(|fetch| fetch.address == address)
            || self.queue.iter().any(|queued| queued == address)
        {
            Status::Loading
        } else if self.attempted.contains(address) {
            Status::Failed
        } else {
            Status::Blocked
        }
    }
}
impl RemoteImages {
    pub fn snapshot(&self) -> ImageSet {
        self.images.clone()
    }
    pub fn loading(&self) -> bool {
        !self.active.is_empty() || !self.queue.is_empty()
    }

    pub fn missing<'a>(&self, addresses: impl Iterator<Item = &'a String>) -> Vec<String> {
        let mut unique = HashSet::new();
        addresses
            .filter(|address| {
                unique.insert(address.as_str()) && !self.attempted.contains(address.as_str())
            })
            .take(16usize.saturating_sub(self.attempted.len()))
            .cloned()
            .collect()
    }

    pub fn load(&mut self, addresses: Vec<String>, ctx: &egui::Context) {
        self.attempted.extend(addresses.iter().cloned());
        self.queue.extend(addresses);
        ctx.request_repaint();
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let mut changed = false;
        let now = Instant::now();
        self.active.retain(|request| {
            let image = match request.result.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) if now < request.deadline => return true,
                _ => None,
            };
            changed = true;
            if let Some(image) = image {
                let bytes = image.width() as usize * image.height() as usize * 4;
                if self.used + bytes <= MAX_DECODED {
                    self.images.insert(request.address.clone(), image);
                    self.used += bytes;
                }
            }
            false
        });
        while self.active.len() < 2 {
            let Some(address) = self.queue.pop_front() else {
                break;
            };
            if let Some(request) = Fetch::start(address, ctx) {
                self.active.push(request);
            } else {
                changed = true;
            }
        }
        if let Some(deadline) = self.active.iter().map(|request| request.deadline).min() {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        }
        changed
    }
}

#[cfg(feature = "pdf-tests")]
impl ImageSet {
    pub fn fixture(address: &str) -> Self {
        let mut images = Self::default();
        images.insert(
            address.into(),
            image::load_from_memory(include_bytes!("../assets/Writer.png")).unwrap(),
        );
        images
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovering_addresses_never_starts_a_download() {
        let mut session = RemoteImages::default();
        let addresses = (0..24)
            .map(|i| format!("https://example.org/{i}"))
            .collect::<Vec<_>>();
        let missing = session.missing(addresses.iter().chain(&addresses));
        assert_eq!(missing.len(), 16);
        assert!(!session.loading());
        assert!(matches!(session.status(&missing[0]), Status::Blocked));
        let before = session.snapshot();
        session
            .images
            .insert(missing[0].clone(), image::DynamicImage::new_rgba8(43, 67));
        let after = session.snapshot();
        assert!(before.image(&missing[0]).is_none());
        assert!(after.image(&missing[1]).is_none());
        let size = std::thread::spawn(move || after.image(&missing[0]).unwrap().width())
            .join()
            .unwrap();
        assert_eq!(size, 43);
    }
}
