//! Image export is a separate, single-page copy. It never completes a cover request.
use super::*;
use crate::paper::ImageFormat;
use ark_desktop::{dialog, native::SaveTarget, tr_format};

pub(super) struct ImageExport {
    format: ImageFormat,
    number: usize,
    width: u32,
    preview: Option<(usize, egui::TextureHandle)>,
}

impl ImageExport {
    fn suggested_name(&self, doc: &Document, pages: usize) -> String {
        let mut name = doc.name();
        if pages > 1 {
            name.push_str(&format!("-{}", self.number));
        }
        format!("{name}.{}", self.format.extension())
    }

    fn write(
        &self,
        target: &SaveTarget,
        doc: &Document,
        paper: &Paper,
    ) -> io::Result<file_io::Revision> {
        let parent = doc
            .path
            .as_ref()
            .or(doc.original.as_ref())
            .and_then(|p| p.parent());
        // A PNG/JPEG/WebP destination might be one of the document's own linked images.
        let links: Vec<_> = paper
            .blocks
            .iter()
            .filter_map(|b| {
                let (_, file) = b.frame.image.file.as_ref()?;
                Some(parent?.join(file))
            })
            .collect();
        let protected = doc
            .path
            .iter()
            .chain(&doc.original)
            .chain(&links)
            .map(PathBuf::as_path);
        target.write_export(self.format.extension(), protected, || {
            paper.image_bytes(self.format, self.number - 1, self.width)
        })
    }

    fn options(&mut self, ui: &mut Ui, paper: &Paper) {
        ui.label(tr("Format", "Format"));
        ui.horizontal_wrapped(|ui| {
            for f in [
                ImageFormat::Png,
                ImageFormat::Jpeg,
                ImageFormat::Webp,
                ImageFormat::Svg,
            ] {
                ui.selectable_value(&mut self.format, f, f.name());
            }
        });
        ui.add_space(8.);
        let count = paper.pages;
        ui.horizontal(|ui| {
            ui.label(tr("Page", "Side"));
            if ui
                .add_enabled(self.number > 1, egui::Button::new("−"))
                .clicked()
            {
                self.number -= 1;
            }
            ui.add(egui::DragValue::new(&mut self.number).range(1..=count));
            if ui
                .add_enabled(self.number < count, egui::Button::new("+"))
                .clicked()
            {
                self.number += 1;
            }
            ui.weak(tr_format!("of {count}", "av {count}"));
        });
        ui.add_space(8.);
        if self.format == ImageFormat::Svg {
            ui.label(tr("Scalable graphics", "Skalerbar grafikk"));
            ui.weak(tr(
                "Text uses the viewer’s installed fonts.",
                "Teksten bruker skrifter på mottakerens maskin.",
            ));
            return;
        }
        let max = paper.max_image_width();
        ui.horizontal(|ui| {
            ui.label(tr("Width", "Bredde"));
            ui.add(
                egui::DragValue::new(&mut self.width)
                    .range(64..=max)
                    .speed(5.)
                    .suffix(" px"),
            );
        });
        ui.horizontal_wrapped(|ui| {
            for ppi in [96, 150, 300] {
                let pixels = (paper.sheet.width * ppi as f64 / 72.).round() as u32;
                if pixels <= max {
                    ui.selectable_value(&mut self.width, pixels, format!("{ppi} ppi"));
                }
            }
            ui.selectable_value(&mut self.width, max, tr("Max", "Maks"));
        });
        ui.weak(format!(
            "{} × {} px",
            self.width,
            paper.pixel_height(self.width)
        ));
    }
}

impl Editor {
    pub(super) fn start_image_export(
        &mut self,
        ctx: &Context,
        format: ImageFormat,
    ) -> io::Result<()> {
        if self.paper.has_images() && self.paper.pending.is_none() {
            self.refresh(ctx);
        }
        self.paper.check_image(0)?;
        let owner = self.owner();
        let number = self
            .paper
            .blocks
            .iter()
            .find(|b| b.frame.line == owner || b.group_line == owner)
            .map_or(1, |b| b.page + 1);
        let width = (self.paper.sheet.width * 150. / 72.).round() as u32;
        self.image_export = Some(ImageExport {
            format,
            number,
            width: width.clamp(64, self.paper.max_image_width()),
            preview: None,
        });
        Ok(())
    }

    pub(super) fn show_image_export(&mut self, ctx: &Context) {
        let Some(mut job) = self.image_export.take() else {
            return;
        };
        let mut cancel = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut export = false;
        let title = tr("Export image", "Eksporter bilde");
        dialog::editor(ctx, title, vec2(560., 330.), |ui| {
            dialog::editor_title(ui, title, job.format.name());
            let h = (ui.available_height() - 49.).max(64.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(255., h), Layout::top_down(Align::Min), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(h)
                        .show(ui, |ui| job.options(ui, &self.paper));
                });
                if job.preview.as_ref().is_none_or(|(n, _)| *n != job.number) {
                    let page = self.paper.preview_page(job.number - 1, 520);
                    job.preview = Some((
                        job.number,
                        ctx.load_texture("image-export", page, Default::default()),
                    ));
                }
                if let Some((_, t)) = &job.preview {
                    let size = t.resolution_vec2();
                    ui.image((
                        t.id(),
                        size * (ui.available_width().max(1.) / size.x).min(h / size.y),
                    ));
                }
            });
            ui.add_space((ui.available_height() - 40.).max(0.));
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                export = ui
                    .add(ark_desktop::chrome::primary(tr("Export…", "Eksporter…")))
                    .clicked();
                cancel |= ui.button(tr("Cancel", "Avbryt")).clicked();
            });
        });
        if cancel {
            return;
        }
        if export {
            self.begin_panel(ctx);
            let directory = self.doc.path.as_deref().and_then(Path::parent);
            if let Some(path) = native::save_panel_in(
                &job.suggested_name(&self.doc, self.paper.pages),
                native::SaveKind::Image(job.format.extension()),
                directory,
            ) {
                let result = SaveTarget::inspect(path)
                    .and_then(|target| job.write(&target, &self.doc, &self.paper));
                if result.is_ok() {
                    return;
                }
                Self::report(result.map(|_| ()));
            }
        }
        self.image_export = Some(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn export_respects_links_aliases_revisions_and_extensions() {
        let dir = std::env::temp_dir().join(format!("Layout bilder Ø {}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("Min plakat.layout");
        let logo = dir.join("Øy.png");
        let png = image::RgbImage::from_pixel(32, 24, image::Rgb([1, 125, 149]));
        png.save(&logo).unwrap();
        let src = "Box\n  width: 32\n  image: Øy.png\n  image alt: A & B\n";
        fs::write(&path, src).unwrap();
        let doc = Document::read(path.clone()).unwrap();
        let paper = Paper::layout_at(src, Some(&path), None);
        assert!(paper.issues.is_empty());
        let job = ImageExport {
            format: ImageFormat::Png,
            number: 1,
            width: 512,
            preview: None,
        };
        let original = fs::read(&logo).unwrap();
        let alias = dir.join("Kopi.png");
        fs::hard_link(&logo, &alias).unwrap();
        for dest in [&path, &logo, &alias] {
            let result = SaveTarget::inspect(dest.clone())
                .and_then(|target| job.write(&target, &doc, &paper));
            assert!(result.is_err());
        }
        assert_eq!(fs::read(&logo).unwrap(), original);
        let output = dir.join("Ferdig Øy.png");
        let target = SaveTarget::inspect(output.clone()).unwrap();
        fs::write(&output, "Changed").unwrap();
        assert!(job.write(&target, &doc, &paper).is_err());
        assert_eq!(fs::read_to_string(&output).unwrap(), "Changed");
        let target = SaveTarget::inspect(output.clone()).unwrap();
        job.write(&target, &doc, &paper).unwrap();
        assert_eq!(image::open(&output).unwrap().width(), 512);
        let svg = String::from_utf8(paper.image_bytes(ImageFormat::Svg, 0, 0).unwrap()).unwrap();
        assert!(svg.contains("data:image/png;base64,") && svg.contains("<title>A &amp; B</title>"));
        assert!(!svg.contains("Øy.png") && !svg.contains("file://"));
        assert_eq!(fs::read_to_string(&path).unwrap(), src);
        fs::remove_dir_all(dir).unwrap();
    }
}
