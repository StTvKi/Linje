//! Shared egui actions, zoom and window capture.
use crate::locale::pick as tr;
use crate::native;
use eframe::egui::{self, Key, Modifiers};
mod file_watch;
pub use file_watch::FileWatch;

pub fn wheel_zoom(events: &[egui::Event], zoom: f32) -> f32 {
    let mut steps = 0.0;
    for event in events {
        if let egui::Event::MouseWheel {
            unit,
            delta,
            modifiers,
            ..
        } = event
            && (modifiers.mac_cmd || modifiers.command)
        {
            steps += match unit {
                egui::MouseWheelUnit::Point => delta.y / 50.0,
                egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => delta.y,
            };
        }
    }
    if steps == 0. {
        return zoom;
    }
    (zoom * ZOOM_STEP.powf(steps)).clamp(MIN_ZOOM, MAX_ZOOM)
}

pub const ZOOM_STEP: f32 = 1.2;
pub const MIN_ZOOM: f32 = 0.05;
pub const MAX_ZOOM: f32 = 4.0;

pub use native::Action;

/// Match shortcuts on the key event itself. AltGr may look like Ctrl+Alt,
/// and the Alt state at the end of a frame can belong to a different key.
pub fn consume_windows_key(input: &mut egui::InputState, mods: Modifiers, key: Key) -> bool {
    let before = input.events.len();
    input.events.retain(|event| {
        !matches!(event, egui::Event::Key { key: k, modifiers, pressed: true, .. }
            if *k == key && !modifiers.alt && modifiers.matches_logically(mods))
    });
    input.events.len() != before
}

#[test]
fn altgr_does_not_trigger_or_swallow_neighboring_commands() {
    let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
    let press = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    for alt in [false, true] {
        let mut input = egui::InputState::default();
        input.modifiers.alt = alt;
        let altgr = ctrl | Modifiers::ALT;
        input.events = vec![
            press(Key::Num2, altgr),
            egui::Event::Text("@".into()),
            press(Key::E, altgr),
            press(Key::S, ctrl),
            press(Key::S, altgr),
        ];
        let commands: Vec<_> = windows_shortcuts()
            .filter_map(|(m, k, a)| consume_windows_key(&mut input, m, k).then_some(a))
            .collect();
        assert_eq!(commands, [Action::Save]);
        assert_eq!(
            input.events,
            [
                press(Key::Num2, altgr),
                egui::Event::Text("@".into()),
                press(Key::E, altgr),
                press(Key::S, altgr)
            ]
        );
    }
}

/// Common document commands. More specific combinations must be consumed first.
pub fn windows_shortcuts() -> impl Iterator<Item = (Modifiers, Key, Action)> {
    use Action::*;
    let ctrl = Modifiers::CTRL;
    [
        (ctrl | Modifiers::SHIFT, Key::S, SaveAs),
        (ctrl | Modifiers::SHIFT, Key::Comma, PageLayout),
        (ctrl | Modifiers::SHIFT, Key::G, FindPrevious),
        (ctrl, Key::N, New),
        (ctrl, Key::O, Open),
        (ctrl, Key::S, Save),
        (ctrl, Key::E, Export),
        (ctrl, Key::W, Close),
        (ctrl, Key::Comma, Preferences),
        (ctrl, Key::F, Find),
        (ctrl, Key::G, FindNext),
        (ctrl, Key::Num1, Markdown),
        (ctrl, Key::Num2, Split),
        (ctrl, Key::Num4, Diagnostics),
        (Modifiers::NONE, Key::F1, Help),
        (Modifiers::NONE, Key::F11, FullScreen),
    ]
    .into_iter()
}

pub fn dispatch_edit(ctx: &egui::Context, action: Action) {
    match action {
        Action::Cut => ctx.input_mut(|input| input.events.push(egui::Event::Cut)),
        Action::Copy => ctx.input_mut(|input| input.events.push(egui::Event::Copy)),
        Action::Paste => {
            if let Some(text) = native::clipboard() {
                ctx.input_mut(|input| input.events.push(egui::Event::Paste(text)));
            }
        }
        Action::Undo | Action::Redo | Action::SelectAll => {
            let key = if action == Action::SelectAll {
                Key::A
            } else {
                Key::Z
            };
            let modifiers = if action == Action::Redo {
                Modifiers::COMMAND | Modifiers::SHIFT
            } else {
                Modifiers::COMMAND
            };
            ctx.input_mut(|input| {
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                })
            });
        }
        _ => unreachable!("Expected an editing action"),
    }
}

pub fn capture_window(ctx: &egui::Context, path: &std::path::Path, frame: &mut u32) -> bool {
    let id = egui::Id::unique(("window-capture", path));
    if ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        return true;
    }
    *frame += 1;
    if *frame == 120 {
        let path = path.to_owned();
        let window = ctx.clone();
        ctx.request_screenshot(move |image| {
            if let Err(error) = image::save_buffer(
                path,
                image.as_raw(),
                image.width() as u32,
                image.height() as u32,
                image::ColorType::Rgba8,
            ) {
                eprintln!("Could not save the screenshot: {error}");
            }
            window.data_mut(|d| d.insert_temp(id, true));
            window.request_repaint();
        });
    }
    ctx.request_repaint();
    false
}

use crate::{native::UnsavedChoice, secondary_ink};
use egui::FontId;
use std::{collections::VecDeque, ffi::OsStr, path::PathBuf};
#[cfg(target_os = "macos")]
use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
pub fn run<E: eframe::App + 'static>(
    product: native::Product,
    icon_png: &[u8],
    create: fn(&egui::Context, Option<PathBuf>, VecDeque<PathBuf>) -> E,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    #[cfg(feature = "pdf-covers")]
    if product != native::Product::Tall && crate::cover::worker(first.as_deref())? {
        return Ok(());
    }
    let screenshot = match first.as_deref() {
        Some(arg) if arg == OsStr::new("--screenshot") => Some(PathBuf::from(
            args.next().ok_or("A screenshot file path is required.")?,
        )),
        _ => None,
    };
    #[cfg(target_os = "macos")]
    let _launch_observer = native::LaunchObserver::install();
    #[cfg(target_os = "macos")]
    if product == native::Product::Linje {
        // Writer manages its own tabs in each document window.
        objc2_app_kit::NSWindow::setAllowsAutomaticWindowTabbing(
            false,
            objc2::MainThreadMarker::new().unwrap(),
        );
    }
    let files: VecDeque<PathBuf> = first
        .filter(|_| screenshot.is_none())
        .into_iter()
        .chain(args)
        .map(PathBuf::from)
        .filter(|path| path.is_file() || (product == native::Product::Studio && path.is_dir()))
        .collect();
    #[cfg(windows)]
    if product == native::Product::Linje
        && screenshot.is_none()
        && !files.is_empty()
        && std::env::var_os("LINJE_SEPARATE_WINDOW").is_none()
        && native::forward(&files)
    {
        return Ok(());
    }
    let options = native_options(icon_png, screenshot.is_some())?;
    let icon = options.viewport.icon.clone().expect("application icon");
    eframe::run_native(
        product.name(),
        options,
        Box::new(move |cc| {
            install_logo(&cc.egui_ctx, &icon);
            Ok(Box::new(create(&cc.egui_ctx, screenshot, files)))
        }),
    )?;
    Ok(())
}

/// Leave room for native title bars and window edges within the usable desktop.
/// This only runs when creating a window. Subsequent resizes belong to the user.
pub fn initial_window_size(preferred: egui::Vec2) -> egui::Vec2 {
    let Some(area) = native::work_area() else {
        return preferred;
    };
    preferred.min((area - egui::vec2(32., 64.)).max(egui::vec2(690., 460.)))
}

pub fn document_viewport() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_inner_size(initial_window_size(egui::vec2(1280., 880.)))
        .with_min_inner_size([690., 460.])
        .with_clamp_size_to_monitor_size(true)
}

pub fn native_options(
    icon_png: &[u8],
    capturing: bool,
) -> Result<eframe::NativeOptions, image::ImageError> {
    let icon = eframe::icon_data::from_png_bytes(icon_png)?;
    Ok(eframe::NativeOptions {
        viewport: document_viewport().with_icon(icon).with_active(!capturing),
        #[cfg(target_os = "macos")]
        event_loop_builder: Some(Box::new(move |builder| {
            builder.with_activation_policy(if capturing {
                ActivationPolicy::Accessory
            } else {
                ActivationPolicy::Regular
            });
            if capturing {
                builder.with_activate_ignoring_other_apps(false);
            }
        })),
        ..Default::default()
    })
}

// Reuse the decoded window icon for About and the Binder welcome screen.
pub fn install_logo(ctx: &egui::Context, icon: &egui::IconData) {
    let source = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(
        icon.width,
        icon.height,
        icon.rgba.as_slice(),
    )
    .expect("decoded RGBA icon");
    let thumb = image::imageops::thumbnail(&source, 160, 160);
    let texture = ctx.load_texture(
        tr("Application logo", "Programikon"),
        egui::ColorImage::from_rgba_unmultiplied(
            [thumb.width() as usize, thumb.height() as usize],
            thumb.as_raw(),
        ),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique("app-logo"), texture));
}

#[cfg(target_os = "macos")]
pub fn document_widget_data(ctx: &egui::Context) -> egui::util::IdTypeMap {
    let mut data = egui::util::IdTypeMap::default();
    let id = egui::Id::unique("app-logo");
    if let Some(logo) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        data.insert_temp(id, logo);
    }
    data
}

pub fn show_logo(ui: &mut egui::Ui, size: f32) {
    if let Some(texture) =
        ui.data(|data| data.get_temp::<egui::TextureHandle>(egui::Id::unique("app-logo")))
    {
        ui.image((texture.id(), egui::Vec2::splat(size)));
    }
}

// A save request from AppKit is intent only. Failed and cancelled writes
// must stop the pending action just as cancelling the prompt does.
pub fn may_replace(
    choice: UnsavedChoice,
    save: impl FnOnce(Option<PathBuf>) -> Result<bool, String>,
) -> Result<bool, String> {
    match choice {
        UnsavedChoice::Save => save(None),
        UnsavedChoice::SaveAs(path) => save(Some(path)),
        UnsavedChoice::Discard => Ok(true),
        UnsavedChoice::Cancel => Ok(false),
    }
}

pub fn paint_line_numbers(ui: &egui::Ui, output: &egui::text_edit::TextEditOutput) {
    line_numbers(ui, output, 12.0)
}
pub fn line_numbers(ui: &egui::Ui, output: &egui::text_edit::TextEditOutput, size: f32) {
    let clip = ui.clip_rect();
    let painter = ui.painter().with_clip_rect(clip);
    let mut line = 1;
    let mut starts_line = true;
    for row in &output.galley.rows {
        let top = output.galley_pos.y + row.rect().top();
        if top > clip.bottom() {
            break;
        }
        if starts_line && output.galley_pos.y + row.rect().bottom() >= clip.top() {
            painter.text(
                egui::pos2(
                    output.galley_pos.x - 11.0,
                    output.galley_pos.y + row.rect().center().y,
                ),
                egui::Align2::RIGHT_CENTER,
                line.to_string(),
                FontId::monospace(size),
                secondary_ink(ui),
            );
        }
        starts_line = row.ends_with_newline;
        line += usize::from(starts_line);
    }
}

/// Run a headless egui pass. No GPU consumes texture uploads in these tests.
pub fn test_frame(
    ctx: &egui::Context,
    input: egui::RawInput,
    draw: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, draw);
    output.textures_delta.clear();
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_and_about_use_the_same_product_artwork() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap();
        let mut backgrounds: Vec<[u8; 3]> = Vec::new();
        for (product, path) in [
            (native::Product::Linje, "Shared/assets/Writer.png"),
            (
                native::Product::Folio,
                "Linje Layout/assets/Linje Layout.png",
            ),
            (native::Product::Tall, "Linje Solve/assets/Linje Solve.png"),
            (
                native::Product::Studio,
                "Linje Binder/assets/Linje Binder.png",
            ),
        ] {
            let png = std::fs::read(root.join(path)).unwrap();
            let options = native_options(&png, false).unwrap();
            let icon = options.viewport.icon.unwrap();
            assert_eq!((icon.width, icon.height), (1024, 1024));
            assert_eq!(icon.rgba[3], 0);
            let ctx = egui::Context::default();
            install_logo(&ctx, &icon);
            let logo = ctx
                .data(|data| data.get_temp::<egui::TextureHandle>(egui::Id::unique("app-logo")))
                .unwrap();
            crate::fonts::install_fonts(&ctx);
            let mut about = crate::about::About::new(product, "1.0.0", "Test");
            let mut render = || {
                ctx.run_ui(Default::default(), |root| {
                    let ctx = &root.ctx().clone();
                    about.show(ctx);
                })
            };
            let mut frame = render();
            let mut visible = render();
            visible.textures_delta.clear();
            let delta = frame.textures_delta.set.remove(&logo.id());
            frame.textures_delta.clear();
            assert!(
                visible
                    .shapes
                    .iter()
                    .any(|item| item.shape.texture_id() == logo.id())
            );
            let delta = delta.unwrap();
            let egui::ImageData::Color(image) = delta[0].image.clone();
            assert_eq!(image.resolution(), [160, 160]);
            // Sample the tile to the left of every mark. Different symbols alone
            // once let three nearly identical cream backgrounds pass this check.
            let rgb = image[(35, 105)].to_array();
            assert_eq!(rgb[3], 255);
            for previous in &backgrounds {
                assert!(
                    previous.iter().zip(rgb).any(|(a, b)| a.abs_diff(b) >= 40),
                    "{path} background {rgb:?} is too close to {previous:?}"
                );
            }
            backgrounds.push([rgb[0], rgb[1], rgb[2]]);
        }
    }
}
