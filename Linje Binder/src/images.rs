// Permission belongs to this open folder (or one temporary batch). Workers
// receive only pixels from completed requests, never a network client.
use super::*;
use crate::locale::{pick as tr, tr_format};
use ark_desktop::{
    assets::{RemoteImages as _, Status},
    markdown::{self, BlockKind, ImageSource},
    remote_images::RemoteImages,
};

pub fn addresses(doc: &ark_desktop::document::Document, path: &Path) -> Vec<String> {
    if !doc.text.contains('!')
        || !doc
            .text
            .as_bytes()
            .windows(6)
            .any(|s| s.eq_ignore_ascii_case(b"https:"))
    {
        return vec![];
    }
    let blocks = markdown::parse_shared(&doc.text, Some(path));
    urls(&blocks)
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub fn urls(blocks: &[markdown::Block]) -> impl Iterator<Item = &String> {
    blocks.iter().flat_map(|block| {
        let cells = match &block.kind {
            BlockKind::TableRow { cells, .. } => cells.as_slice(),
            _ => &[],
        };
        block
            .spans
            .iter()
            .chain(cells.iter().flatten())
            .filter_map(|span| match &span.image {
                Some(ImageSource::Remote(url)) => Some(url),
                _ => None,
            })
    })
}

pub fn notice<'a>(
    ui: &mut egui::Ui,
    images: &RemoteImages,
    urls: impl Iterator<Item = &'a String>,
) -> Vec<String> {
    let mut failed = 0;
    let mut blocked = 0;
    let mut loading = false;
    let mut unique = BTreeSet::new();
    for url in urls {
        if !unique.insert(url) {
            continue;
        }
        match images.status(url) {
            Status::Failed => failed += 1,
            Status::Blocked => blocked += 1,
            Status::Loading => loading = true,
            Status::Loaded => {}
        }
    }
    let modal = ui
        .stack()
        .iter()
        .any(|s| s.kind() == Some(egui::UiKind::Modal));
    let notice = |ui: &mut egui::Ui, message: &str| {
        if modal {
            ark_desktop::dialog::report_error(ui, message);
        } else {
            ui.label(message);
        }
    };
    let load = tr("Load External Images", "Last eksterne bilder");
    if loading && !modal {
        ui.label(tr("Loading external images…", "Laster eksterne bilder…"));
    }
    if failed > 0 {
        notice(
            ui,
            &tr_format!(
                "External images unavailable · {failed}. Check the direct HTTPS addresses.",
                "Eksterne bilder utilgjengelige · {failed}. Sjekk de direkte HTTPS-adressene."
            ),
        );
    }
    let external = !unique.is_empty();
    let missing = if blocked > 0 && !loading {
        images.missing(unique.into_iter())
    } else {
        Vec::new()
    };
    if blocked > 0 && !loading && missing.is_empty() {
        notice(
            ui,
            tr(
                "Image limit reached. Reopen this folder or use a smaller batch.",
                "Bildegrensen er nådd. Åpne mappen på nytt eller velg færre filer.",
            ),
        );
    }
    if missing.is_empty() {
        // Keep the same header slot while image requests finish.
        if modal && external {
            ui.add_enabled(false, egui::Button::new(load));
        }
        return vec![];
    }
    notice(
        ui,
        &tr_format!(
            "External images blocked · {blocked}",
            "Eksterne bilder blokkert · {blocked}"
        ),
    );
    if ui.button(load).clicked() {
        let hosts = missing
            .iter()
            .filter_map(|s| {
                s.split_once("://")?
                    .1
                    .split(['/', '?', '#'])
                    .next()?
                    .rsplit('@')
                    .next()
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(", ");
        if native::confirm_studio_images(missing.len(), &hosts) {
            return missing;
        }
    }
    vec![]
}

impl Studio {
    pub fn image_session(&self) -> &RemoteImages {
        if self.batch.is_some() {
            &self.batch_images
        } else {
            &self.images
        }
    }
    pub fn request_images(&mut self, ctx: &Context, urls: Vec<String>) {
        if !urls.is_empty() {
            let session = if self.batch.is_some() {
                &mut self.batch_images
            } else {
                &mut self.images
            };
            session.load(urls, ctx);
        }
    }
    pub fn poll_images(&mut self, ctx: &Context) {
        let batch = self.batch.is_some();
        if !batch {
            self.batch_images = RemoteImages::default();
        }
        let changed = self.images.poll(ctx);
        if changed {
            let set = self.images.snapshot();
            for e in &mut self.library.entries {
                e.attach_images(&set);
            }
            self.refresh_preview();
        }
        let updated = if let Some(b) = &mut self.batch {
            let changed = self.batch_images.poll(ctx);
            if changed {
                let set = self.batch_images.snapshot();
                for e in &mut b.entries {
                    e.attach_images(&set);
                }
            }
            changed
        } else {
            changed
        };
        if !updated {
            return;
        }
        let images = self.image_session().snapshot();
        match &mut self.panel {
            Some(Panel::Review { preview, ready, .. }) => {
                for source in ready {
                    source.images = images.clone();
                }
                if let Some(p) = preview {
                    p.reload = true;
                }
            }
            Some(Panel::Export {
                preview: Some(p), ..
            }) => p.reload = true,
            _ => {}
        }
    }
}

// The Markdown digest already binds the links. Hash their contents in reading
// order, without incorporating device names, absolute paths or timestamps.
pub fn approval_images(
    doc: &ark_desktop::document::Document,
    source: &Source,
) -> std::io::Result<Option<[u8; 32]>> {
    use ark_desktop::{assets, file_io};
    use sha2::{Digest, Sha256};
    use std::io;
    if !doc.text.contains('!') {
        return Ok(None);
    }
    let blocks = markdown::parse_shared(&doc.text, Some(&source.path));
    let mut hash = Sha256::new();
    let mut cache = std::collections::HashMap::new();
    let mut found = false;
    for block in blocks.iter() {
        let cells = match &block.kind {
            BlockKind::TableRow { cells, .. } => cells.as_slice(),
            _ => &[],
        };
        for image in block
            .spans
            .iter()
            .chain(cells.iter().flatten())
            .filter_map(|s| s.image.as_ref())
        {
            found = true;
            let missing = || {
                io::Error::other(tr(
                    "Restore missing or unreadable images before approval.",
                    "Gjenopprett manglende eller uleselige bilder før godkjenning.",
                ))
            };
            match image {
                ImageSource::Local(path) => {
                    if !cache.contains_key(path) {
                        ark_desktop::mcp::check_asset(path)?;
                        assets::local_image(path).ok_or_else(missing)?;
                        let digest = file_io::revision(&path.canonicalize()?)?
                            .content_digest()
                            .ok_or_else(missing)?;
                        cache.insert(path, digest);
                    }
                    hash.update(cache[path]);
                }
                ImageSource::Remote(url) => {
                    hash.update(source.images.fingerprint(url).ok_or_else(|| {
                        io::Error::other(tr(
                            "Load external images before approval.",
                            "Last inn eksterne bilder før godkjenning.",
                        ))
                    })?)
                }
                ImageSource::Unavailable => return Err(missing()),
            }
        }
    }
    Ok(found.then(|| hash.finalize().into()))
}
