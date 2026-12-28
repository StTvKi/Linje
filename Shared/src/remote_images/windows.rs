use std::{
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use super::MAX_DOWNLOAD;
use crate::assets;
use eframe::egui;
use image::{DynamicImage, ImageReader};
pub(super) struct Fetch {
    pub(super) address: String,
    pub(super) result: mpsc::Receiver<Option<DynamicImage>>,
    pub(super) deadline: Instant,
    cancelled: Arc<AtomicBool>,
}
impl Drop for Fetch {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}
pub(super) fn allowed_url(address: &str) -> Option<url::Url> {
    let url = url::Url::parse(address).ok()?;
    (url.scheme() == "https"
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}
fn download(url: url::Url, cancelled: &AtomicBool) -> Option<DynamicImage> {
    use std::io::Read;
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(25)))
        .build()
        .into();
    if cancelled.load(Ordering::Relaxed) {
        return None;
    }
    let mut response = agent.get(url.as_str()).call().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut input = response.body_mut().as_reader();
    let mut data = Vec::new();
    let mut buf = [0; 16384];
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        let n = input.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        if data.len() + n > MAX_DOWNLOAD {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
    }
    assets::read_image(
        ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .ok()?,
    )
}
impl Fetch {
    pub(super) fn start(address: String, ctx: &egui::Context) -> Option<Self> {
        let url = allowed_url(&address)?;
        let (sender, result) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .spawn(move || {
                let image = download(url, &flag);
                if sender.send(image).is_ok() {
                    ctx.request_repaint();
                }
            })
            .ok()?;
        Some(Self {
            address,
            result,
            deadline: Instant::now() + Duration::from_secs(25),
            cancelled,
        })
    }
}
#[test]
fn only_credential_free_https_is_allowed() {
    for bad in [
        "http://example.org",
        "file:///C:/private",
        "https://a:b@example.org/",
    ] {
        assert!(allowed_url(bad).is_none());
    }
    assert!(allowed_url("https://example.org/a.png").is_some());
}
