//! Local MCP over stdio. Each process serves one client in its launch directory.
mod documents;
mod elements;
mod layout;
mod patch;
mod tools;

use ark_desktop::mcp::Server;
fn server() -> Server {
    Server {
        name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        instructions: "Linje Layout creates editable page designs and searchable PDFs. Write the requested text and layout as .layout source. Call guide for syntax and templates. Reuse styles and shared values. Use native boxes, rows and layers. \
            Use inspect_document for IDs, get_layout for geometry, measure_text for fit and patch_document for revision-checked edits. Validate and preview, save_document for editable output, then export_pdf using the saved path and revision.",
        catalog: tools::catalog(),
        call: documents::call,
    }
}
pub fn serve() -> std::io::Result<()> {
    server().serve()
}
#[cfg(test)]
mod tests;
