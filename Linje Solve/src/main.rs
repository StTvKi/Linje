#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod editor;
mod window;
use ark_desktop::*;
use native::Product;
const APP_ICON: &[u8] = include_bytes!("../assets/Linje Solve.png");
const PRODUCT: Product = Product::Tall;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--mcp")) {
        return Ok(editor::assistant::serve()?);
    }
    desktop::run(PRODUCT, APP_ICON, window::NotebookWindow::new)
}
