#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod assistant;
mod batch;
mod batch_window;
mod docx;
mod editor;
mod element_editor;
mod guide;
mod portable;
mod preferences;
mod spelling;
mod table_editor;
mod templates;
mod toolbar;
use ark_core::{calculation, sheet};
use ark_desktop::*;
use native::Product;
const APP_ICON: &[u8] = include_bytes!("../../Shared/assets/Writer.png");
const PRODUCT: Product = Product::Linje;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--mcp")) {
        return Ok(assistant::serve()?);
    }
    #[cfg(target_os = "macos")]
    let create = editor::windows::Application::new;
    #[cfg(windows)]
    let create = editor::Editor::new;
    desktop::run(PRODUCT, APP_ICON, create)
}
