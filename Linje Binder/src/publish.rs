mod chapters;
mod links;

use crate::locale::{pick as tr, tr_format};
use crate::{
    library::{INDEX_MARKER, Source},
    template,
    update::{Changes, create_unique},
};
use ark_desktop::{
    document::Document,
    file_io, markdown,
    paper::{ChapterMargins, Paper, PreviewLayout},
    remote_images::ImageSet,
};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct BookLayout {
    lines: PreviewLayout,
    chapters: chapters::Chapters,
}

pub struct Preview {
    pub pagination_source: Option<(PathBuf, String)>,
    pub margins: [ark_desktop::document::MarginFields; 2],
    pub combined_name: Option<String>,
    pub generated_titles: Vec<String>,
    pub urls: Vec<String>,
    pub paper: Paper,
    // Start of the unchanged body after generated tables, in source and output characters.
    body_offsets: Option<(usize, usize)>,
    pub issues: BTreeSet<String>,
    pub preflight: Option<String>,
}

impl Preview {
    pub fn saved_book(sources: &[Source], date: &str, layout: &mut BookLayout) -> io::Result<Self> {
        Export {
            combined: true,
            ..Default::default()
        }
        .compose_book(
            sources,
            date,
            |_| true,
            Some(&mut layout.lines),
            layout.chapters.refresh(),
        )
    }

    pub fn proposed(source: &Source, changes: &Changes, date: &str) -> io::Result<Self> {
        let proposed = changes.propose(source)?.ok_or_else(file_io::changed)?;
        Self::from_text(source, &proposed.text, date)
    }

    // An individual file can already have the value typed for a whole selection.
    pub fn editing(source: &Source, changes: &Changes, date: &str) -> io::Result<Self> {
        match changes.propose(source)? {
            Some(p) => Self::from_text(source, &p.text, date),
            None => Self::load(source, date),
        }
    }

    fn from_text(source: &Source, text: &str, date: &str) -> io::Result<Self> {
        let mut doc = Document::from_markdown(text);
        doc.path = Some(source.path.clone());
        source.output(&mut doc)?;
        Self::compose(&doc, date, &source.images)
    }
    pub fn load(source: &Source, date: &str) -> io::Result<Self> {
        Self::load_saved(source, date, None)
    }
    pub fn load_entry(entry: &crate::Entry, date: &str) -> io::Result<Self> {
        Self::load_saved(&entry.source, date, Some(&entry.body))
    }
    pub fn search_position(
        &self,
        mut offset: usize,
    ) -> Option<(ark_desktop::paper::PagePosition, f32)> {
        if let Some((original, rendered)) = self.body_offsets
            && offset >= original
        {
            offset = rendered + (offset - original);
        }
        self.paper.source_band(offset)
    }
    fn load_saved(source: &Source, date: &str, original: Option<&str>) -> io::Result<Self> {
        let mut doc = Document::load(source.path.clone())?;
        if doc.original_revision() != Some(&source.stamp) {
            return Err(file_io::changed());
        }
        source.verify_project()?;
        source.output(&mut doc)?;
        let mut preview = Self::compose(&doc, date, &source.images)?;
        if let Some(text) = original
            && text != doc.text
        {
            let common = text
                .chars()
                .rev()
                .zip(doc.text.chars().rev())
                .take_while(|(a, b)| a == b)
                .count();
            preview.body_offsets = Some((
                text.chars().count() - common,
                doc.text.chars().count() - common,
            ));
        }
        Ok(preview)
    }
    fn compose(doc: &Document, date: &str, images: &ImageSet) -> io::Result<Self> {
        let blocks = markdown::parse_shared(&doc.text, doc.path.as_deref());
        Self::pages(
            doc,
            &blocks,
            date,
            ark_desktop::export::issues(doc, &blocks, Some(images)),
            images,
            &[],
            None,
        )
    }
    fn pages(
        doc: &Document,
        blocks: &[markdown::Block],
        date: &str,
        mut issues: BTreeSet<String>,
        images: &ImageSet,
        chapters: &[ChapterMargins],
        layout: Option<&mut PreviewLayout>,
    ) -> io::Result<Self> {
        let mut paper = match layout {
            Some(layout) => {
                layout.compose_with_chapters(doc, blocks, date, Some(images), None, chapters)
            }
            None => Paper::compose_with_chapters(doc, blocks, date, Some(images), None, chapters),
        };
        paper.studio_output();
        if let Some(error) = paper.cover_error() {
            return Err(io::Error::other(error.to_string()));
        }
        ark_desktop::export::margins(&paper, &mut issues);
        Ok(Self {
            margins: [doc.settings.header.clone(), doc.settings.footer.clone()],
            pagination_source: None,
            combined_name: (!chapters.is_empty()).then(|| doc.title()),
            generated_titles: vec![],
            paper,
            body_offsets: None,
            preflight: None,
            issues,
            urls: crate::images::urls(blocks).cloned().collect(),
        })
    }
    // Consent applies only to the pages just composed. Loading, eligibility,
    // PDF generation and the final checked write can still fail independently.
    fn checked_pdf(
        &mut self,
        profile: ark_desktop::pdf::Profile,
        confirm: impl FnOnce(&Preview) -> bool,
    ) -> io::Result<Vec<u8>> {
        if !matches!(profile, ark_desktop::pdf::Profile::PdfX4(_)) {
            if !self.issues.is_empty() && !confirm(self) {
                return Err(io::Error::other(self.problems()));
            }
            return self.paper.pdf_with(profile);
        }
        let output = self.paper.prepare_pdf(profile)?;
        self.preflight = output.preflight;
        if !confirm(self) {
            return Err(io::Error::other(if self.issues.is_empty() {
                tr("Cancelled at preflight.", "Avbrutt i trykkontrollen.").to_owned()
            } else {
                self.problems()
            }));
        }
        Ok(output.bytes)
    }

    pub fn problems(&self) -> String {
        self.issues.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

/// The register is deliberately plain Markdown so it can be archived independently.
pub fn register<'a>(entries: impl Iterator<Item = &'a crate::library::Entry>) -> String {
    let mut text = String::from(tr(
        "# Document register\n\n| File | Owner | Revision | Status | Next review | Tags | Document number | Revision date | Approved by | Approval date | Author | Valid from |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
        "# Dokumentregister\n\n| Fil | Eier | Revisjon | Status | Neste gjennomgang | Stikkord | Dokumentnummer | Revisjonsdato | Godkjent av | Godkjenningsdato | Forfatter | Gyldig fra |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
    ));
    for entry in entries {
        let p = &entry.fields;
        let name = entry.source.relative.to_string_lossy();
        let row = [
            name.as_ref(),
            &p.owner,
            &p.revision,
            entry.status(),
            &crate::library::display_date(&p.review_date),
            &p.tags,
            &p.number,
            &crate::library::display_date(&p.revision_date),
            if p.managed() { &p.approved_by } else { "" },
            &crate::library::display_date(if p.managed() { &p.approval_date } else { "" }),
            p.author_name(),
            &crate::library::display_date(&p.valid_from),
        ]
        .map(escape);
        text.push_str(&format!("| {} |\n", row.join(" | ")));
    }
    text
}

pub struct Release {
    pub folder: PathBuf,
    date: String,
    day: String,
    rows: Vec<[String; 6]>,
    project: Option<crate::project::Values>,
    drafts: bool,
    pub profile: ark_desktop::pdf::Profile,
    pub pattern: String,
}

pub fn escape(value: &str) -> String {
    let mut clean = String::new();
    for c in value.chars() {
        if r"\[]()*_`<>|#&~=!".contains(c) {
            clean.push('\\');
        }
        clean.push(if c.is_control() { ' ' } else { c });
    }
    clean
}

fn link(path: &Path) -> String {
    let url = path
        .iter()
        .map(|p| p.to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    let mut encoded = String::new();
    for b in url.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            encoded.push(b as char)
        } else {
            encoded.push_str(&format!("%{b:02X}"))
        }
    }
    encoded
}

impl Release {
    pub fn start(parent: &Path, date: String, day: &str, drafts: bool) -> io::Result<Self> {
        for n in 1..=10000 {
            let suffix = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            let folder = parent.join(tr_format!(
                "Publication {}{suffix}",
                "Publikasjon {}{suffix}",
                crate::locale::dates().filename(day)
            ));
            match fs::create_dir(&folder) {
                Ok(()) => {
                    return Ok(Self {
                        folder,
                        date,
                        day: day.into(),
                        rows: vec![],
                        project: None,
                        drafts,
                        profile: Default::default(),
                        pattern: "{filename}".into(),
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other(tr(
            "No free publication folder name.",
            "Ingen ledige navn for publiseringsmappen.",
        )))
    }

    pub fn add(
        &mut self,
        source: &Source,
        confirm: impl FnOnce(&Preview) -> bool,
    ) -> io::Result<PathBuf> {
        let text = source.read()?;
        Document::settings_update(&text, |_| {})?;
        let mut doc = Document::from_markdown(&text);
        let props = source.resolve(&mut doc)?;
        if !props.can_publish(props.changed(&doc, source), self.drafts) {
            return Err(io::Error::other(tr(
                "Check the document status before publishing.",
                "Sjekk dokumentstatus før publisering.",
            )));
        }
        let mut preview = Preview::load(source, &self.date)?;
        let bytes = preview.checked_pdf(self.profile.clone(), confirm)?;
        source.verify()?;
        if props.changed(&doc, source) {
            return Err(file_io::changed());
        }
        let filename = template::filename(&self.pattern, &source.path, &props, "pdf")?;
        // A temporary selection can span roots. Keep absolute paths out of both
        // the publication tree and the portable register.
        let relative = if source.relative.is_absolute() {
            Path::new(source.path.file_name().unwrap())
        } else {
            &source.relative
        };
        if relative
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err(io::Error::other(tr(
                "Invalid publication path.",
                "Ugyldig publiseringssti.",
            )));
        }
        let target = self.folder.join(relative).with_file_name(filename);
        let dir = target.parent().unwrap();
        fs::create_dir_all(dir)?;
        if !dir.canonicalize()?.starts_with(self.folder.canonicalize()?) {
            return Err(io::Error::other(tr(
                "Output directory changed.",
                "Utdatamappen er endret.",
            )));
        }
        let pdf = if self.pattern == "{filename}" {
            create_unique(&target, &bytes)?.0
        } else {
            write_new(target, &bytes)?
        };
        let title = props.display_title();
        if self.rows.is_empty() {
            self.project = source.project.as_ref().map(|p| p.values.clone());
        }
        self.rows.push([
            format!(
                "[{}]({})",
                escape(title),
                link(pdf.strip_prefix(&self.folder).unwrap())
            ),
            escape(props.author_name()),
            escape(&props.number),
            escape(&props.revision),
            escape(props.printed_status()),
            preview.paper.page_count().to_string(),
        ]);
        Ok(pdf)
    }

    pub fn finish(&mut self, success: usize, total: usize) -> io::Result<()> {
        let title = self
            .project
            .as_ref()
            .map(|p| p.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(tr("Publication", "Publikasjon"));
        let mut index = format!(
            "{INDEX_MARKER}\n\n# {} · {}\n\n",
            escape(title),
            crate::library::display_date(&self.day)
        );
        if let Some(project) = &self.project {
            let byline = [&project.company, &project.client, &project.website]
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(|s| escape(s))
                .collect::<Vec<_>>()
                .join(" · ");
            if !byline.is_empty() {
                index.push_str(&format!("{byline}\n\n"))
            }
        }
        let visible: Vec<_> = (0..6)
            .filter(|&i| matches!(i, 0 | 4 | 5) || self.rows.iter().any(|r| !r[i].is_empty()))
            .collect();
        let mut write_row = |cells: [&str; 6]| {
            let row = visible
                .iter()
                .map(|&i| cells[i])
                .collect::<Vec<_>>()
                .join(" | ");
            index.push_str(&format!("| {row} |\n"));
        };
        write_row([
            tr("Document", "Dokument"),
            tr("Author", "Forfatter"),
            tr("Document number", "Dokumentnummer"),
            tr("Revision", "Revisjon"),
            "Status",
            tr("Pages", "Sider"),
        ]);
        write_row(["---", "---", "---", "---", "---", "---:"]);
        for row in &self.rows {
            write_row(row.each_ref().map(String::as_str))
        }
        index.push_str(&tr_format!(
            "\n{success} of {total} selected documents published.\n",
            "\n{success} av {total} valgte dokumenter publisert.\n"
        ));
        if success < total {
            index.push_str(tr(
                "\n**Incomplete publication**\n",
                "\n**Ufullstendig publikasjon**\n",
            ));
        }
        file_io::write_checked(&self.folder.join("Index.md"), index.as_bytes(), None)?;
        Ok(())
    }
}

fn write_new(path: PathBuf, bytes: &[u8]) -> io::Result<PathBuf> {
    if path.symlink_metadata().is_ok() {
        return Err(io::Error::other(tr_format!(
            "Name already in use · {}",
            "Navnet er i bruk · {}",
            path.display()
        )));
    }
    file_io::write_checked(&path, bytes, None)?;
    Ok(path)
}

#[derive(Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Export {
    pub pattern: String,
    pub alternate_pattern: String,
    pub markdown: bool,
    #[serde(default, alias = "archive", deserialize_with = "restore_format")]
    pub format: ark_desktop::pdf::Format,
    #[serde(skip)]
    pub profile: ark_desktop::pdf::Profile,
    pub combined: bool,
    #[serde(default)]
    pub front: Option<crate::publication::Publication>,
    #[serde(default)]
    pub visible: bool,
    pub layout: Changes,
}
// Earlier form drafts stored a boolean PDF/A selection.
pub fn restore_format<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<ark_desktop::pdf::Format, D::Error> {
    use ark_desktop::pdf::Format;
    use serde::Deserialize;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Legacy(bool),
        Current(Format),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::Legacy(true) => Format::PdfA2b,
        Saved::Legacy(false) => Format::Standard,
        Saved::Current(f) => f,
    })
}

impl Default for Export {
    fn default() -> Self {
        Self {
            pattern: "{filename}".into(),
            alternate_pattern: tr("Combined", "Samlet").into(),
            markdown: false,
            format: Default::default(),
            profile: Default::default(),
            combined: false,
            front: None,
            visible: false,
            layout: Changes::default(),
        }
    }
}
impl Export {
    pub fn extension(&self) -> &'static str {
        if self.markdown { "md" } else { "pdf" }
    }
    fn prepared(&self, source: &Source) -> io::Result<(Document, crate::library::Properties)> {
        let original = source.read()?;
        source.verify_project()?;
        Document::settings_update(&original, |_| {})?;
        let mut doc = Document::from_markdown(&original);
        doc.path = Some(source.path.clone());
        let props = source.output(&mut doc)?;
        let mut output = props.clone();
        self.layout
            .layout(&mut doc.settings, &props, &mut output, &mut vec![])?;
        for (literal, pattern) in [
            (&mut doc.settings.header, output.header_template.as_ref()),
            (&mut doc.settings.footer, output.footer_template.as_ref()),
        ] {
            if let Some(pattern) = pattern
                && template::render(pattern, &output).as_ref().ok() == Some(literal)
            {
                *literal = template::for_output(pattern, &output)?;
            }
        }
        template::page_dates(&mut doc, &props);
        Ok((doc, props))
    }
    pub fn preview(&self, source: &Source, date: &str) -> io::Result<Preview> {
        let (doc, _) = self.prepared(source)?;
        Preview::compose(&doc, date, &source.images)
    }
    pub fn write(
        &self,
        source: &Source,
        folder: Option<&Path>,
        date: &str,
        confirm: impl FnOnce(&Preview) -> bool,
    ) -> io::Result<PathBuf> {
        let (props, bytes) = if self.markdown {
            let original = source.read()?;
            let props = source.output(&mut Document::from_markdown(&original))?;
            (props, original.into_bytes())
        } else {
            let (doc, props) = self.prepared(source)?;
            let mut preview = Preview::compose(&doc, date, &source.images)?;
            (props, preview.checked_pdf(self.profile.clone(), confirm)?)
        };
        let name = template::filename(&self.pattern, &source.path, &props, self.extension())?;
        let target = folder
            .unwrap_or_else(|| source.path.parent().unwrap())
            .join(name);
        source.verify()?;
        write_new(target, &bytes)
    }

    pub fn book(
        &self,
        sources: &[Source],
        date: &str,
        progress: impl FnMut(usize) -> bool,
    ) -> io::Result<Preview> {
        self.compose_book(sources, date, progress, None, chapters::parse)
    }

    // Parse each chapter with its own path and references. Only the in-memory
    // blocks are combined, so numbering and contents run across the whole book.
    // Always prepare and check each source before parsing its rendered text.
    fn compose_book(
        &self,
        sources: &[Source],
        date: &str,
        mut progress: impl FnMut(usize) -> bool,
        layout: Option<&mut PreviewLayout>,
        mut parse: impl FnMut(&str, &Path) -> Vec<markdown::Block>,
    ) -> io::Result<Preview> {
        use markdown::BlockKind;
        let first = sources.first().ok_or_else(|| {
            io::Error::other(tr(
                "Select at least one chapter.",
                "Velg minst ett kapittel.",
            ))
        })?;
        let (mut book, fields) = self.prepared(first)?;
        // A combined publication must never inherit the first chapter's private fields.
        let first_metadata = book.settings.page_metadata(&book.title());
        book.settings.pdf_metadata = Default::default();
        let first_cover = book.settings.title_page.clone();
        let name = template::filename(&self.pattern, &first.path, &fields, "pdf")?;
        let front = self
            .front
            .as_ref()
            .or_else(|| first.project.as_ref()?.rules.publication.as_ref());
        if let Some(front) = front {
            front.apply(
                &mut book.settings,
                &name,
                first.project.as_ref().map(|p| &p.values),
            );
            // Resolve the asset before replacing the book path with its output name.
            if let Some(pdf) = &mut book.settings.title_page.pdf {
                pdf.rebase(first.project.as_ref().map(|p| p.path.as_path()), None)?;
            }
        } else if book.settings.title_page.pdf.take().is_some() {
            book.settings.title_page.enabled = false;
        }
        if let Some(project) = &first.project {
            let meta = &mut book.settings.pdf_metadata;
            if meta.author.trim().is_empty() {
                meta.author.clone_from(&project.values.author);
            }
            if meta.organization.trim().is_empty() {
                meta.organization.clone_from(&project.values.company);
            }
            if meta.title.trim().is_empty() && !book.settings.title_page.enabled {
                meta.title.clone_from(&project.values.name);
            }
        }
        let mut inserts = crate::inserts::Batch {
            layout: book.settings.layout.clone(),
            ..Default::default()
        };
        let mut chapters = Vec::with_capacity(sources.len());
        let mut files = Vec::with_capacity(sources.len());
        let mut generated_titles = vec![];
        // Numbered title IDs belong to each source file. Allocate book-local IDs
        // without changing the chapter or inheriting unused title settings.
        let mut title_pages = std::collections::BTreeMap::new();
        let mut blocks = vec![];
        let mut issues = BTreeSet::new();
        let mut offset = 0;
        for (index, source) in sources.iter().enumerate() {
            if !progress(index) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let next;
            let (doc, properties) = if index == 0 {
                (&book, &fields)
            } else {
                next = self.prepared(source)?;
                (&next.0, &next.1)
            };
            if let Some(project) = &source.project {
                inserts.append(
                    project,
                    Some(&source.relative),
                    doc,
                    &mut blocks,
                    &mut chapters,
                    &mut offset,
                )?;
            }
            let chapter = parse(&doc.text, &source.path);
            // The publication owns the book title and global contents. Preserve
            // numbered title pages and local lists from each chapter.
            let mut without_front = Vec::with_capacity(chapter.len());
            let mut source_blocks = chapter.into_iter().peekable();
            let mut numbers = std::collections::BTreeMap::new();
            while let Some(mut block) = source_blocks.next() {
                if let BlockKind::Title(n) = &mut block.kind {
                    if let Some(&id) = numbers.get(n) {
                        *n = id;
                    } else {
                        let mut page = doc.settings.title(*n).clone();
                        if let Some(pdf) = &mut page.pdf {
                            pdf.rebase(Some(&source.path), None)?;
                        }
                        if page.title.trim().is_empty()
                            && page.subtitle.trim().is_empty()
                            && page.details.trim().is_empty()
                        {
                            page.title = doc.title();
                        }
                        let id = title_pages.len() as u32 + 1;
                        numbers.insert(*n, id);
                        title_pages.insert(id, page);
                        *n = id;
                    }
                }
                if matches!(block.kind, BlockKind::Contents { local: false, .. })
                    && without_front
                        .last()
                        .is_some_and(|b: &markdown::Block| matches!(b.kind, BlockKind::PageBreak))
                    && source_blocks
                        .peek()
                        .is_some_and(|b| matches!(b.kind, BlockKind::PageBreak))
                {
                    // The toolbar's isolated contents page owns this pair.
                    without_front.pop();
                    source_blocks.next();
                } else if !matches!(block.kind, BlockKind::Contents { local: false, .. }) {
                    without_front.push(block);
                }
            }
            let mut chapter = without_front;
            if front.is_some_and(|p| p.add_missing_titles)
                && !chapter.iter().any(|b| {
                    matches!(b.kind, BlockKind::Heading(1)) && b.quote_depth == 0 && !b.item
                })
            {
                // The first chapter's own cover was replaced by the book's.
                // Never promote a Markdown example inside a fenced code block.
                let cover = if index == 0 {
                    &first_cover
                } else {
                    &doc.settings.title_page
                };
                let heading = if !properties.name.trim().is_empty() {
                    properties.name.trim().to_owned()
                } else if cover.enabled && !cover.title.trim().is_empty() {
                    cover.title.trim().to_owned()
                } else {
                    source
                        .path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                };
                generated_titles.push(format!("{} → {heading}", source.relative.display()));
                let mut title = markdown::Block::default();
                title.kind = BlockKind::Heading(1);
                title.spans.push(markdown::Span {
                    text: heading,
                    ..Default::default()
                });
                chapter.insert(0, title);
            }
            if book.settings.contents
                && !chapter
                    .iter()
                    .any(|b| matches!(b.kind, BlockKind::Heading(level) if book.settings.contents_depth.includes(level)))
            {
                issues.insert(tr_format!("{} · Missing from the table of contents. Check the heading level or use document names as chapter headings.", "{} · Mangler i innholdsfortegnelsen. Sjekk overskriftsnivået eller bruk dokumentnavn som kapitteloverskrifter.",
                    source.relative.display()
                ));
            }
            for issue in ark_desktop::export::issues(doc, &chapter, Some(&first.images)) {
                issues.insert(format!("{} · {issue}", source.relative.display()));
            }
            for block in &mut chapter {
                if let Some(id) = &block.note_id {
                    block.note_placement = Some(doc.settings.notes.placement_for(id));
                }
            }
            offset = renumber(&mut chapter, offset);
            if !blocks.is_empty() {
                let mut page = markdown::Block::default();
                page.kind = BlockKind::PageBreak;
                blocks.push(page);
            }
            chapters.push(ChapterMargins {
                start_block: blocks.len(),
                metadata: if index == 0 {
                    first_metadata.clone()
                } else {
                    doc.settings.page_metadata(&doc.title())
                },
                language: doc.callout_language(None),
                contents_path: front.map(|f| f.groups.path(source)).unwrap_or_default(),
                header: doc.settings.header.clone(),
                footer: doc.settings.footer.clone(),
                filename: doc.title(),
            });
            files.push((source, blocks.len()..blocks.len() + chapter.len()));
            blocks.extend(chapter);
        }
        if let Some(project) = &first.project {
            inserts.append(
                project,
                None,
                &book,
                &mut blocks,
                &mut chapters,
                &mut offset,
            )?;
        }
        book.settings.title_pages = title_pages;
        // Chapter exceptions belong to chapter pages. An explicitly enabled
        // book margin uses the project template on the generated pages, unless
        // the user supplied a template for this export.
        if let (Some(front), Some(project)) = (front, &first.project) {
            for (i, (margin, rule, temporary)) in [
                (
                    &mut book.settings.header,
                    &project.rules.header,
                    &self.layout.header,
                ),
                (
                    &mut book.settings.footer,
                    &project.rules.footer,
                    &self.layout.footer,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                if temporary.is_none()
                    && let Some(pattern) = rule
                    && crate::publication::has_text(pattern)
                    && ((front.cover.enabled && front.margins.title[i] == Some(true))
                        || (front.contents && front.margins.contents[i] == Some(true)))
                {
                    let rendered = template::for_output(pattern, &fields)?;
                    margin.left = rendered.left;
                    margin.center = rendered.center;
                    margin.right = rendered.right;
                }
            }
        }
        template::page_dates(&mut book, &fields);
        links::resolve(&files, &mut blocks, &mut issues);
        markdown::number_headings(&mut blocks);
        book.path = Some(name.into());
        let mut preview = Preview::pages(
            &book,
            &blocks,
            date,
            issues,
            &first.images,
            &chapters,
            layout,
        )?;
        preview.paper.install_sheets(inserts.sheets)?;
        let layout = &book.settings.layout;
        let file = first.relative.display();
        let heading = layout.heading1_break.label();
        let fill = layout.pagination_balance.clamp(-2, 2);
        let tuning = layout.fine_tuning_step();
        let summary = tr_format!(
            "Pagination from {file} · Heading 1: {heading} · Page fill {fill:+} · Fine-tuning {tuning:+}",
            "Paginering fra {file} · Overskrift 1: {heading} · Sidefylling {fill:+} · Finjustering {tuning:+}"
        );
        preview.pagination_source = Some((first.path.clone(), summary));
        preview.generated_titles = generated_titles;
        Ok(preview)
    }
    pub fn write_book(
        &self,
        sources: &[Source],
        folder: &Path,
        date: &str,
        mut progress: impl FnMut(usize) -> bool,
        confirm: impl FnOnce(&Preview) -> bool,
    ) -> io::Result<PathBuf> {
        let mut preview = self.book(sources, date, &mut progress)?;
        let bytes = preview.checked_pdf(self.profile.clone(), confirm)?;
        let name = preview.combined_name.as_deref().expect("book filename");
        for source in sources {
            source.verify()?;
        }
        crate::inserts::verify(sources)?;
        if !progress(sources.len()) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        write_new(folder.join(name), &bytes)
    }
}

pub(crate) fn renumber(chapter: &mut [markdown::Block], offset: usize) -> usize {
    use markdown::BlockKind;
    let mut highest = offset;
    for block in chapter {
        if let BlockKind::Footnote(number) = &mut block.kind {
            *number += offset;
            highest = highest.max(*number);
        }
        let cells = match &mut block.kind {
            BlockKind::TableRow { cells, .. } => cells.as_mut_slice(),
            _ => &mut [],
        };
        for span in block.spans.iter_mut().chain(cells.iter_mut().flatten()) {
            if let Some(number) = &mut span.footnote {
                *number += offset;
                highest = highest.max(*number);
                span.text = number.to_string();
                span.link = Some(format!("#linje-footnote-{number}"));
            }
        }
    }
    highest
}
