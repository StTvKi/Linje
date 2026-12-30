//! Additional chapters follow their Markdown anchor when the book is reordered.
use crate::{Library, locale::pick as tr, project::Project};
use ark_desktop::{
    calculations::{self, notebook},
    cover::Sheets,
    document::Document,
    markdown::{Block, BlockKind, Span},
    mcp,
    paper::ChapterMargins,
};
use eframe::egui;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Error},
    path::{Path, PathBuf},
};

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Insert {
    pub path: String,
    pub before: String,
    pub title: String,
    pub show_margins: bool,
    pub sha256: String,
}
fn bytes(p: &Path) -> io::Result<Vec<u8>> {
    let m = fs::symlink_metadata(p)?;
    if !m.is_file() || m.len() > 64 * 1024 * 1024 {
        return Err(Error::other("Choose a regular file up to 64 MiB."));
    }
    fs::read(p)
}
const INSERT_EXTENSIONS: &[&str] = &["solve", "tall", "layout", "folio", "pdf"];

#[derive(PartialEq, Eq)]
enum Kind {
    Solve,
    Layout,
    Pdf,
}

impl Insert {
    fn kind(&self) -> Kind {
        let source = Path::new(&self.path);
        if ark_desktop::native::is_tall(source) {
            Kind::Solve
        } else if source.extension().is_some_and(|ext| {
            ext.eq_ignore_ascii_case("layout") || ext.eq_ignore_ascii_case("folio")
        }) {
            Kind::Layout
        } else {
            Kind::Pdf
        }
    }
    pub fn source(&self, root: &Path) -> io::Result<PathBuf> {
        if !Path::new(&self.path).is_relative()
            || self.title.len() > 512
            || self.title.chars().any(char::is_control)
        {
            return Err(Error::other("Use a relative file name and short title."));
        }
        mcp::resolve(root, &self.path, INSERT_EXTENSIONS)
    }
    pub fn digest(&self, root: &Path) -> io::Result<String> {
        let file = self.source(root)?;
        let contents = bytes(&file)?;
        let mut hash = Sha256::new();
        hash.update(Sha256::digest(&contents));
        if self.kind() == Kind::Layout {
            for line in String::from_utf8_lossy(&contents).lines() {
                if let Some((k, v)) = line.split_once(':')
                    && k.trim().eq_ignore_ascii_case("image")
                    && !v.trim().is_empty()
                {
                    let image = file.parent().unwrap().join(v.trim());
                    let path = mcp::resolve(
                        root,
                        &image.to_string_lossy(),
                        &["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff"],
                    )?;
                    hash.update(Sha256::digest(bytes(&path)?));
                }
            }
        }
        Ok(format!("{:x}", hash.finalize()))
    }
    pub fn verify(&self, root: &Path) -> io::Result<()> {
        if self.digest(root)? != self.sha256 {
            return Err(Error::other(format!(
                "{} · {}",
                self.path,
                tr(
                    "Insert changed. Review it in Combined PDF.",
                    "Innlegget er endret. Se gjennom i Samlet PDF."
                )
            )));
        }
        Ok(())
    }
    fn heading(&self) -> Block {
        let mut b = Block::default();
        if !self.title.trim().is_empty() {
            b.kind = BlockKind::Heading(1);
            b.spans.push(Span {
                text: self.title.clone(),
                ..Default::default()
            });
        }
        b
    }
}

#[derive(Default)]
pub struct Batch {
    pub sheets: Sheets,
    pub layout: ark_desktop::document::PageLayout,
}
impl Batch {
    pub fn append(
        &mut self,
        project: &Project,
        anchor: Option<&Path>,
        doc: &Document,
        blocks: &mut Vec<Block>,
        chapters: &mut Vec<ChapterMargins>,
        offset: &mut usize,
    ) -> io::Result<()> {
        let root = project.path.parent().unwrap();
        for item in project
            .rules
            .inserts
            .iter()
            .filter(|i| Path::new(&i.before) == anchor.unwrap_or(Path::new("")))
        {
            let path = item.source(root)?;
            item.verify(root)?;
            if !blocks.is_empty() {
                let mut b = Block::default();
                b.kind = BlockKind::PageBreak;
                blocks.push(b);
            }
            chapters.push(ChapterMargins {
                start_block: blocks.len(),
                metadata: doc.settings.page_metadata(&doc.title()),
                language: doc.callout_language(None),
                contents_path: vec![],
                header: doc.settings.header.clone(),
                footer: doc.settings.footer.clone(),
                filename: path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            });
            if item.kind() == Kind::Solve {
                let (src, layout) =
                    notebook::Layout::decode(&mcp::read(&path)?.0).map_err(Error::other)?;
                let rows = notebook::calculate(&src, layout.digits);
                if let Some(err) = rows.iter().find(|r| !r.problem.is_empty()) {
                    return Err(Error::other(format!("{} · {}", item.path, err.problem)));
                }
                let mut part = calculations::chapter(&rows, &layout, &item.path);
                if part.blocks.is_empty() {
                    return Err(Error::other("Empty Linje Solve notebook."));
                }
                ark_desktop::resolve_footnotes(&mut part.blocks, &part.document.text, None);
                *offset = crate::publish::renumber(&mut part.blocks, *offset);
                if !item.title.trim().is_empty() {
                    blocks.push(item.heading());
                }
                blocks.extend(part.blocks);
            } else {
                let pdf = if item.kind() == Kind::Layout {
                    ark_desktop::companion::folio_pages(root, &item.path)?
                } else {
                    bytes(&path)?
                };
                for (i, slot) in self.sheets.append(pdf, &self.layout)?.enumerate() {
                    let mut block = if i == 0 {
                        item.heading()
                    } else {
                        Block::default()
                    };
                    block.sheet = Some((slot, item.show_margins));
                    blocks.push(block);
                }
            }
            item.verify(root)?;
        }
        Ok(())
    }
}

fn choices(root: &Path) -> Vec<String> {
    let mut paths = vec![];
    let mut folders = vec![root.to_owned()];
    let mut remaining = 5000;
    while let Some(dir) = folders.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            if remaining == 0 {
                return paths;
            }
            remaining -= 1;
            if e.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let path = e.path();
            let Ok(t) = e.file_type() else {
                continue;
            };
            if t.is_dir() {
                folders.push(path);
            } else if t.is_file()
                && let Ok(name) = path.strip_prefix(root)
                && let Some(s) = name.to_str()
                && mcp::resolve(root, s, INSERT_EXTENSIONS).is_ok()
            {
                paths.push(s.replace('\\', "/"));
            }
        }
    }
    paths.sort();
    paths
}
fn controls(
    ui: &mut egui::Ui,
    root: &Path,
    items: &mut Vec<Insert>,
    library: &Library,
    order: &[usize],
    review: &mut Option<usize>,
) {
    egui::CollapsingHeader::new(format!(
        "{} ({})",
        tr("Insert pages", "Sett inn sider"),
        items.len()
    ))
    .id_salt(("inserts", root))
    .default_open(true)
    .show(ui, |ui| {
        let id = ui.make_persistent_id(("pages", root));
        let mut error = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        if ui
            .button(tr("Check linked files", "Sjekk koblede filer"))
            .clicked()
        {
            error = match mcp::links::scan_project(
                root,
                library
                    .project
                    .as_deref()
                    .map(crate::assistant::identity)
                    .as_deref(),
            ) {
                Ok(data) => {
                    let changed = data["stale"].as_array().unwrap();
                    if changed.is_empty() {
                        tr(
                            "No outdated links found.",
                            "Fant ingen utdaterte koblinger.",
                        )
                        .to_owned()
                    } else {
                        format!(
                            "{} · {}",
                            tr("Review", "Se gjennom"),
                            changed
                                .iter()
                                .filter_map(|v| v.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    }
                }
                Err(e) => e.to_string(),
            };
            for item in items.iter() {
                if let Err(e) = item.verify(root) {
                    error.push_str(&format!("\n{e}"));
                }
            }
        }
        let mut remove = None;
        let mut swap = None;
        let anchors: Vec<_> = order
            .iter()
            .map(|&i| &library.entries[i])
            .map(|e| e.source.relative.to_string_lossy().replace('\\', "/"))
            .collect();
        let count = items.len();
        for (i, item) in items.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&item.path);
                    if i > 0 && ui.button("↑").clicked() {
                        swap = Some(i);
                    }
                    if i + 1 < count && ui.button("↓").clicked() {
                        swap = Some(i + 1);
                    }
                    if ui.button(tr("Remove", "Fjern")).clicked() {
                        remove = Some(i);
                    }
                });
                let end = tr("At end", "Bakerst");
                egui::ComboBox::from_label(tr("Before", "Før"))
                    .selected_text(if item.before.is_empty() {
                        end
                    } else {
                        &item.before
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut item.before, String::new(), end);
                        for a in &anchors {
                            ui.selectable_value(&mut item.before, a.clone(), a);
                        }
                    });
                egui::ComboBox::from_id_salt("after")
                    .selected_text(tr("After chapter…", "Etter kapittel…"))
                    .show_ui(ui, |ui| {
                        for (pos, a) in anchors.iter().enumerate() {
                            if ui.button(a).clicked() {
                                item.before = anchors.get(pos + 1).cloned().unwrap_or_default();
                                ui.close();
                            }
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut item.title)
                        .hint_text(tr("Optional chapter title", "Valgfri kapitteltittel")),
                );
                if item.kind() != Kind::Solve {
                    ui.checkbox(
                        &mut item.show_margins,
                        tr("Fit inside book margins", "Tilpass til bokens marger"),
                    );
                }
                if ui
                    .button(tr("Preview latest file", "Vis nyeste fil"))
                    .clicked()
                {
                    *review = Some(i);
                }
                ui.separator();
            });
        }
        if let Some(i) = remove {
            items.remove(i);
        } else if let Some(i) = swap {
            items.swap(i - 1, i);
        }
        let key = id.with("choices");
        egui::ComboBox::from_id_salt(key)
            .selected_text(tr(
                "Add Linje Layout, Linje Solve or PDF…",
                "Legg til Linje Layout, Linje Solve eller PDF…",
            ))
            .show_ui(ui, |ui| {
                let paths =
                    ui.data_mut(|d| d.get_temp_mut_or_insert_with(key, || choices(root)).clone());
                if ui.button(tr("Reload list", "Last liste på nytt")).clicked() {
                    ui.data_mut(|d| d.remove::<Vec<String>>(key));
                }
                for path in paths {
                    if ui.selectable_label(false, &path).clicked() {
                        let mut item = Insert {
                            path,
                            ..Default::default()
                        };
                        match item.digest(root) {
                            Ok(d) => {
                                item.sha256 = d;
                                items.push(item);
                                error.clear();
                            }
                            Err(e) => error = e.to_string(),
                        }
                    }
                }
            });
        if !error.is_empty() {
            ui.label(&error);
        }
        ui.data_mut(|d| d.insert_temp(id, error));
    });
}

pub fn verify(sources: &[crate::library::Source]) -> io::Result<()> {
    if let Some(p) = sources.first().and_then(|s| s.project.as_ref()) {
        for item in &p.rules.inserts {
            if item.before.is_empty()
                || sources
                    .iter()
                    .any(|s| s.relative == Path::new(&item.before))
            {
                item.verify(p.path.parent().unwrap())?;
            }
        }
    }
    Ok(())
}

struct Sample {
    item: Insert,
    digest: String,
    pages: Vec<egui::TextureHandle>,
    count: usize,
}

pub(crate) struct Organizer {
    original: Vec<Insert>,
    sample: Option<Sample>,
    error: String,
}

impl Organizer {
    pub fn new(project: &Project) -> Self {
        Self {
            original: project.rules.inserts.clone(),
            sample: None,
            error: String::new(),
        }
    }
    // Use the book's real insert path, isolated from the reviewed project.
    fn preview(
        ctx: &egui::Context,
        project: &Project,
        index: usize,
        date: &str,
    ) -> io::Result<Sample> {
        let item = project
            .rules
            .inserts
            .get(index)
            .ok_or_else(|| Error::other(tr("Select a file.", "Velg en fil.")))?
            .clone();
        let root = project.path.parent().unwrap();
        let digest = item.digest(root)?;
        let mut preview = project.clone();
        preview.rules.inserts = vec![Insert {
            sha256: digest.clone(),
            before: String::new(),
            ..item.clone()
        }];
        let mut doc = Document::from_markdown("");
        if let Some(layout) = &project.rules.measures {
            doc.settings.layout = layout.clone();
        }
        if let Some(size) = project.rules.paper {
            doc.settings.layout.paper = size;
        }
        if let Some(direction) = project.rules.landscape {
            doc.settings.layout.landscape = direction;
        }
        doc.settings.document_style = project.rules.style;
        let mut batch = Batch {
            layout: doc.settings.layout.clone(),
            ..Default::default()
        };
        let mut blocks = vec![];
        let mut chapters = vec![];
        batch.append(&preview, None, &doc, &mut blocks, &mut chapters, &mut 0)?;
        let mut paper = ark_desktop::paper::Paper::compose_with_chapters(
            &doc, &blocks, date, None, None, &chapters,
        );
        paper.install_sheets(batch.sheets)?;
        let count = paper.page_count();
        let pages = (0..count.min(8))
            .map(|n| {
                ctx.load_texture(
                    "insert-page",
                    paper.preview(n, false, 300),
                    Default::default(),
                )
            })
            .collect();
        Ok(Sample {
            item,
            digest,
            pages,
            count,
        })
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        library: &Library,
        order: &[usize],
        date: &str,
    ) -> bool {
        let mut review = None;
        let root = project.path.parent().unwrap();
        let mut latest = None;
        let result = ark_desktop::dialog::show(
            ctx,
            ("insert-pages", tr("Insert pages", "Sett inn sider")),
            ark_desktop::dialog::Size::Large,
            |ui| {
                ui.weak(tr("Check the placement and preview a linked file before using its latest version.","Kontroller plasseringen og se på en koblet fil før du bruker nyeste versjon."));
            },
            "book-inserts",
            |ui| {
                ui.columns(2, |columns| {
                    controls(
                        &mut columns[0],
                        root,
                        &mut project.rules.inserts,
                        library,
                        order,
                        &mut review,
                    );
                    let ui = &mut columns[1];
                    if let Some(sample) = &self.sample
                        && let Some(i) =
                            project.rules.inserts.iter().position(|a| a == &sample.item)
                    {
                        ui.strong(&sample.item.path);
                        ui.label(ark_desktop::tr_format!(
                            "Showing {} of {} pages",
                            "Viser {} av {} sider",
                            sample.pages.len(),
                            sample.count
                        ));
                        if sample.digest != sample.item.sha256
                            && ui
                                .button(tr("Use latest file", "Bruk nyeste fil"))
                                .clicked()
                        {
                            latest = Some(i);
                        }
                        for page in &sample.pages {
                            let size = page.resolution_vec2();
                            ui.image((page.id(), size * (ui.available_width() / size.x).min(1.)));
                        }
                    } else {
                        ui.strong(tr("Reading order", "Leserekkefølge"));
                        for &i in order {
                            let path = &library.entries[i].source.relative;
                            for item in project
                                .rules
                                .inserts
                                .iter()
                                .filter(|a| Path::new(&a.before) == path)
                            {
                                ui.label(format!("+ {}", item.path));
                            }
                            ui.label(path.display().to_string());
                        }
                        for item in project.rules.inserts.iter().filter(|a| a.before.is_empty()) {
                            ui.label(format!("+ {}", item.path));
                        }
                    }
                });
                if !self.error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &self.error);
                }
            },
            |ui, ()| {
                (
                    ui.add(ark_desktop::chrome::primary(tr("Apply", "Bruk")))
                        .clicked(),
                    ui.button(tr("Cancel", "Avbryt")).clicked(),
                )
            },
        );
        if result.inner.1 || result.should_close() {
            project.rules.inserts.clone_from(&self.original);
            return true;
        }
        if let Some(i) = review {
            self.sample = None;
            self.error.clear();
            match Self::preview(ctx, project, i, date) {
                Ok(s) => self.sample = Some(s),
                Err(e) => self.error = e.to_string(),
            }
        }
        if let Some(i) = latest
            && let Some(sample) = &self.sample
        {
            let item = &mut project.rules.inserts[i];
            if item.digest(root).is_ok_and(|v| v == sample.digest) {
                item.sha256.clone_from(&sample.digest);
                self.sample = None;
                self.error.clear();
            } else {
                self.error = tr(
                    "File changed. Preview it again.",
                    "Filen er endret. Forhåndsvis den på nytt.",
                )
                .into();
            }
        }
        result.inner.0
    }
}

#[test]
fn preview_insert_uses_current_bytes_without_replacing_the_reviewed_revision() {
    let dir = std::env::temp_dir().join(format!("linje-insert-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("Prøve.solve");
    std::fs::write(&path, "A = 2").unwrap();
    let mut project = Project::open(&dir).unwrap();
    let mut item = Insert {
        path: "Prøve.solve".into(),
        ..Default::default()
    };
    item.sha256 = item.digest(&dir).unwrap();
    project.rules.inserts.push(item.clone());
    std::fs::write(&path, "A = 7").unwrap();
    let sample = Organizer::preview(&egui::Context::default(), &project, 0, "2026-12-29").unwrap();
    assert_eq!(sample.pages.len(), 1);
    assert_ne!(item.sha256, sample.digest);
    assert!(project.rules.inserts[0].verify(&dir).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
