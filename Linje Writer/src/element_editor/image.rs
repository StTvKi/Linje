use super::*;
use crate::{assets, document::Document, file_io, markdown::ImageSource, native};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq)]
enum Placement {
    Cursor,
    Before,
    After,
    Inline,
}

impl Placement {
    fn label(self) -> &'static str {
        match self {
            Self::Cursor => tr("At cursor, own paragraph", "Ved markøren, eget avsnitt"),
            Self::Before => tr("Before paragraph", "Før avsnittet"),
            Self::After => tr("After paragraph", "Etter avsnittet"),
            Self::Inline => tr("In text at cursor", "I teksten ved markøren"),
        }
    }

    fn byte(self, text: &str, caret: usize) -> usize {
        let at = text.char_indices().nth(caret).map_or(text.len(), |p| p.0);
        match self {
            Self::Before => text[..at].rfind("\n\n").map_or(0, |i| i + 2),
            Self::After => at + text[at..].find("\n\n").unwrap_or(text.len() - at),
            _ => at,
        }
    }
}

struct Preview {
    texture: egui::TextureHandle,
    revision: file_io::Revision,
    original: [u32; 2],
    size: [u32; 2],
}

pub struct Draft {
    document: Option<PathBuf>,
    caret: usize,
    range: Option<Range<usize>>,
    pub origin: (u64, u64),
    initial: String,
    placement: Placement,
    remote: bool,
    url: String,
    file: Option<PathBuf>,
    destination: String,
    copy: bool,
    caption: String,
    alt: String,
    width: Option<u32>,
    preview: Option<Preview>,
    error: Option<String>,
    stale: bool,
}

impl Draft {
    pub(super) fn new(
        doc: &Document,
        caret: usize,
        range: Option<Range<usize>>,
    ) -> Result<Self, &'static str> {
        let mut draft = Self {
            document: doc.path.clone(),
            caret,
            range,
            origin: (0, 0),
            initial: String::new(),
            placement: Placement::Cursor,
            remote: false,
            url: String::new(),
            file: None,
            destination: String::new(),
            copy: false,
            caption: String::new(),
            alt: String::new(),
            width: None,
            preview: None,
            error: None,
            stale: false,
        };
        if let Some(range) = &draft.range {
            let raw = &doc.text[range.clone()];
            let invalid = tr(
                "Edit this image directly in Markdown.",
                "Rediger dette bildet direkte i Markdown.",
            );
            let blocks = markdown::parse(raw, doc.path.as_deref());
            let [span] = blocks.first().ok_or(invalid)?.spans.as_slice() else {
                return Err(invalid);
            };
            let label = raw.strip_prefix("![").ok_or(invalid)?;
            let target = &label[markdown::image_label_end(label).ok_or(invalid)?..];
            let destination = target
                .strip_prefix("](")
                .and_then(|s| s.strip_suffix(')'))
                .ok_or(invalid)?
                .trim();
            let dest = if let Some(rest) = destination.strip_prefix('<') {
                &destination[..rest.find('>').ok_or(invalid)? + 2]
            } else {
                destination.split_whitespace().next().ok_or(invalid)?
            };
            match &span.image {
                Some(ImageSource::Local(path)) => {
                    draft.file = Some(path.clone());
                    draft.destination = dest.into();
                }
                Some(ImageSource::Remote(_)) => {
                    draft.remote = true;
                    draft.url = dest.trim_start_matches('<').trim_end_matches('>').into();
                }
                _ => {
                    draft.error = Some(
                        tr(
                            "Choose a file or enter its HTTPS address.",
                            "Velg en fil eller skriv inn HTTPS-adressen.",
                        )
                        .into(),
                    )
                }
            }
            draft.alt = span.text.clone();
            draft.caption = span.title.clone().unwrap_or_default();
            draft.width = span.image_width.map(|w| w as u32);
            draft.initial = draft.markdown();
        }
        Ok(draft)
    }

    fn markdown(&self) -> String {
        let mut label = String::new();
        for ch in self.alt.chars() {
            if "\\[]*_`<>".contains(ch) {
                label.push('\\');
            }
            label.push(ch);
        }
        if let Some(width) = self.width {
            label.push_str(&format!(" {{width={width}}}"));
        }
        let dest = if self.remote {
            self.url.trim().replace('(', "%28").replace(')', "%29")
        } else {
            self.destination.clone()
        };
        let title = if self.caption.is_empty() {
            String::new()
        } else {
            let text = self.caption.replace('\\', "\\\\").replace('"', "\\\"");
            format!(" \"{text}\"")
        };
        format!("![{label}]({dest}{title})")
    }

    fn load(&mut self, ctx: &egui::Context, path: &Path) {
        self.preview = None;
        self.error = None;
        match assets::load_local_image(path) {
            Ok(image) => {
                self.preview = Some(Preview {
                    texture: ctx.load_texture(
                        "image-preview",
                        image.thumbnail(),
                        egui::TextureOptions::LINEAR,
                    ),
                    original: image.original_size,
                    size: image.size(),
                    revision: image.revision,
                })
            }
            Err(reason) => self.error = Some(reason),
        }
    }

    fn valid(&self) -> bool {
        if self.stale {
            return false;
        }
        if self.remote {
            let address = self.url.trim();
            !address.contains(['<', '>', '"', '\\'])
                && !address.contains(char::is_whitespace)
                && crate::remote_images::valid_address(address)
        } else {
            self.preview.is_some()
        }
    }

    pub fn prepare(&mut self, doc: &Document, current: (u64, u64)) -> bool {
        if self.document != doc.path || self.origin != current {
            self.stale = true;
            self.error = Some(
                tr(
                    "The document changed. Reopen Images.",
                    "Dokumentet er endret. Åpne Bilder på nytt.",
                )
                .into(),
            );
            return false;
        }
        if !self.valid() {
            return false;
        }
        if !self.remote
            && let (Some(path), Some(preview)) = (&self.file, &self.preview)
        {
            let result = file_io::image_revision(path).and_then(|current| {
                if current != preview.revision {
                    return Err(file_io::changed());
                }
                if self.copy
                    && let Some(doc) = &self.document
                {
                    let target = copy_image(doc, path, current)?;
                    self.destination = writing::image_destination(&target, Some(doc));
                }
                Ok(())
            });
            if let Err(e) = result {
                self.error = Some(e.to_string());
                return false;
            }
        }
        true
    }

    pub(super) fn finish(self, text: &str) -> Option<Change> {
        let source = self.markdown();
        let block = self.range.is_none() && self.placement != Placement::Inline;
        if self.range.is_some() && source == self.initial {
            return None;
        }
        let range = self.range.unwrap_or_else(|| {
            let at = self.placement.byte(text, self.caret);
            at..at
        });
        Some(Change {
            notes: None,
            title: None,
            range: Some(range),
            source,
            block,
        })
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, settings: &Settings) -> Option<bool> {
        if !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            return Some(false);
        }
        if !self.remote
            && self.preview.is_none()
            && self.error.is_none()
            && let Some(path) = self.file.clone()
        {
            self.load(ctx, &path);
        }
        let title = tr("Image Editor", "Bilderedigering");
        let mut done = None;
        dialog::editor(ctx, title, dialog::Size::Large, |ui| {
            dialog::editor_title(
                ui,
                title,
                if self.remote {
                    "HTTPS"
                } else {
                    "PNG · JPEG · WebP"
                },
            );
            ui.add_space(6.);
            let mut body = dialog::editor_body(ui);
            let height = body.available_height();
            let geo = paper::Geometry::new(settings);
            body.spacing_mut().item_spacing.x = 12.;
            let mut editing_url = false;
            body.columns(2, |cols| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show(&mut cols[0], |ui| {
                        if self.stale {
                            ui.disable();
                        }
                        editing_url = self.fields(ui, geo);
                    });
                self.preview(&mut cols[1], height, geo);
            });
            let label = if self.range.is_some() {
                tr("Update Image", "Oppdater bilde")
            } else {
                tr("Insert Image", "Sett inn bilde")
            };
            let valid = self.valid();
            let (message, error) = if let Some(error) = &self.error
                && (self.stale || !self.remote)
            {
                (error.as_str(), true)
            } else if self.remote && !valid {
                if self.url.trim().is_empty() || editing_url {
                    (
                        tr(
                            "Enter the image’s HTTPS address.",
                            "Skriv inn HTTPS-adressen til bildet.",
                        ),
                        false,
                    )
                } else {
                    (
                        tr(
                            "Enter a direct HTTPS address without login details.",
                            "Oppgi en direkte HTTPS-adresse uten innloggingsdetaljer.",
                        ),
                        true,
                    )
                }
            } else if !valid {
                (
                    tr(
                        "Choose an image to continue.",
                        "Velg et bilde for å fortsette.",
                    ),
                    false,
                )
            } else {
                ("", false)
            };
            done = dialog::editor_actions_with_status(ui, label, valid, message, error);
        });
        done
    }

    fn fields(&mut self, ui: &mut Ui, geo: paper::Geometry) -> bool {
        let mut editing_url = false;
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.remote, false, tr("Local file", "Lokal fil"));
            ui.selectable_value(&mut self.remote, true, tr("Web address", "Nettadresse"));
        });
        if self.remote {
            editing_url = ui
                .add(
                    TextEdit::singleline(&mut self.url)
                        .hint_text("https://…")
                        .desired_width(f32::INFINITY),
                )
                .has_focus();
        } else {
            ui.horizontal(|ui| {
                if ui.button(tr("Choose Image…", "Velg bilde…")).clicked()
                    && let Some(path) = native::image_panel()
                {
                    self.load(ui.ctx(), &path);
                    self.destination = writing::image_destination(&path, self.document.as_deref());
                    self.file = Some(path);
                }
                if let Some(file) = &self.file {
                    ui.add(
                        egui::Label::new(file.file_name().unwrap_or_default().to_string_lossy())
                            .truncate(),
                    )
                    .on_hover_text(file.display().to_string());
                }
            });
            ui.add_enabled(
                self.document.is_some(),
                egui::Checkbox::new(&mut self.copy, tr("Copy to images/", "Kopier til images/")),
            )
            .on_disabled_hover_text(tr("Save the document first.", "Lagre dokumentet først."));
        }
        ui.separator();
        ui.label(tr("Caption", "Bildetekst"));
        ui.add(
            TextEdit::singleline(&mut self.caption)
                .desired_width(f32::INFINITY)
                .hint_text(tr("Text below the image", "Tekst under bildet")),
        );
        ui.label(tr("Alternative text", "Alternativ tekst"));
        ui.add(
            TextEdit::singleline(&mut self.alt)
                .desired_width(f32::INFINITY)
                .hint_text(tr("Leave blank for decoration", "La stå tomt for dekor")),
        );
        ui.separator();
        let max = (geo.right - geo.left).round() as u32;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Width", "Bredde"));
            ui.selectable_value(&mut self.width, None, "Auto");
            if ui
                .selectable_label(self.width.is_some(), tr("Custom", "Egendefinert"))
                .clicked()
            {
                self.width.get_or_insert(max / 2);
            }
            if let Some(w) = &mut self.width {
                ui.add(
                    egui::DragValue::new(w)
                        .range(1..=crate::markdown::MAX_IMAGE_WIDTH)
                        .suffix(" pt"),
                );
            }
        });
        if self.range.is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Position", "Plassering"));
                egui::ComboBox::from_id_salt("position")
                    .selected_text(self.placement.label())
                    .show_ui(ui, |ui| {
                        for option in [
                            Placement::Cursor,
                            Placement::Before,
                            Placement::After,
                            Placement::Inline,
                        ] {
                            ui.selectable_value(&mut self.placement, option, option.label());
                        }
                    });
            });
        }
        editing_url
    }

    fn preview(&self, ui: &mut Ui, height: f32, geo: paper::Geometry) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4., egui::Color32::WHITE);
        painter.rect_stroke(
            rect,
            4.,
            ui.visuals().window_stroke,
            egui::StrokeKind::Inside,
        );
        let inside = rect.shrink(14.);
        let message = if self.remote && !self.stale {
            Some(tr(
                "After inserting, choose Load External Images in Preview to allow this download.",
                "Etter innsetting velger du Last inn eksterne bilder i forhåndsvisningen for å tillate nedlasting.",
            ))
        } else if self.stale || self.error.is_some() && self.preview.is_none() {
            Some(tr("Preview unavailable", "Ingen forhåndsvisning"))
        } else if self.preview.is_none() {
            Some(tr(
                "Choose an image to see it here.",
                "Velg et bilde for å se det her.",
            ))
        } else {
            None
        };
        if let Some(message) = message {
            let color = crate::chrome::color("muted", false);
            let galley = painter.layout(
                message.into(),
                egui::FontId::proportional(14.),
                color,
                inside.width(),
            );
            painter.galley(inside.center() - galley.size() * 0.5, galley, color);
        } else if let Some(preview) = &self.preview {
            let [w, h] = preview.size;
            let [ow, oh] = preview.original;
            let detail = if preview.original == preview.size {
                format!("{w} × {h} px")
            } else {
                format!("{ow} × {oh} → {w} × {h} px")
            };
            painter.text(
                inside.center_bottom(),
                egui::Align2::CENTER_BOTTOM,
                detail,
                egui::FontId::proportional(12.),
                crate::chrome::color("muted", false),
            );
            let caption = if self.caption.is_empty() {
                &self.alt
            } else {
                &self.caption
            };
            let color = crate::chrome::color("text", false);
            let text = painter.layout(
                caption.clone(),
                egui::FontId::proportional(13.),
                color,
                inside.width(),
            );
            let area = egui::Rect::from_min_max(inside.min, inside.max - vec2(0., 24.));
            let width = geo.right - geo.left;
            let span = markdown::Span {
                image_width: self.width.map(f64::from),
                ..Default::default()
            };
            let (x, y) = span.image_size(w as f64, h as f64, width, geo.bottom - geo.top);
            let caption_h = (text.size().y + 8.).min(area.height() * 0.4);
            let scale = (area.width() / width as f32).min((area.height() - caption_h) / y as f32);
            let size = vec2(x as f32, y as f32) * scale;
            let image =
                egui::Rect::from_center_size(area.center() - vec2(0., caption_h * 0.5), size);
            painter.image(
                preview.texture.id(),
                image,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
            painter.with_clip_rect(area).galley(
                image.center_bottom() + vec2(-text.size().x / 2., 8.),
                text,
                color,
            );
        }
    }
}

fn copy_image(
    document: &std::path::Path,
    source: &std::path::Path,
    original: file_io::Revision,
) -> std::io::Result<PathBuf> {
    use std::{fs, io};
    let folder = document.with_file_name("images");
    match fs::create_dir(&folder) {
        Ok(()) => (),
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists && folder.symlink_metadata()?.is_dir() => {}
        Err(e) => return Err(e),
    }
    let bytes = fs::read(source)?;
    if original.confirm_contents(source, &[&bytes])?.is_none() {
        return Err(file_io::changed());
    }
    let stem = source
        .file_stem()
        .ok_or_else(file_io::changed)?
        .to_string_lossy();
    let ext = source
        .extension()
        .ok_or_else(file_io::changed)?
        .to_string_lossy();
    for i in 1..=10000 {
        let target = folder.join(if i == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} {i}.{ext}")
        });
        if target == source {
            return Ok(target);
        }
        match file_io::write_checked(&target, &bytes, None) {
            Ok(_) => return Ok(target),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(file_io::changed())
}

#[test]
fn copied_image_uses_a_relative_link_and_preserves_existing_files() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("ark-copy-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let doc = root.join("Æ prøve.md");
    let source = root.join("Blå.png");
    fs::write(&source, include_bytes!("../../../Shared/assets/Writer.png")).unwrap();
    let first = copy_image(&doc, &source, file_io::image_revision(&source).unwrap()).unwrap();
    fs::write(&first, b"preserve").unwrap();
    let second = copy_image(&doc, &source, file_io::image_revision(&source).unwrap()).unwrap();
    assert_eq!(second, root.join("images/Blå 2.png"));
    assert!(writing::image_destination(&second, Some(&doc)).starts_with("images/"));
    assert_eq!(fs::read(first).unwrap(), b"preserve");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn image_drafts_round_trip_captions_descriptions_and_placements() {
    let doc = Document::from_markdown("A\n\nØy og hav\nher\n\nB");
    for (position, prefix, suffix) in [
        (Placement::Cursor, "A\n\nØy\n\n", "\n\n og hav\nher\n\nB"),
        (Placement::Before, "A\n\n", "\n\nØy og hav\nher\n\nB"),
        (Placement::After, "A\n\nØy og hav\nher\n\n", "\n\nB"),
        (Placement::Inline, "A\n\nØy", " og hav\nher\n\nB"),
    ] {
        let mut draft = Draft::new(&doc, 5, None).unwrap();
        draft.remote = true;
        for bad in [
            "http://example.org",
            "https://",
            "https://a:b@host/img",
            "https://a/\ntext",
        ] {
            draft.url = bad.into();
            assert!(!draft.valid());
        }
        draft.url = "https://example.org/b(1).png".into();
        draft.placement = position;
        draft.caption = "Figur 1. \"Sjø\"".into();
        draft.alt = "Båt [ved kai]".into();
        draft.width = Some(230);
        assert!(draft.prepare(&doc, (0, 0)));
        let image = draft.markdown();
        let mut text = doc.text.clone();
        draft
            .finish(&text)
            .unwrap()
            .apply(&mut text, writing::cursors(0..0));
        assert_eq!(text, format!("{prefix}{image}{suffix}"));
        let next = Document::from_markdown(&text);
        let blocks = markdown::parse(&text, None);
        let target = markdown::editor_targets(&text, &blocks).remove(0);
        let mut edit = Draft::new(&next, 0, Some(target.bytes)).unwrap();
        assert_eq!(edit.caption, "Figur 1. \"Sjø\"");
        assert_eq!(edit.alt, "Båt [ved kai]");
        assert_eq!(edit.width, Some(230));
        edit.caption = "Havna".into();
        let changed = edit.markdown();
        edit.finish(&text)
            .unwrap()
            .apply(&mut text, writing::cursors(0..0));
        assert_eq!(text, format!("{prefix}{changed}{suffix}"));
    }
}

#[test]
fn image_editor_checks_local_source_before_copy_and_preserves_decorative_images() {
    let ctx = egui::Context::default();
    let dir = std::env::temp_dir().join(format!("Linje bilde ø {}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("Å #1.png");
    std::fs::write(&file, crate::APP_ICON).unwrap();
    let mut doc = Document::default();
    doc.path = Some(dir.join("Sjø.md"));
    let mut draft = Draft::new(&doc, 0, None).unwrap();
    draft.file = Some(file.clone());
    draft.copy = true;
    draft.load(&ctx, &file);
    assert!(!dir.join("images").exists());
    let mut stale = Draft::new(&doc, 0, None).unwrap();
    stale.remote = true;
    stale.url = "https://example.org/image.png".into();
    assert!(stale.valid());
    assert!(!stale.prepare(&doc, (1, 0)));
    assert!(!stale.valid());
    std::fs::write(&file, b"changed").unwrap();
    assert!(!draft.prepare(&doc, (0, 0)));
    assert!(!dir.join("images").exists());
    std::fs::write(&file, crate::APP_ICON).unwrap();
    draft.load(&ctx, &file);
    assert!(draft.prepare(&doc, (0, 0)));
    let source = draft.markdown();
    assert_eq!(source, "![](images/%C3%85%20%231.png)");
    let captioned = source.replace(')', " \"Sjø og land\")");
    let example = format!("`{source}`\n\n{captioned}\n\n{source}");
    let blocks = markdown::parse(&example, doc.path.as_deref());
    assert_eq!(markdown::editor_targets(&example, &blocks).len(), 2);
    assert_eq!(blocks[1].spans[0].title.as_deref(), Some("Sjø og land"));
    doc.text = source.clone();
    let blocks = markdown::parse(&source, doc.path.as_deref());
    let target = markdown::editor_targets(&source, &blocks).remove(0);
    assert_eq!(target.bytes, 0..source.len());
    let edit = Draft::new(&doc, 0, Some(target.bytes)).unwrap();
    assert!(edit.finish(&source).is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compact_image_editor_keeps_actions_visible_in_both_themes() {
    for dark in [false, true] {
        let ctx = egui::Context::default();
        crate::chrome::install(&ctx, dark);
        crate::fonts::install_fonts(&ctx);
        let doc = Document::default();
        let mut draft = Draft::new(&doc, 0, None).unwrap();
        let mut frame = |events| {
            let mut action = None;
            let output = crate::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(590., 360.),
                    )),
                    events,
                    ..Default::default()
                },
                |root| action = draft.show(root.ctx(), &doc.settings),
            );
            (output, action)
        };
        frame(vec![]);
        frame(vec![]);
        let output = frame(vec![]).0;
        for label in ["Choose Image…", "Caption", "Cancel", "Insert Image"] {
            assert!(
                output.shapes.iter().any(|item| {
                    let egui::Shape::Text(text) = &item.shape else {
                        return false;
                    };
                    text.galley.text() == label
                        && item
                            .clip_rect
                            .contains_rect(egui::Rect::from_min_size(text.pos, text.galley.size()))
                }),
                "{label} clipped"
            );
        }
        assert_eq!(
            frame(vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default()
            }])
            .1,
            Some(false)
        );
    }
}

#[test]
fn incomplete_image_address_does_not_move_the_caption_or_steal_focus() {
    use super::test_window::{enter, form_frame, position};
    let ctx = egui::Context::default();
    crate::chrome::install(&ctx, true);
    let doc = Document::default();
    let mut draft = Draft::new(&doc, 0, None).unwrap();
    draft.remote = true;
    let mut frame = |events| form_frame(&ctx, events, |ctx| draft.show(ctx, &doc.settings));
    frame(vec![]);
    let initial = frame(vec![]);
    let before = position(&initial, "Caption").unwrap();
    let pos = position(&initial, "https://…").unwrap();
    for pressed in [true, false] {
        frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]);
    }
    let focus = ctx.memory(|m| m.focused()).unwrap();
    let warning = "Enter a direct HTTPS address without login details.";
    for partial in ["https", ":/"] {
        let editing = frame(vec![egui::Event::Text(partial.into())]);
        assert!(position(&editing, warning).is_none());
        assert!(ctx.memory(|m| m.has_focus(focus)));
        assert_eq!(position(&editing, "Caption"), Some(before));
    }
    frame(vec![enter()]);
    let after = frame(vec![]);
    assert_eq!(position(&after, "Caption"), Some(before));
    assert!(
        (position(&after, warning).unwrap().y - position(&after, "Insert Image").unwrap().y).abs()
            < 3.
    );
    assert_eq!(draft.url, "https:/");
    assert!(!draft.valid());
}
