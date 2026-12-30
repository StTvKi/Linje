pub mod about;
pub mod assets;
pub mod assist;
pub mod autosave;
pub mod calculations;
mod calendar;
pub mod chrome;
pub mod companion;
#[cfg(feature = "pdf-covers")]
pub mod cover;
pub mod desktop;
pub mod diagnostics;
pub mod dialog;
pub mod document;
mod document_style;
pub mod docx;
pub mod export;
pub mod file_io;
pub mod fonts;
mod footnotes;
pub mod guide;
pub mod history;
pub mod locale;
pub mod markdown;
pub mod math;
pub mod mcp;
pub mod mermaid;
pub mod native;
pub mod page_layout;
pub mod paper;
pub mod pdf;
#[cfg(all(windows, feature = "pdf-preview"))]
pub mod pdf_preview;
pub mod platform;
pub mod preferences;
pub mod preview;
pub mod recent;
#[cfg(feature = "remote-images")]
pub mod remote_images;
pub mod shortcuts;
pub mod sidebar;
mod syntax;
pub mod toolbar;
pub mod window;
pub mod writing;
pub mod zip_store;

use ark_core::{calculation, sheet, table};
use eframe::egui::{self, Color32};

pub use desktop::{Action, capture_window, dispatch_edit, wheel_zoom, windows_shortcuts};
pub use desktop::{MAX_ZOOM, MIN_ZOOM, ZOOM_STEP, paint_line_numbers};
pub use footnotes::resolve as resolve_footnotes;
pub use page_layout::margin_inputs;

pub const READING_HEIGHT: f32 = 0.3;

pub fn secondary_ink(ui: &egui::Ui) -> Color32 {
    chrome::color("secondary", ui.visuals().dark_mode)
}
