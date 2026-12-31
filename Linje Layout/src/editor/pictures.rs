use super::*;
use ark_desktop::{dialog, tr_format};
use std::fs;

pub(super) struct Picker {
    target: usize,
    source: String,
    fit: String,
    height: String,
    preview: Option<egui::TextureHandle>,
    preview_space: bool,
    sampled: Option<(String, String)>,
    selected: Option<Selection>,
    existing: Option<String>,
    alt: String,
    decorative: bool,
    position_after_apply: bool,
    error: Option<String>,
}
impl Picker {
    pub(super) fn new(text: &str, target: usize) -> Self {
        let mut picker = Self {
            target,
            source: text.into(),
            fit: String::new(),
            height: String::new(),
            preview: None,
            preview_space: false,
            sampled: None,
            selected: None,
            existing: None,
            alt: String::new(),
            decorative: false,
            position_after_apply: false,
            error: None,
        };
        if target != 0 {
            for part in source::structure::scan(text) {
                if part.owner == target
                    && part.kind == source::Kind::Property
                    && let Some((key, value)) = part.raw.split_once(':')
                {
                    match key.trim().to_ascii_lowercase().as_str() {
                        "fit" => picker.fit = value.trim().to_owned(),
                        "image height" => picker.height = value.trim().to_owned(),
                        "image" => picker.existing = Some(value.trim().to_owned()),
                        "image alt" => picker.alt = value.trim().to_owned(),
                        "image decorative" => picker.decorative = value.trim() == "yes",
                        _ => {}
                    }
                }
            }
        }
        picker
    }

    fn alternative(&self) -> Option<&str> {
        if self.decorative {
            Some("")
        } else {
            let text = self.alt.trim();
            (!text.is_empty()).then_some(text)
        }
    }
}

struct Selection {
    path: PathBuf,
    link: String,
    revision: file_io::Revision,
    copy: bool,
    preview: egui::TextureHandle,
}

fn link_name(path: &Path) -> io::Result<String> {
    let name = path
        .to_str()
        .filter(|s| s.trim() == *s && !s.contains(['\r', '\n', '\0']))
        .ok_or_else(|| {
            io::Error::other(tr("Choose a simple file name.", "Velg et enkelt filnavn."))
        })?;
    #[cfg(windows)]
    let name = name.replace('\\', "/");
    Ok(name.to_owned())
}
impl Selection {
    fn prepare(ctx: &Context, doc: &Path, path: PathBuf) -> io::Result<Self> {
        let folder = doc.parent().ok_or_else(file_io::changed)?;
        let file = path.file_name().ok_or_else(file_io::changed)?;
        let relative = path.strip_prefix(folder).ok();
        let copy = relative.is_none();
        let link = if let Some(rel) = relative {
            link_name(rel)?
        } else {
            let name = link_name(Path::new(file))?;
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(file_io::changed)?;
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .ok_or_else(file_io::changed)?;
            if !matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp"
            ) {
                return Err(io::Error::other(tr(
                    "Choose a PNG, JPEG or WebP.",
                    "Velg PNG, JPEG eller WebP.",
                )));
            }
            (1..=10000).map(|i|if i==1{name.clone()}else{format!("{stem} {i}.{ext}")}).find(|name|matches!(folder.join(name).symlink_metadata(),Err(e) if e.kind()==io::ErrorKind::NotFound)).ok_or_else(file_io::changed)?
        };
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
            return Err(io::Error::other(tr(
                "Choose a regular image up to 32 MB.",
                "Velg et vanlig bilde på opptil 32 MB.",
            )));
        }
        let revision = file_io::revision(&path)?;
        // Preview through the same loader as export, including orientation and
        // document-relative path checks. A new copy is made only on confirmation.
        let (base, local) = if copy {
            (path.as_path(), link_name(Path::new(file))?)
        } else {
            (doc, link.clone())
        };
        let paper = Paper::layout_at(
            &format!("Box\n  image: {local}\n  image height: 65\n  align: center\n"),
            Some(base),
            None,
        );
        if let Some(issue) = paper.issues.first() {
            return Err(io::Error::other(issue.to_string()));
        }
        let block = paper
            .blocks
            .first()
            .filter(|b| {
                b.frame
                    .image
                    .file
                    .as_ref()
                    .is_some_and(|(_, n)| n == &local)
            })
            .ok_or_else(file_io::changed)?;
        let image = paper.preview_region(0, 680, block.frame.rect);
        let preview = ctx.load_texture("folio-picture", image, egui::TextureOptions::LINEAR);
        Ok(Self {
            path,
            link,
            revision,
            copy,
            preview,
        })
    }
    fn install(&self, doc: &Path) -> io::Result<()> {
        if file_io::revision(&self.path)? != self.revision {
            return Err(file_io::changed());
        }
        if self.copy {
            let bytes = fs::read(&self.path)?;
            if self
                .revision
                .clone()
                .confirm_contents(&self.path, &[&bytes])?
                .is_none()
            {
                return Err(file_io::changed());
            }
            let target = doc.with_file_name(&self.link);
            file_io::write_checked(&target, &bytes, None)?;
        }
        Ok(())
    }
}

// Only touch properties of the selected box. Keep the rest byte for byte.
fn rewrite(
    text: &str,
    line: usize,
    link: Option<&str>,
    alt: Option<&str>,
) -> io::Result<(String, usize)> {
    let properties = |name: &str, pad: &str| {
        let mut props = format!("{pad}image: {name}\n");
        match alt {
            Some("") => props.push_str(&format!("{pad}image decorative: yes\n")),
            Some(text) => props.push_str(&format!("{pad}image alt: {text}\n")),
            None => {}
        }
        props
    };
    if line == 0 {
        let name = link.ok_or_else(file_io::changed)?;
        let mut next = text.to_owned();
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        if !next.is_empty() && !next.ends_with("\n\n") {
            next.push('\n');
        }
        let target = next.lines().count() + 1;
        next.push_str("Box\n");
        next.push_str(&properties(name, "  "));
        next.push_str("\nEnd Box\n");
        return Ok((next, target));
    }
    let mut next = String::new();
    let mut found = false;
    let mut pending_link = link;
    let mut insert_at = 0;
    let mut indent = 0;
    for (i, part) in source::structure::scan(text).enumerate() {
        if i + 1 == line && part.kind == source::Kind::Box {
            found = true;
            next.push_str(part.raw);
            insert_at = next.len();
            indent = part.depth + 1;
            continue;
        }
        if part.owner == line
            && part.kind == source::Kind::Property
            && let Some((key, _)) = part.raw.split_once(':')
        {
            let key = key.trim().to_ascii_lowercase();
            if key == "image"
                && let Some(name) = pending_link.take()
            {
                let leading = &part.raw[..part.raw.len() - part.raw.trim_start().len()];
                next.push_str(&properties(name, leading));
                continue;
            }
            if matches!(key.as_str(), "image" | "image alt" | "image decorative")
                || (link.is_none() && matches!(key.as_str(), "image height" | "fit"))
            {
                continue;
            }
        }
        next.push_str(part.raw);
    }
    if !found {
        return Err(file_io::changed());
    }
    if let Some(name) = pending_link {
        let mut props = properties(name, &"  ".repeat(indent));
        if !next[..insert_at].ends_with('\n') {
            props.insert(0, '\n');
        }
        next.insert_str(insert_at, &props);
    }
    Ok((next, line))
}

impl Editor {
    fn image_target(&self, line: usize) -> bool {
        self.explicit(line)
            && !self
                .paper
                .blocks
                .iter()
                .any(|b| b.frame.line == line && b.frame.line_style.is_some())
    }

    pub(super) fn open_pictures(&mut self, ctx: &Context) {
        if self.doc.path.is_none() {
            self.begin_panel(ctx);
            match self.save_document(true) {
                Ok(true) => {}
                Ok(false) => return,
                Err(e) => {
                    Self::report(Err(e));
                    return;
                }
            }
        }
        let target = self.owner();
        let target = if self.image_target(target) { target } else { 0 };
        self.completion = None;
        self.pictures = Some(Picker::new(&self.doc.text, target));
    }
    fn apply_picture(&mut self, ctx: &Context, p: &Picker, remove: bool) -> io::Result<usize> {
        if self.doc.text != p.source {
            return Err(file_io::changed());
        }
        let old = Picker::new(&self.doc.text, p.target);
        if !remove
            && old.fit == p.fit
            && old.height == p.height
            && p.selected.is_none()
            && p.alternative() == old.alternative()
        {
            return Ok(p.target);
        }
        let link = if remove {
            None
        } else {
            Some(
                p.selected
                    .as_ref()
                    .map(|c| c.link.as_str())
                    .or(p.existing.as_deref())
                    .ok_or_else(file_io::changed)?,
            )
        };
        let (text, line) = rewrite(&self.doc.text, p.target, link, p.alternative())?;
        let text = if !remove && (old.fit != p.fit || old.height != p.height) {
            let t = element::image_size(&text, line, &p.fit, &p.height)?;
            let page = self.layout(&t);
            if let Some(issue) = page.issues.iter().find(|issue| {
                t.lines()
                    .nth(issue.line.saturating_sub(1))
                    .is_some_and(|l| {
                        l.trim().starts_with("image height:") || l.trim().starts_with("fit:")
                    })
            }) {
                return Err(io::Error::other(issue.to_string()));
            }
            t
        } else {
            text
        };
        if !remove && let Some(c) = &p.selected {
            c.install(self.doc.path.as_deref().ok_or_else(file_io::changed)?)?;
        }
        let page = self.layout(&text);
        if text == self.doc.text {
            self.install(ctx, page);
        } else {
            self.transaction(ctx, text, page, Some(line));
        }
        if !self.paper.issues.is_empty() {
            self.errors.open = true;
        }
        self.split = true;
        Ok(line)
    }
    pub(super) fn show_pictures(&mut self, ctx: &Context) {
        let (Some(mut p), Some(doc)) = (self.pictures.take(), self.doc.path.as_deref()) else {
            return;
        };
        let target = p.target;
        let mut choose = false;
        let mut remove = false;
        let mut destination = target;
        let mut switch = None;
        let linked = source::structure::scan(&self.doc.text)
            .enumerate()
            .filter_map(|(i, part)| {
                let (key, name) = part.raw.split_once(':')?;
                (part.kind == source::Kind::Property
                    && key.trim().eq_ignore_ascii_case("image")
                    && self.explicit(part.owner))
                .then_some((part.owner, i + 1, name.trim()))
            })
            .collect::<Vec<_>>();
        let has_image = p.existing.is_some();
        let selected = p.selected.is_some();
        let copy = p.selected.as_ref().is_some_and(|s| s.copy);
        let key = (p.fit.clone(), p.height.clone());
        if p.sampled.as_ref() != Some(&key) {
            p.sampled = Some(key);
            p.preview = None;
            let local = p
                .selected
                .as_ref()
                .map(|s| s.link.as_str())
                .or(p.existing.as_deref());
            if let Some(file) = local
                && let Ok((text, line)) = rewrite(&p.source, target, Some(file), p.alternative())
                && let Ok(text) = element::image_size(&text, line, &p.fit, &p.height)
            {
                let page = if let Some(sel) = p.selected.as_ref().filter(|s| s.copy) {
                    let name = sel.path.file_name().unwrap().to_string_lossy();
                    let template = format!("Box\n  image: {name}\n\nEnd Box\n");
                    let src =
                        element::image_size(&template, 1, &p.fit, &p.height).unwrap_or(template);
                    Paper::layout_at(&src, Some(&sel.path), None)
                } else {
                    self.layout(&text)
                };
                let target = if copy { 1 } else { line };
                if page.issues.is_empty()
                    && let Some(b) = page.blocks.iter().find(|b| b.frame.line == target)
                {
                    p.preview = Some(ctx.load_texture(
                        "image-fit",
                        page.preview_region(b.page, 620, b.frame.rect),
                        Default::default(),
                    ));
                }
            }
        }
        let modal = dialog::show(
            ctx,
            ("folio-pictures", tr("Images", "Bilder")),
            dialog::Size::Small,
            |ui| {
                ui.label(tr("Destination", "Plassering"));
                let new = tr("New image box", "Ny bildeboks");
                let title = if target == 0 {
                    new.to_owned()
                } else {
                    self.element_target(target)
                };
                egui::ComboBox::from_id_salt("image-box")
                    .selected_text(title)
                    .width(194.)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut destination, 0, new);
                        for line in 1..=self.outline.len() {
                            if self.image_target(line) {
                                ui.selectable_value(
                                    &mut destination,
                                    line,
                                    self.element_target(line),
                                );
                            }
                        }
                    });
                choose = ui.button(tr("Choose Image…", "Velg bilde…")).clicked();
                if has_image {
                    remove = ui.button(tr("Remove link", "Fjern kobling")).clicked();
                }
            },
            "pictures-list",
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    if !linked.is_empty() {
                        egui::CollapsingHeader::new(tr("Linked images", "Koblede bilder"))
                            .default_open(
                                !has_image
                                    || self
                                        .paper
                                        .issues
                                        .iter()
                                        .any(|e| linked.iter().any(|(_, l, _)| *l == e.line)),
                            )
                            .show(ui, |ui| {
                                for &(owner, line, name) in &linked {
                                    let missing = self.paper.issues.iter().any(|e| e.line == line);
                                    let label = if missing {
                                        tr_format!(
                                            "Check image · {line} · {name}",
                                            "Sjekk bilde · {line} · {name}"
                                        )
                                    } else {
                                        format!("{line}  {name}")
                                    };
                                    let mut label = RichText::new(label);
                                    if missing {
                                        label = label.color(ui.visuals().warn_fg_color);
                                    }
                                    if ui.selectable_label(owner == target, label).clicked() {
                                        switch = Some(owner);
                                    }
                                }
                            });
                        ui.separator();
                    }
                    let preview = p
                        .preview
                        .as_ref()
                        .or_else(|| p.selected.as_ref().map(|s| &s.preview));
                    // Keep the height field below the preview at the same position
                    // when a partial measurement cannot produce a page yet.
                    p.preview_space |= preview.is_some();
                    if p.preview_space {
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 170.),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                ui.set_min_height(170.);
                                if let Some(t) = preview {
                                    let size = t.resolution_vec2();
                                    let scale =
                                        (ui.available_width() / size.x).min(170. / size.y).min(1.);
                                    ui.add(
                                        egui::Image::new((t.id(), size * scale))
                                            .bg_fill(egui::Color32::WHITE),
                                    );
                                }
                            },
                        );
                    }
                    if let Some(s) = &p.selected {
                        ui.label(if s.copy {
                            tr_format!(
                                "Copy to the document folder as {}",
                                "Kopier til dokumentmappen som {}",
                                s.link
                            )
                        } else {
                            s.link.clone()
                        });
                    } else if let Some(name) = &p.existing {
                        ui.label(name);
                    } else {
                        ui.weak(tr(
                            "Choose a PNG, JPEG or WebP to preview it before inserting.",
                            "Velg en PNG-, JPEG- eller WebP-fil for å se bildet før innsetting.",
                        ));
                    }
                    if has_image || selected {
                        let mut changed = false;
                        ui.horizontal_wrapped(|ui| {
                            let fit = matches!(p.fit.as_str(), "" | "contain");
                            if ui.selectable_label(fit, tr("Fit", "Tilpass")).clicked() && !fit {
                                p.fit = "contain".into();
                                changed = true;
                            }
                            changed |= ui
                                .selectable_value(&mut p.fit, "cover".into(), tr("Fill", "Fyll"))
                                .changed();
                            let label = ui.label(tr("Height (mm)", "Høyde (mm)"));
                            changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut p.height)
                                        .desired_width(70.)
                                        .hint_text(actions::choice("auto")),
                                )
                                .labelled_by(label.id)
                                .changed();
                        });
                        ui.separator();
                        let label = ui.label(tr("Alternative text", "Alternativ tekst"));
                        changed |= ui
                            .add_enabled(
                                !p.decorative,
                                egui::TextEdit::singleline(&mut p.alt)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(tr(
                                        "Describe what the image conveys",
                                        "Beskriv hva bildet formidler",
                                    )),
                            )
                            .labelled_by(label.id)
                            .changed();
                        p.alt.retain(|c| !matches!(c, '\n' | '\r' | '\0'));
                        changed |= ui
                            .checkbox(
                                &mut p.decorative,
                                tr("Decorative image", "Dekorativt bilde"),
                            )
                            .changed();
                        ui.separator();
                        ui.checkbox(
                            &mut p.position_after_apply,
                            tr(
                                "Open Size & Position after applying",
                                "Åpne Mål og posisjon etterpå",
                            ),
                        );
                        if changed {
                            p.error = None;
                        }
                    }
                });
                (
                    p.error.as_deref(),
                    (has_image || selected) && p.alternative().is_none(),
                )
            },
            |ui, (error, needs_alt)| {
                let label = if !selected && has_image {
                    tr("Apply", "Bruk")
                } else if copy {
                    tr("Copy & Insert", "Kopier og sett inn")
                } else if has_image {
                    tr("Replace", "Bytt ut")
                } else {
                    tr("Insert", "Sett inn")
                };
                let apply = ui
                    .add_enabled(has_image || selected, ark_desktop::chrome::primary(label))
                    .clicked();
                let cancel = ui.button(tr("Cancel", "Avbryt")).clicked();
                let hint = if needs_alt {
                    tr(
                        "Add alt text or mark as decorative. You can still export.",
                        "Legg til alternativ tekst eller merk som dekorativt. Du kan fortsatt eksportere.",
                    )
                } else {
                    ""
                };
                dialog::footer_status(ui, error.unwrap_or(hint), error.is_some());
                (apply, cancel)
            },
        );
        if modal.inner.1 || modal.should_close() {
            return;
        }
        if modal.inner.0 || remove {
            match self.apply_picture(ctx, &p, remove) {
                Ok(line) => {
                    if !remove && p.position_after_apply {
                        self.open_element(Action::Geometry, Some(line));
                    }
                    return;
                }
                Err(e) => p.error = Some(e.to_string()),
            }
        } else if let Some(next) = switch.or((destination != target).then_some(destination)) {
            if next != target {
                let old = Picker::new(&self.doc.text, target);
                if !selected
                    && old.alt == p.alt
                    && old.decorative == p.decorative
                    && old.fit == p.fit
                    && old.height == p.height
                {
                    p = Picker::new(&self.doc.text, next);
                } else {
                    p.error = Some(
                        tr(
                            "Apply or cancel your changes before choosing another box.",
                            "Bruk eller avbryt endringene før du velger en annen boks.",
                        )
                        .into(),
                    );
                }
            }
        } else if choose {
            let doc = doc.to_owned();
            self.begin_panel(ctx);
            if let Some(path) = ark_desktop::native::image_panel() {
                p.error = None;
                match Selection::prepare(ctx, &doc, path) {
                    Ok(s) => {
                        p.selected = Some(s);
                        p.sampled = None;
                    }
                    Err(e) => p.error = Some(e.to_string()),
                }
            }
        }
        self.pictures = Some(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picture_links_preview_before_copy_and_preserve_existing_files() {
        let root =
            std::env::temp_dir().join(format!("Linje Layout Å photo {}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let folder = root.join("Design");
        fs::create_dir(&folder).unwrap();
        let file = folder.join("Test.layout");
        let photo = root.join("Blå ø.png");
        fs::write(&photo, include_bytes!("../../assets/Linje Layout.png")).unwrap();
        fs::write(folder.join("Blå ø.png"), b"keep").unwrap();
        let src = "Box\n  image: old.png\n  fit: cover\n  image height: 20\n\nCaption\n";
        fs::write(&file, src).unwrap();
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        editor.replace(&ctx, Document::read(file.clone()).unwrap());
        assert!(!editor.paper.issues.is_empty());
        let selected = Selection::prepare(&ctx, &file, photo.clone()).unwrap();
        assert_eq!(selected.link, "Blå ø 2.png");
        let copy = folder.join(&selected.link);
        assert!(!copy.exists());
        let picker = Picker {
            selected: Some(selected),
            ..Picker::new(src, 1)
        };
        editor.apply_picture(&ctx, &picker, false).unwrap();
        assert!(editor.paper.issues.is_empty(), "{:?}", editor.paper.issues);
        assert_eq!(editor.doc.text, src.replace("old.png", "Blå ø 2.png"));
        assert_eq!(fs::read(folder.join("Blå ø.png")).unwrap(), b"keep");
        assert_eq!(fs::read(&copy).unwrap(), fs::read(&photo).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), src);
        assert!(editor.paper.pdf("Test").unwrap().starts_with(b"%PDF"));
        let changed = Selection::prepare(&ctx, &file, copy.clone()).unwrap();
        fs::write(&copy, b"changed").unwrap();
        assert!(changed.install(&file).is_err());
        assert!(editor.apply_picture(&ctx, &picker, true).is_err());
        let current = Picker::new(&editor.doc.text, 1);
        editor.apply_picture(&ctx, &current, true).unwrap();
        assert_eq!(editor.doc.text, "Box\n\nCaption\n");
        assert!(copy.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn picture_links_only_edit_selected_box() {
        let text = "Row\n  Box\n    image: logo.png\n\n  Box\n\n    Caption\nEnd Row\n";
        let (next, _) = rewrite(text, 5, Some("New.png"), None).unwrap();
        assert_eq!(
            next,
            text.replace("  Box\n\n", "  Box\n    image: New.png\n\n")
        );
        assert_eq!(rewrite(&next, 5, None, None).unwrap().0, text);
        let styled = "Box\n  align: center\n  image: Pier.jpg\n  fit: cover\n\nCaption";
        assert_eq!(
            rewrite(styled, 1, Some("Pier.jpg"), Some("Brygge"))
                .unwrap()
                .0,
            styled.replace("Pier.jpg", "Pier.jpg\n  image alt: Brygge")
        );
        let (new, _) = rewrite("", 0, Some("New.png"), Some("Åpen dør: øst")).unwrap();
        assert!(source::parse(&new).1.is_empty());
        assert_eq!(Picker::new(&new, 1).alternative(), Some("Åpen dør: øst"));
        let (next, _) = rewrite(&new, 1, Some("New.png"), Some("")).unwrap();
        assert_eq!(Picker::new(&next, 1).alternative(), Some(""));
        assert!(!next.contains("image alt:"));
        assert!(!rewrite(&next, 1, None, None).unwrap().0.contains("image"));
    }
}
