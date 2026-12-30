//! Keep Writer's Markdown parsing and diagram diagnostics at the product boundary.
pub use ark_desktop::docx::Package;
use ark_desktop::{document::Document, markdown, remote_images::ImageSet};
use std::io;

#[cfg(test)]
mod tests;

pub fn export(
    doc: &Document,
    default_language: Option<&str>,
    remote: &ImageSet,
) -> io::Result<Package> {
    let blocks = markdown::parse_shared(&doc.text, doc.path.as_deref());
    if let Some(notice) = markdown::DiagramNotice::first(&blocks, &doc.text) {
        return Err(io::Error::other(notice.message));
    }
    ark_desktop::docx::export(
        ark_desktop::native::Product::Linje,
        doc,
        &blocks,
        default_language,
        Some(remote),
    )
}
