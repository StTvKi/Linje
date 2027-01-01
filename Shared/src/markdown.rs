use crate::locale::{Language, pick as tr, tr_format};
mod charts;
#[cfg(target_os = "macos")]
mod edit;
#[cfg(target_os = "macos")]
mod macos;
pub use charts::{ChartBinding, chart_binding, refresh_table_charts};
mod tracking;
#[cfg(target_os = "macos")]
use macos::parse_inner;
pub use tracking::Tracking;
#[cfg(windows)]
mod windows;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(windows)]
use windows::parse_inner;

use crate::syntax::{self, Token};
/// A resolved book link points into the composed blocks, even if its note
/// is later moved to the end of the book. Never serialized to Markdown.
#[derive(Clone, Copy, Debug)]
pub enum BookTarget {
    Heading(usize),
    Chapter(usize),
}

#[derive(Clone, Debug, Default)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub underline: bool,
    pub highlight: bool,
    pub script: i32,
    pub footnote: Option<usize>,
    pub math: Option<Arc<crate::math::Expression>>,
    pub tokens: Vec<(Range<usize>, Token)>,
    pub link: Option<String>,
    pub book_target: Option<BookTarget>,
    pub title: Option<String>,
    pub image: Option<ImageSource>,
    pub image_width: Option<f64>,
    pub source: Option<Range<usize>>,
}

impl Span {
    /// Image dimensions in points, limited by the column and usable page height.
    pub fn image_size(&self, pixels_w: f64, pixels_h: f64, width: f64, height: f64) -> (f64, f64) {
        let max_width = self.image_width.unwrap_or(width).min(width);
        let ratio = (max_width / pixels_w)
            .min(height * 0.72 / pixels_h)
            .min(1.0);
        (pixels_w * ratio, pixels_h * ratio)
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ImageSource {
    Local(PathBuf),
    Remote(String),
    Unavailable,
}

#[derive(Clone, Debug)]
pub enum BlockKind {
    Text,
    Heading(usize),
    Code,
    Rule,
    PageBreak,
    Title(u32),
    Contents {
        local: bool,
        depth: Option<crate::document::ContentsDepth>,
        title: String,
    },
    Math,
    Footnote(usize),
    TableRow {
        header: bool,
        cells: Vec<Vec<Span>>,
        alignments: Vec<usize>,
    },
}

/// Store the source of a calculation failure. The display language may
/// change while these blocks are still in use by a preview or a batch job.
#[derive(Clone, Copy, Debug)]
pub struct CalculationError {
    cell: crate::sheet::Cell,
    code: &'static str,
}

impl std::fmt::Display for CalculationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} · {} {}",
            crate::sheet::address(self.cell),
            self.code,
            crate::locale::calculation_message(self.code)
        )
    }
}

#[derive(Clone)]
pub struct Block {
    /// Stable Markdown identity on a resolved definition. The numeric key in
    /// BlockKind and Span is only a local handle for this parse.
    pub note_id: Option<String>,
    pub(crate) note_end: Option<usize>,
    /// Binder resolves per-file settings before joining independent namespaces.
    pub note_placement: Option<crate::document::NotePlacement>,
    pub kind: BlockKind,
    /// Prepared PDF page index and whether to fit within running margins.
    pub sheet: Option<(usize, bool)>,
    /// Native calculation table header, including in a mixed publication.
    pub(crate) calculation_table: bool,
    /// Normalised zero and endpoint of a labelled horizontal bar.
    pub bar: Option<(f64, f64)>,
    pub(crate) omit_heading_number: bool,
    pub omit_from_contents: bool,
    pub heading_number: Option<String>,
    pub calculation_error: Option<CalculationError>,
    pub spans: Vec<Span>,
    pub source_start: Option<usize>,
    pub tracking: Option<Tracking>,
    pub indent: usize,
    pub quote_depth: usize,
    pub(crate) quote_id: Option<isize>,
    pub item: bool,
    /// Identity of the innermost Markdown list within this parse. Adjacent
    /// lists may have the same indentation and consecutive visible numbers.
    pub list_id: Option<isize>,
    pub definition_term: bool,
    pub definition: bool,
    pub marker: Option<String>,
    pub task: Option<(usize, bool)>,
    pub alert: Option<&'static str>,
    pub language: Option<String>,
    pub(crate) diagram: OnceLock<crate::mermaid::DiagramResult>,
}

impl Default for Block {
    fn default() -> Self {
        Self {
            kind: BlockKind::Text,
            note_id: None,
            note_end: None,
            note_placement: None,
            sheet: None,
            calculation_table: false,
            bar: None,
            omit_heading_number: false,
            omit_from_contents: false,
            heading_number: None,
            calculation_error: None,
            spans: Vec::new(),
            source_start: None,
            tracking: None,
            indent: 0,
            quote_depth: 0,
            quote_id: None,
            item: false,
            list_id: None,
            definition_term: false,
            definition: false,
            marker: None,
            task: None,
            alert: None,
            language: None,
            diagram: OnceLock::new(),
        }
    }
}

impl Block {
    pub fn title_number(&self) -> Option<u32> {
        match self.kind {
            BlockKind::Title(number) => Some(number),
            _ => None,
        }
    }
}

/// Settings written on the marker apply only to that list.
pub fn contents_options<'a>(
    marker: Option<&'a Block>,
    settings: &'a crate::document::Settings,
) -> (crate::document::ContentsDepth, &'a str) {
    if let Some(BlockKind::Contents { depth, title, .. }) = marker.map(|b| &b.kind) {
        (
            depth.unwrap_or(settings.contents_depth),
            if title.is_empty() {
                settings.contents_label()
            } else {
                title
            },
        )
    } else {
        (settings.contents_depth, settings.contents_label())
    }
}

// Only the native parsers' block HTML events may create layout markers.
fn page_marker(raw: &str) -> Option<BlockKind> {
    let raw = raw.trim();
    if raw.contains(['\n', '\r']) {
        return None;
    }
    let command = raw.strip_prefix("<!-- linje:")?.strip_suffix(" -->")?;
    Some(match command {
        "pagebreak" => BlockKind::PageBreak,
        _ if command.starts_with("contents") => {
            let (prefix, title) = command.split_once(" | ").unwrap_or((command, ""));
            let mut words = prefix.split_whitespace();
            if words.next()? != "contents" || title.contains("-->") {
                return None;
            }
            let mut level = words.next();
            let local = level == Some("local");
            if local {
                level = words.next();
            }
            let depth = match level {
                Some(value) => Some(
                    crate::document::ContentsDepth::try_from(value.parse::<usize>().ok()?).ok()?,
                ),
                None => None,
            };
            if words.next().is_some() {
                return None;
            }
            BlockKind::Contents {
                local,
                depth,
                title: title.trim().into(),
            }
        }
        _ => {
            let text = command.strip_prefix("title ")?;
            let number = text.parse::<u32>().ok()?;
            if number == 0 || number.to_string() != text {
                return None;
            }
            BlockKind::Title(number)
        }
    })
}

/// Resolve the automatic front once, without altering the saved switches.
/// When a document starts with its own title marker, keep the automatic
/// contents after that title. Later title markers are still ordinary blocks.
pub struct FrontPlacement {
    pub leading_title: Option<u32>,
    pub automatic_contents: bool,
}
impl FrontPlacement {
    pub fn new(blocks: &[Block], settings: &crate::document::Settings) -> Self {
        let automatic_contents = settings.contents
            && !blocks
                .iter()
                .any(|b| matches!(b.kind, BlockKind::Contents { local: false, .. }));
        Self {
            leading_title: blocks
                .first()
                .and_then(Block::title_number)
                .filter(|_| automatic_contents && !settings.title_page.enabled),
            automatic_contents,
        }
    }
}

/// A local list covers the descendants of the preceding heading, including
/// earlier siblings in the same section. Never cross a Binder file boundary.
pub fn contents_scope(
    blocks: &[Block],
    at: usize,
    chapter: std::ops::Range<usize>,
) -> std::ops::Range<usize> {
    let Some((parent, level)) = (chapter.start..at)
        .rev()
        .find_map(|i| match blocks[i].kind {
            BlockKind::Heading(level) => Some((i, level)),
            _ => None,
        })
    else {
        return chapter;
    };
    let end = (parent + 1..chapter.end)
        .find(|&i| matches!(blocks[i].kind, BlockKind::Heading(n) if n<=level))
        .unwrap_or(chapter.end);
    parent + 1..end
}

impl Block {
    pub fn is_chapter_heading(&self) -> bool {
        matches!(self.kind, BlockKind::Heading(1)) && self.quote_depth == 0 && !self.item
    }

    /// Prose and lists share Writer's body tracking. Captions, quotations
    /// and callouts have their own typography.
    pub fn is_body_text(&self, previous: &[Block]) -> bool {
        matches!(self.kind, BlockKind::Text)
            && self.quote_depth == 0
            && self.alert.is_none()
            && self.spans.iter().all(|span| span.image.is_none())
            && !previous.last().is_some_and(|image| {
                Self::image_caption(image, self) && Self::has_figure_text(image, Some(self))
            })
    }

    // Merely being short and near an image is enough for keeping text
    // together, but not for hiding an existing caption.
    pub fn has_figure_text(block: &Block, next: Option<&Block>) -> bool {
        let Some((image, rest)) = block.spans.split_first() else {
            return false;
        };
        if image.image.is_none() {
            return false;
        }
        let spans = match rest {
            [] => match next {
                Some(text) if Self::image_caption(block, text) => &text.spans[..],
                _ => return false,
            },
            rest if rest.iter().all(|s| s.image.is_none()) => rest,
            _ => return false,
        };
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        if text == image.text.trim()
            || image
                .title
                .as_deref()
                .is_some_and(|title| text == title.trim())
            || spans.iter().all(|s| s.italic || s.text.trim().is_empty())
        {
            return true;
        }
        let label = text
            .split(|c: char| !c.is_alphabetic())
            .next()
            .unwrap_or_default();
        let rest = text[label.len()..].trim_start_matches('.').trim_start();
        matches!(
            label.to_lowercase().as_str(),
            "fig" | "figur" | "figure" | "bilde" | "illustrasjon" | "image" | "illustration"
        ) && (rest.starts_with(char::is_numeric) || rest.starts_with([':', '–', '—', '-']))
    }

    // A short standalone paragraph directly below a standalone image can
    // describe it. A colon ending the paragraph instead introduces what follows.
    pub(crate) fn image_caption(image: &Block, text: &Block) -> bool {
        matches!(image.kind, BlockKind::Text)
            && matches!(image.spans.as_slice(), [span] if span.image.is_some())
            && matches!(text.kind, BlockKind::Text)
            && !image.item
            && !text.item
            && text.alert.is_none()
            && !text.definition
            && !text.definition_term
            && image.indent == text.indent
            && image.quote_depth == text.quote_depth
            && text.spans.iter().all(|s| s.image.is_none())
            && text
                .spans
                .last()
                .is_some_and(|s| !s.text.trim_end().ends_with(':'))
    }

    pub fn heading(&self) -> Option<(usize, String)> {
        match self.kind {
            BlockKind::Heading(level) => Some((level, span_text(&self.spans))),
            _ => None,
        }
    }

    pub(crate) fn note_range(&self) -> Option<Range<usize>> {
        self.note_id.as_ref()?;
        let start = self.source_start?;
        let end = self.note_end?;
        Some(start..end + 1)
    }

    pub fn diagram(&self) -> Option<&Arc<crate::mermaid::Scene>> {
        self.diagram_result()?.as_ref().ok()
    }

    fn diagram_result(&self) -> Option<&crate::mermaid::DiagramResult> {
        let is_mermaid = self
            .language
            .as_deref()
            .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"));
        is_mermaid.then(|| {
            self.diagram
                .get_or_init(|| crate::mermaid::cached(&span_text(&self.spans)))
        })
    }
}

pub struct DiagramNotice {
    pub message: String,
    pub source: Option<Range<usize>>,
}

impl DiagramNotice {
    pub fn first(blocks: &[Block], text: &str) -> Option<Self> {
        Self::all(blocks, text).next()
    }

    pub fn all<'a>(blocks: &'a [Block], text: &'a str) -> impl Iterator<Item = Self> + 'a {
        let mut positions = None;
        blocks.iter().filter_map(move |block| {
            let error = block.diagram_result()?.as_ref().err()?;
            let positions = positions.get_or_insert_with(|| SourcePositions::new(text));
            // Code spans carry the position of the body. A block can instead start at the fence.
            let line = block
                .spans
                .iter()
                .find_map(|span| span.source.as_ref())
                .and_then(|range| positions.characters.get(range.start))
                .map(|byte| {
                    positions
                        .lines
                        .partition_point(|start| start <= byte)
                        .saturating_sub(1)
                        + error.line
                })
                .filter(|&line| line < positions.lines.len());
            let source = line
                .and_then(|line| {
                    let start = positions.line_start(line)?;
                    let byte = positions.lines[line];
                    let length = text[byte..]
                        .lines()
                        .next()
                        .map_or(0, |line| line.chars().count());
                    Some(start..start + length)
                })
                .or_else(|| block.source_start.map(|start| start..start));
            let message = if let Some(line) = line {
                tr_format!(
                    "Mermaid line {} · {}",
                    "Mermaid, linje {} · {}",
                    line + 1,
                    error.message
                )
            } else {
                format!("Mermaid · {}", error.message)
            };
            Some(Self { message, source })
        })
    }
}

pub struct Heading {
    pub level: usize,
    pub title: String,
    pub number: Option<String>,
    pub start: usize,
}

pub struct EditorNote {
    pub id: String,
    pub definition: Range<usize>,
    pub references: Vec<Range<usize>>,
    pub preview: String,
}

#[derive(Default)]
pub struct EditorContent {
    pub notes: Vec<EditorNote>,
    pub targets: Vec<EditTarget>,
    pub headings: Vec<Heading>,
    pub word_count: usize,
}

impl EditorContent {
    pub fn from_blocks(blocks: &[Block]) -> Self {
        let mut content = Self::default();
        let mut references = std::collections::HashMap::<usize, Vec<Range<usize>>>::new();
        for block in blocks {
            let cells = match &block.kind {
                BlockKind::TableRow { cells, .. } => cells.as_slice(),
                _ => &[],
            };
            for span in block.spans.iter().chain(cells.iter().flatten()) {
                if let (Some(key), Some(range)) = (span.footnote, &span.source) {
                    references.entry(key).or_default().push(range.clone());
                }
            }
        }
        for block in blocks {
            if let BlockKind::TableRow { cells, .. } = &block.kind {
                content.word_count += cells
                    .iter()
                    .map(|cell| count_words(&span_text(cell)))
                    .sum::<usize>();
                continue;
            }
            let text = span_text(&block.spans);
            if let BlockKind::Footnote(key) = block.kind
                && let (Some(id), Some(definition), Some(refs)) =
                    (&block.note_id, block.note_range(), references.remove(&key))
            {
                content.notes.push(EditorNote {
                    id: id.clone(),
                    definition,
                    references: refs,
                    preview: text.chars().take(480).collect(),
                });
            }
            content.word_count += count_words(&text);
            if let BlockKind::Heading(level) = &block.kind
                && let Some(start) = block.source_start
            {
                content.headings.push(Heading {
                    level: *level,
                    title: text.trim().to_owned(),
                    number: block.heading_number.clone(),
                    start,
                });
            }
        }
        content
    }
}

fn span_text(spans: &[Span]) -> String {
    spans.iter().map(|span| span.text.as_str()).collect()
}

fn count_words(text: &str) -> usize {
    text.split(|ch: char| {
        !(ch.is_alphanumeric() || matches!(ch, '-' | '\'' | '’' | '\u{0300}'..='\u{036f}'))
    })
    .filter(|word| word.chars().any(char::is_alphanumeric))
    .count()
}

// Growing a multi-megabyte index incrementally can leave a large memory
// footprint after each parse on macOS. Reserve once, including the end offset
// used when restoring formulas.
pub fn character_offsets(text: &str) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(text.chars().count() + 1);
    offsets.extend(text.char_indices().map(|(byte, _)| byte));
    offsets
}

struct SourcePositions<'a> {
    text: &'a str,
    lines: Vec<usize>,
    characters: Vec<usize>,
    tracking: Vec<usize>,
    details: Vec<Range<usize>>,
}

impl<'a> SourcePositions<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            lines: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
            characters: character_offsets(text),
            tracking: Vec::new(),
            details: Vec::new(),
        }
    }

    fn character(&self, byte: usize) -> usize {
        self.characters.partition_point(|&start| start < byte)
    }

    fn line_start(&self, line: usize) -> Option<usize> {
        self.lines.get(line).map(|&byte| self.character(byte))
    }
}

struct ParsedSource {
    // Linked chart diagnostics and lazily parsed diagrams carry translated messages.
    language: Language,
    source: String,
    path: Option<PathBuf>,
    blocks: Arc<[Block]>,
}

pub fn parse_shared(source: &str, path: Option<&Path>) -> Arc<[Block]> {
    static LAST_PARSED: Mutex<Option<Arc<ParsedSource>>> = Mutex::new(None);
    let language = Language::current();
    // Release the lock before asking the native parser to do any work.
    let previous = LAST_PARSED
        .lock()
        .unwrap()
        .as_ref()
        .filter(|cached| cached.language == language && cached.path.as_deref() == path)
        .cloned();
    if let Some(cached) = &previous
        && cached.source == source
    {
        return cached.blocks.clone();
    }
    let blocks: Arc<[Block]> = crate::platform::pool(|| {
        #[cfg(target_os = "macos")]
        if let Some(cached) = previous
            && let Some(blocks) = edit::reparse(&cached.source, &cached.blocks, source, path)
        {
            return blocks;
        }
        parse(source, path)
    })
    .into();
    *LAST_PARSED.lock().unwrap() = Some(Arc::new(ParsedSource {
        language,
        source: source.to_owned(),
        path: path.map(Path::to_path_buf),
        blocks: blocks.clone(),
    }));
    blocks
}

/// Resolve the parser's local URL lexically, without opening a file.
pub fn local_link(link: &str, source: &Path) -> Option<(PathBuf, String)> {
    if link.contains('?') {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSString, NSURL};
        // Foundation resolves relative URLs against the Markdown source at parse time.
        let base = NSURL::fileURLWithPath(&NSString::from_str(source.to_str()?));
        let url = NSURL::URLWithString_relativeToURL(&NSString::from_str(link), Some(&base))?;
        if !url.isFileURL() || url.host().is_some_and(|h| !h.is_empty()) {
            return None;
        }
        let fragment = link.split_once('#').map_or("", |(_, f)| f);
        let decoded = NSString::from_str(fragment).stringByRemovingPercentEncoding()?;
        Some((PathBuf::from(url.path()?.to_string()), decoded.to_string()))
    }
    #[cfg(windows)]
    {
        let url = url::Url::from_file_path(source).ok()?.join(link).ok()?;
        if url.scheme() != "file" || url.host_str().is_some() {
            return None;
        }
        let fragment = percent_encoding::percent_decode_str(url.fragment().unwrap_or_default())
            .decode_utf8()
            .ok()?
            .into_owned();
        Some((url.to_file_path().ok()?, fragment))
    }
}

pub fn parse(source: &str, path: Option<&Path>) -> Vec<Block> {
    let mut blocks = parse_inner(source, path, true);
    number_headings(&mut blocks);
    blocks
}

pub(crate) fn parse_fragment(source: &str, path: Option<&Path>) -> Vec<Block> {
    parse_inner(source, path, false)
}

fn finish_blocks(
    mut blocks: Vec<Block>,
    positions: &SourcePositions<'_>,
    formulas: &[crate::math::Formula],
    path: Option<&Path>,
    details: bool,
) -> Vec<Block> {
    let source = positions.text;
    for block in &mut blocks {
        enhance_block(block, positions);
        if matches!(block.kind, BlockKind::Heading(_)) {
            remove_heading_attributes(block, positions);
        }
        if matches!(block.kind, BlockKind::Code) {
            let language = block.language.as_deref().unwrap_or("");
            for span in &mut block.spans {
                // Keep the original span and source range, including literal indentation.
                span.tokens = syntax::tokens(&span.text, language);
                span.code = true;
            }
        }
    }
    crate::math::restore(&mut blocks, source, formulas);
    blocks = production_blocks(blocks, positions);
    if details {
        if source.contains('=') && source.contains('|') {
            calculate_tables(positions, &mut blocks);
        }
        if source.contains("%% linje:table") {
            charts::resolve(positions, &mut blocks);
        }
        crate::footnotes::resolve_indexed(&mut blocks, source, &positions.characters, path);
        tracking::attach(&mut blocks, positions);
    }
    blocks
}

// Only numbered ancestors supply prefixes. Keep the source ranks intact for
// contents, links and bookmarks, even when a heading skips the counter.
pub fn number_headings(blocks: &mut [Block]) {
    let mut root_count = 0;
    let mut parents = Vec::<(usize, String, usize)>::new();
    for block in blocks {
        let BlockKind::Heading(level) = block.kind else {
            continue;
        };
        while parents.last().is_some_and(|parent| parent.0 >= level) {
            parents.pop();
        }
        if block.omit_heading_number {
            block.heading_number = None;
            continue;
        }
        let number = if let Some((_, prefix, children)) = parents.last_mut() {
            *children += 1;
            format!("{prefix}.{children}")
        } else {
            root_count += 1;
            root_count.to_string()
        };
        parents.push((level, number.clone(), 0));
        block.heading_number = Some(number);
    }
}

fn remove_heading_attributes(block: &mut Block, positions: &SourcePositions<'_>) {
    let Some(span) = block.spans.last_mut() else {
        return;
    };
    if span.code || span.link.is_some() || span.image.is_some() {
        return;
    }
    let Some(source) = span.source.as_mut() else {
        return;
    };
    let Some(&byte) = positions.characters.get(source.end.saturating_sub(1)) else {
        return;
    };
    let line = positions.lines.partition_point(|&start| start <= byte) - 1;
    let start = positions.lines[line];
    let end = positions
        .lines
        .get(line + 1)
        .copied()
        .unwrap_or(positions.text.len());
    let raw = positions.text[start..end].trim_end();
    // ATX headings can end with a whitespace-separated closing sequence of hashes.
    let before_hashes = raw.trim_end_matches('#');
    let raw = if before_hashes.ends_with([' ', '\t']) {
        before_hashes.trim_end()
    } else {
        raw
    };
    let mut raw = raw;
    let mut text = span.text.trim_end();
    while let Some(attr) = ["{-}", "{-toc}"].iter().find(|&&a| {
        text.ends_with(a)
            && raw
                .strip_suffix(a)
                .is_some_and(|prefix| prefix.ends_with([' ', '\t']))
    }) {
        if *attr == "{-}" {
            block.omit_heading_number = true;
        } else {
            block.omit_from_contents = true;
        }
        text = text[..text.len() - attr.len()].trim_end();
        raw = raw[..raw.len() - attr.len()].trim_end();
    }
    if !block.omit_heading_number && !block.omit_from_contents {
        return;
    }
    let keep = text.len();
    source.end = source
        .end
        .saturating_sub(span.text[keep..].chars().count())
        .max(source.start);
    span.text.truncate(keep);
    if span.text.is_empty() {
        block.spans.pop();
    }
}

fn details_markup(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim().to_ascii_lowercase();
        matches!(line.as_str(), "<details>" | "<details open>" | "</details>")
            || line.starts_with("<summary>") && line.ends_with("</summary>")
    })
}

fn expand_details(text: &str, path: Option<&Path>, source_start: usize) -> Vec<Block> {
    let mut parts = Vec::new();
    let mut body = String::new();
    let mut offset = source_start;
    let mut body_at = offset;
    let append = |parts: &mut Vec<Block>, body: &mut String, at: usize| {
        if !body.trim().is_empty() {
            let mut content = parse_inner(body, path, false);
            for block in &mut content {
                block.source_start = block.source_start.map(|start| start + at);
                block.task = block.task.map(|(index, state)| (index + at, state));
                for span in &mut block.spans {
                    span.source = span
                        .source
                        .take()
                        .map(|range| range.start + at..range.end + at);
                }
                if let BlockKind::TableRow { cells, .. } = &mut block.kind {
                    for span in cells.iter_mut().flatten() {
                        span.source = span
                            .source
                            .take()
                            .map(|range| range.start + at..range.end + at);
                    }
                }
            }
            parts.append(&mut content);
        }
        body.clear();
    };
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "<details>" | "<details open>" | "</details>"
        ) {
            append(&mut parts, &mut body, body_at);
        } else if lower.starts_with("<summary>") && lower.ends_with("</summary>") {
            append(&mut parts, &mut body, body_at);
            let mut spans = parse_inner(&trimmed[9..trimmed.len() - 10], path, false)
                .into_iter()
                .flat_map(|block| block.spans)
                .collect::<Vec<_>>();
            let start = offset + line.chars().take_while(|ch| ch.is_whitespace()).count() + 9;
            for span in &mut spans {
                span.bold = true;
                span.source = span
                    .source
                    .take()
                    .map(|range| range.start + start..range.end + start);
            }
            parts.push(Block {
                source_start: Some(offset),
                spans,
                ..Block::default()
            });
        } else {
            if body.is_empty() {
                body_at = offset;
            }
            body.push_str(line);
        }
        offset += line.chars().count();
    }
    append(&mut parts, &mut body, body_at);
    parts
}

fn empty_table_rows(
    row: &Block,
    next_start: Option<usize>,
    positions: &SourcePositions<'_>,
) -> Vec<Block> {
    let BlockKind::TableRow { header, cells, .. } = &row.kind else {
        return Vec::new();
    };
    let Some(&byte) = row
        .source_start
        .and_then(|start| positions.characters.get(start))
    else {
        return Vec::new();
    };
    let next = next_start
        .and_then(|start| positions.characters.get(start))
        .copied();
    // Foundation emits attributed runs for populated cells. A row without any such
    // runs still belongs to the parsed table when its source is a blank pipe row.
    let first = positions.lines.partition_point(|&line| line <= byte) + usize::from(*header);
    let mut rows = Vec::new();
    for (i, &start) in positions.lines.iter().enumerate().skip(first) {
        if next.is_some_and(|next| start >= next) {
            break;
        }
        let end = positions
            .lines
            .get(i + 1)
            .copied()
            .unwrap_or(positions.text.len());
        let mut source = positions.text[start..end].trim();
        for _ in 0..row.quote_depth {
            let Some(quoted) = source.strip_prefix('>') else {
                return rows;
            };
            source = quoted.trim_start();
        }
        if !source.contains('|')
            || !source
                .bytes()
                .all(|byte| matches!(byte, b'|' | b' ' | b'\t'))
        {
            break;
        }
        rows.push(Block {
            kind: BlockKind::TableRow {
                header: false,
                cells: vec![Vec::new(); cells.len()],
                alignments: Vec::new(),
            },
            source_start: Some(positions.character(start)),
            indent: row.indent,
            quote_depth: row.quote_depth,
            ..Block::default()
        });
    }
    rows
}

fn production_blocks(blocks: Vec<Block>, positions: &SourcePositions<'_>) -> Vec<Block> {
    let mut result = Vec::new();
    let mut blocks = blocks.into_iter().peekable();
    while let Some(mut original) = blocks.next() {
        if matches!(original.kind, BlockKind::TableRow { .. }) {
            let blank_rows = empty_table_rows(
                &original,
                blocks.peek().and_then(|block| block.source_start),
                positions,
            );
            result.push(original);
            result.extend(blank_rows);
            continue;
        }
        if !matches!(original.kind, BlockKind::Text) || original.spans.len() < 2 {
            result.push(original);
            continue;
        }
        let spans = std::mem::take(&mut original.spans);
        for mut span in spans {
            let mut definition_list = false;
            let starts_block = span.source.as_ref().and_then(|range| {
                let &byte = positions.characters.get(range.start)?;
                let line = positions
                    .lines
                    .partition_point(|&start| start <= byte)
                    .saturating_sub(1);
                let start = positions.lines[line];
                if !positions.text[start..byte].trim().is_empty() {
                    return None;
                }
                let source = &positions.text[byte..];
                if (source.starts_with(": ") || source.starts_with(":\t"))
                    && span.text.starts_with(":")
                {
                    definition_list = true;
                }
                let note = source
                    .strip_prefix("[^")
                    .and_then(|tail| tail.lines().next())
                    .is_some_and(|line| line.contains("]:"));
                if definition_list || note {
                    Some(positions.character(start))
                } else {
                    None
                }
            });
            if let Some(start) = starts_block
                && !original.spans.is_empty()
            {
                if original
                    .spans
                    .last()
                    .is_some_and(|span| span.source.is_none() && span.text == " ")
                {
                    original.spans.pop();
                }
                if definition_list {
                    original.definition_term = true;
                    for term in &mut original.spans {
                        term.bold = true;
                    }
                }
                let mut next = Block {
                    source_start: Some(start),
                    indent: original.indent + usize::from(definition_list),
                    quote_depth: original.quote_depth,
                    item: original.item,
                    list_id: original.list_id,
                    definition: definition_list,
                    ..Block::default()
                };
                std::mem::swap(&mut next, &mut original);
                result.push(next);
                if definition_list {
                    let rest = span.text[1..].trim_start_matches([' ', '\t']);
                    let prefix = span.text.len() - rest.len();
                    span.text.drain(..prefix);
                    if let Some(range) = &mut span.source {
                        range.start += prefix;
                    }
                }
            }
            original.spans.push(span);
        }
        result.push(original);
    }
    result
}

fn html_style(tag: &str, styles: &mut Vec<&'static str>) -> bool {
    const SUPPORTED: &[&str] = &[
        "strong", "em", "u", "mark", "sub", "sup", "kbd", "details", "summary",
    ];
    let name = tag.trim_start_matches('<').trim_end_matches('>');
    let closing = name.starts_with('/');
    let name = name.trim_start_matches('/');
    let Some(&name) = SUPPORTED
        .iter()
        .find(|candidate| name.eq_ignore_ascii_case(candidate))
    else {
        return false;
    };
    if closing {
        if let Some(index) = styles.iter().rposition(|&style| style == name) {
            styles.remove(index);
        }
    } else {
        styles.push(name);
    }
    true
}

fn enhance_block(block: &mut Block, positions: &SourcePositions<'_>) {
    let Some(first) = block.spans.first_mut() else {
        return;
    };
    if block.marker.is_some()
        && matches!(block.kind, BlockKind::Text)
        && let Some(start) = first.source.as_ref().map(|source| source.start)
        && let Some(&byte) = positions.characters.get(start)
        && let Some(prefix) = positions
            .text
            .as_bytes()
            .get(byte..)
            .and_then(|suffix| suffix.get(..4))
        && let [b'[', state @ (b' ' | b'x' | b'X'), b']', b' ' | b'\t'] = prefix
        && first.text.as_bytes().starts_with(prefix)
    {
        first.text.drain(..4);
        if let Some(source) = &mut first.source {
            source.start += 4;
        }
        let checked = *state != b' ';
        block.task = Some((start + 1, checked));
        block.marker = Some(if checked { "☑" } else { "☐" }.into());
    }
    if block.quote_depth > 0 && matches!(block.kind, BlockKind::Text) {
        for (tag, title) in [
            ("[!NOTE]", "Note"),
            ("[!TIP]", "Tip"),
            ("[!IMPORTANT]", "Important"),
            ("[!WARNING]", "Warning"),
            ("[!CAUTION]", "Caution"),
        ] {
            let Some(tail) = first.text.strip_prefix(tag) else {
                continue;
            };
            if !tail.trim().is_empty()
                || first.source.as_ref().is_none_or(|range| {
                    positions.characters.get(range.start).is_none_or(|&byte| {
                        !positions.text[byte..]
                            .lines()
                            .next()
                            .is_some_and(|line| line.trim_end() == tag)
                    })
                })
            {
                continue;
            }
            first.text.clear();
            block.alert = Some(title);
            if block
                .spans
                .get(1)
                .is_some_and(|span| span.source.is_none() && span.text == " ")
            {
                block.spans.remove(1);
            }
            break;
        }
    }
}

// Evaluate original cell text before measuring columns. Markdown inline parsing
// can otherwise turn multiplication into emphasis or remove a literal escape.
fn calculate_tables(positions: &SourcePositions<'_>, blocks: &mut [Block]) {
    use crate::{calculation, sheet};
    let source = positions.text;
    let mut i = 0;
    while i < blocks.len() {
        let BlockKind::TableRow {
            header: true,
            cells,
            ..
        } = &blocks[i].kind
        else {
            i += 1;
            continue;
        };
        let width = cells.len();
        i += 1;
        let start = i;
        while i < blocks.len()
            && matches!(blocks[i].kind, BlockKind::TableRow { header: false, .. })
        {
            i += 1
        }
        let data = &mut blocks[start..i];
        let oversized = (data.len() + 1).saturating_mul(width) > sheet::LIMIT;
        let mut rows = vec![vec![]];
        for block in data.iter() {
            let line = block
                .source_start
                .and_then(|p| positions.characters.get(p))
                .and_then(|&at| source[at..].lines().next())
                .unwrap_or("");
            let mut line = line.trim_start();
            for _ in 0..block.quote_depth {
                line = line.strip_prefix('>').unwrap_or(line).trim_start();
            }
            let mut row = sheet::fields(line);
            row.truncate(width);
            if !oversized {
                row.resize(width, String::new());
            }
            rows.push(row);
        }
        let results = if oversized {
            calculation::Results::new()
        } else {
            calculation::calculate(&sheet::Sheet {
                rows: std::mem::take(&mut rows),
                align: vec![sheet::Align::Auto; width],
            })
        };
        for (index, block) in data.iter_mut().enumerate() {
            let BlockKind::TableRow { cells, .. } = &mut block.kind else {
                continue;
            };
            for (c, spans) in cells.iter_mut().enumerate() {
                let cell = (index + 1, c);
                let value =
                    if oversized && rows[index + 1].get(c).is_some_and(|v| v.starts_with('=')) {
                        Err("#LIMIT!")
                    } else if let Some(value) = results.get(&cell) {
                        value.as_deref().map_err(|e| *e)
                    } else {
                        continue;
                    };
                let text = value.unwrap_or_else(|code| {
                    block
                        .calculation_error
                        .get_or_insert(CalculationError { cell, code });
                    code
                });
                let source = spans.first().and_then(|s| s.source.clone());
                *spans = vec![Span {
                    text: text.into(),
                    source,
                    ..Default::default()
                }];
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    TitlePage,
    Contents,
    Table,
    InlineMath,
    DisplayMath,
    Diagram,
    Image,
    Link,
    Code,
    Callout,
}

pub struct EditTarget {
    pub kind: Element,
    pub bytes: Range<usize>,
    chars: Range<usize>,
}

impl EditTarget {
    pub fn start(&self) -> usize {
        self.chars.start
    }
    pub fn contains(&self, caret: usize) -> bool {
        self.chars.start <= caret && caret <= self.chars.end
    }
}

// Resolve boundaries once per parsed document, never from a pipe or dollar
// sign alone. Preserve the original Markdown rather than recreating spans.
pub fn editor_targets(source: &str, blocks: &[Block]) -> Vec<EditTarget> {
    if !source.contains(['|', '$', '`', '~', '<', '!', '[']) {
        return vec![];
    }
    let positions = SourcePositions::new(source);
    let mut targets = vec![];
    let mut add = |kind, bytes: Range<usize>| {
        targets.push(EditTarget {
            kind,
            chars: positions.character(bytes.start)..positions.character(bytes.end),
            bytes,
        });
    };
    for (i, b) in blocks.iter().enumerate() {
        if matches!(b.kind, BlockKind::Title(_) | BlockKind::Contents { .. })
            && let Some(&at) = b.source_start.and_then(|i| positions.characters.get(i))
        {
            let line = source[at..].lines().next().unwrap_or("");
            if page_marker(line).is_some() {
                let kind = if b.title_number().is_some() {
                    Element::TitlePage
                } else {
                    Element::Contents
                };
                add(kind, at..at + line.len());
            }
        }
        if let BlockKind::TableRow { header: true, .. } = b.kind
            && let Some((range, _, _)) = table_bounds(&positions, &blocks[i..])
        {
            add(Element::Table, range);
        }
        if matches!(b.kind, BlockKind::Code)
            && b.indent == 0
            && b.quote_depth == 0
            && !b.item
            && let Some((kind, range)) = fence_bounds(&positions, b)
        {
            add(kind, range);
        }
        for span in &b.spans {
            if span.link.is_some()
                && span.image.is_none()
                && let Some(range) = inline_bounds(&positions, span, "[")
            {
                add(Element::Link, range);
            }
            if span.image.is_some()
                && let Some(range) = inline_bounds(&positions, span, "![")
            {
                add(Element::Image, range);
            }
            if let Some(r) = &span.source
                && span.math.is_some()
            {
                let Some(&start) = positions.characters.get(r.start) else {
                    continue;
                };
                let end = positions
                    .characters
                    .get(r.end)
                    .copied()
                    .unwrap_or(source.len());
                if source.get(start..end) == Some(span.text.as_str()) {
                    add(
                        if span.text.starts_with("$$") {
                            Element::DisplayMath
                        } else {
                            Element::InlineMath
                        },
                        start..end,
                    );
                }
            }
        }
        // Nested elements take precedence over their containing callout.
        if b.alert.is_some()
            && b.quote_depth == 1
            && !b.item
            && let Some(range) = callout_bounds(&positions, b)
        {
            add(Element::Callout, range);
        }
    }
    targets
}

fn callout_bounds(positions: &SourcePositions<'_>, block: &Block) -> Option<Range<usize>> {
    let at = *positions
        .characters
        .get(block.spans.first()?.source.as_ref()?.start)?;
    let start = positions.lines[positions.lines.partition_point(|&b| b <= at) - 1];
    let mut lines = positions.text[start..].split_inclusive('\n');
    let title = lines.next()?;
    if title.trim_end() != format!("> [!{}]", block.alert?.to_ascii_uppercase()) {
        return None;
    }
    let mut end = start + title.len();
    for line in lines {
        if !line.starts_with('>') {
            break;
        }
        if !line.starts_with("> ") && line.trim_end() != ">" {
            return None;
        }
        end += line.len();
    }
    Some(
        start
            ..start
                + positions.text[start..end]
                    .trim_end_matches(['\r', '\n'])
                    .len(),
    )
}

// Foundation can return just the label, pulldown-cmark the whole expression.
// Only offer edits for self-contained links and images, never a reference definition.
fn inline_bounds(
    positions: &SourcePositions<'_>,
    span: &Span,
    prefix: &str,
) -> Option<Range<usize>> {
    let at = *positions.characters.get(span.source.as_ref()?.start)?;
    let source = positions.text;
    let start = if source[at..].starts_with(prefix) {
        at
    } else {
        at.checked_sub(prefix.len())?
    };
    let line = source.get(start..)?.lines().next()?;
    let label = line.strip_prefix(prefix)?;
    let split = image_label_end(label)?;
    let target = label[split..].strip_prefix("](")?;
    let end = link_target_end(target)?;
    Some(start..start + prefix.len() + split + 2 + end + 1)
}

fn link_target_end(target: &str) -> Option<usize> {
    let mut depth = 1;
    let mut quoted = None;
    let mut escaped = false;
    for (i, c) in target.char_indices() {
        if !escaped {
            if let Some(quote) = quoted {
                if c == quote {
                    quoted = None;
                }
            } else if matches!(c, '"' | '\'') && target[..i].ends_with(char::is_whitespace) {
                quoted = Some(c);
            } else if c == '(' {
                depth += 1;
            } else if c == ')' {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        escaped = c == '\\' && !escaped;
    }
    None
}

pub const MAX_IMAGE_WIDTH: u32 = 3000;

/// Split the optional Linje width from an image description. Keep the
/// original slice so Markdown export can remove only the recognized suffix.
pub fn image_label_width(label: &str) -> Option<(&str, u32)> {
    let (text, value) = label.strip_suffix('}')?.rsplit_once(" {width=")?;
    let width = value.parse::<u32>().ok()?;
    (width > 0).then_some((text, width.min(MAX_IMAGE_WIDTH)))
}

pub fn image_label_end(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, ch) in text.char_indices() {
        if !escaped && ch == ']' {
            return Some(i);
        }
        escaped = !escaped && ch == '\\';
    }
    None
}

fn fence_bounds(positions: &SourcePositions<'_>, block: &Block) -> Option<(Element, Range<usize>)> {
    let at = *positions.characters.get(block.source_start?)?;
    let line = positions.lines.partition_point(|&b| b <= at) - 1;
    // Foundation may position a code run on the fence or on its first body line.
    for n in (line.saturating_sub(1)..=line).rev() {
        let start = positions.lines[n];
        let mut lines = positions.text[start..].split_inclusive('\n');
        let opening = lines.next()?;
        let trimmed = opening.trim();
        let Some(marker @ ('`' | '~')) = trimmed.chars().next() else {
            continue;
        };
        let count = trimmed.bytes().take_while(|&b| b == marker as u8).count();
        if count < 3
            || (opening.starts_with(char::is_whitespace)
                && !trimmed[count..].trim().eq_ignore_ascii_case("mermaid"))
        {
            continue;
        }
        let kind = if trimmed[count..].trim().eq_ignore_ascii_case("mermaid") {
            Element::Diagram
        } else {
            Element::Code
        };
        let mut offset = start + opening.len();
        for line in lines {
            let fence = line.trim();
            if fence.len() >= count && fence.bytes().all(|b| b == marker as u8) {
                return Some((
                    kind,
                    start..offset + line.trim_end_matches(['\n', '\r']).len(),
                ));
            }
            offset += line.len();
        }
    }
    None
}

fn table_bounds(
    positions: &SourcePositions<'_>,
    blocks: &[Block],
) -> Option<(Range<usize>, usize, usize)> {
    let start = *positions.characters.get(blocks.first()?.source_start?)?;
    let count = blocks[1..]
        .iter()
        .take_while(|b| matches!(b.kind, BlockKind::TableRow { header: false, .. }))
        .count();
    let line = positions.lines.partition_point(|&b| b <= start) - 1;
    let end = positions
        .lines
        .get(line + 2 + count)
        .copied()
        .unwrap_or(positions.text.len());
    let raw = positions.text[start..end].trim_end_matches(['\n', '\r']);
    Some((start..start + raw.len(), line, count))
}

pub fn table_at(
    source: &str,
    blocks: &[Block],
    caret: usize,
) -> Result<Option<(Range<usize>, crate::sheet::Sheet)>, &'static str> {
    table_at_position(&SourcePositions::new(source), blocks, caret)
}

fn table_at_position(
    positions: &SourcePositions<'_>,
    blocks: &[Block],
    caret: usize,
) -> Result<Option<(Range<usize>, crate::sheet::Sheet)>, &'static str> {
    let source = positions.text;
    let byte = positions
        .characters
        .get(caret)
        .copied()
        .unwrap_or(source.len());
    for (i, block) in blocks.iter().enumerate() {
        let BlockKind::TableRow {
            header: true,
            cells,
            ..
        } = &block.kind
        else {
            continue;
        };
        let Some((range, line, count)) = table_bounds(positions, &blocks[i..]) else {
            continue;
        };
        if byte < range.start || byte > range.end {
            continue;
        }
        let raw = &source[range.clone()];
        if block.quote_depth != 0
            || block.indent != 0
            || block.item
            || raw.starts_with(['>', '\t'])
            || raw.starts_with("    ")
        {
            return Err(tr(
                "Edit this nested table in Markdown to keep its surrounding structure.",
                "Rediger den nestede tabellen i Markdown for å bevare strukturen rundt den.",
            ));
        }
        // Never expand a replacement range across an unrecognised source line.
        for (offset, row) in blocks[i + 1..i + 1 + count].iter().enumerate() {
            if row.source_start.and_then(|at| positions.characters.get(at))
                != positions.lines.get(line + 2 + offset)
            {
                return Err(tr(
                    "These rows cannot be safely replaced. Edit the table in Markdown.",
                    "Disse radene kan ikke erstattes trygt. Rediger tabellen i Markdown.",
                ));
            }
        }
        let sheet = crate::sheet::Sheet::parse(raw).map_err(crate::locale::table_message)?;
        if sheet.align.len() != cells.len() || sheet.rows.len() != count + 1 {
            return Err(tr(
                "This table cannot be safely edited here. Use Markdown instead.",
                "Tabellen kan ikke redigeres trygt her. Bruk Markdown.",
            ));
        }
        return Ok(Some((range, sheet)));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_width_preserves_the_description_and_rejects_malformed_suffixes() {
        assert_eq!(image_label_width("Øy {width=240}"), Some(("Øy", 240)));
        assert_eq!(
            image_label_width(" {width=9999}"),
            Some(("", MAX_IMAGE_WIDTH))
        );
        for literal in [
            "Båt {width=0}",
            "Båt {width=-1}",
            "Båt {width=20} mer",
            "Båt{width=20}",
        ] {
            assert_eq!(image_label_width(literal), None);
        }
    }

    #[test]
    fn mermaid_notice_locates_the_source_line_and_clears_after_a_fix() {
        let source = "# Blåbær 🫐\r\n\r\n```mermaid\r\ngantt\r\ndateFormat DD.MM.YYYY\r\n\r\n%% A comment\r\nStart :31.02.2026, 1d\r\n```\r\n";
        let blocks = parse(source, None);
        let notice = DiagramNotice::first(&blocks, source).unwrap();
        assert!(notice.message.contains("line 8"), "{}", notice.message);
        let range = notice.source.unwrap();
        assert_eq!(
            source
                .chars()
                .skip(range.start)
                .take(range.len())
                .collect::<String>(),
            "Start :31.02.2026, 1d"
        );
        let corrected = source.replace("31.02.2026", "28.02.2026");
        let blocks = parse(&corrected, None);
        assert!(DiagramNotice::first(&blocks, &corrected).is_none());
        assert!(blocks.iter().any(|block| block.diagram().is_some()));
    }

    #[test]
    fn inspect_markdown_positions() {
        let source = "# Ærlig **bold *nested*** [web](https://example.com)\n\n🙂 *first* and **second**, `code`, ~~strike~~ and \\*literal*.\ncontinuation *same* &amp; **next**\n\n> A **quote**\n\n- item\n  continuation\n\n---\n\n```md\n# Body\n```\n\nSetext\n===\n\n| a | b |\n|---|---|\n| *a* | b |\n\n![alt](x.png)\n";
        #[cfg(target_os = "macos")]
        macos::inspect(source);
        #[cfg(windows)]
        {
            let blocks = parse(source, None);
            assert_eq!(EditorContent::from_blocks(&blocks).headings.len(), 2);
            assert_eq!(blocks[0].spans[0].source, Some(2..8));
        }
    }

    #[test]
    fn structure_targets_only_match_real_marker_lines_and_heading_flags_stay_independent() {
        let text = "Øy\n\n<!-- linje:title 1 -->\n\n<!-- linje:contents local 4 | Øst -->\n\n~~~\n<!-- linje:title 2 -->\n~~~\n\n# A {-toc}\n\n## B\n\n# C {-} {-toc}\n\n# D {-toc} {-}\n\n# Literal \x60{-toc}\x60\n\n# Escaped \\{-toc}\n\n# Last";
        let blocks = parse(text, None);
        let targets = editor_targets(text, &blocks);
        assert_eq!(
            targets.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [Element::TitlePage, Element::Contents, Element::Code]
        );
        assert_eq!(
            &text[targets[2].bytes.clone()],
            "~~~\n<!-- linje:title 2 -->\n~~~"
        );
        for t in &targets[..2] {
            let line = &text[t.bytes.clone()];
            assert!(line.starts_with("<!-- linje:") && line.ends_with("-->"));
            assert!(t.contains(t.start() + line.chars().count()));
            assert!(!t.contains(t.start() + line.chars().count() + 1));
        }
        let headings = blocks
            .iter()
            .filter(|b| b.heading().is_some())
            .map(|b| (b.heading_number.as_deref(), b.omit_from_contents))
            .collect::<Vec<_>>();
        assert_eq!(
            headings,
            [
                (Some("1"), true),
                (Some("1.1"), false),
                (None, true),
                (None, true),
                (Some("2"), false),
                (Some("3"), false),
                (Some("4"), false)
            ]
        );
    }

    #[test]
    fn heading_attributes_preserve_hierarchy_and_literal_markdown() {
        let source = r"# Préface {-}

## Under preface

# **Introduction** {-} #

### Under introduction

# Main

### Skipped level

## Earlier level

### Child

## Appendix {-}

### Included

## Next

Setext title {-}
-------------

# Literal `{-}`

# Escaped \{-}

# {-} in the middle";
        let blocks = parse(source, None);
        let content = EditorContent::from_blocks(&blocks);
        let headings: Vec<_> = content
            .headings
            .iter()
            .map(|heading| {
                (
                    heading.level,
                    heading.title.as_str(),
                    heading.number.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            headings,
            [
                (1, "Préface", None),
                (2, "Under preface", Some("1")),
                (1, "Introduction", None),
                (3, "Under introduction", Some("2")),
                (1, "Main", Some("3")),
                (3, "Skipped level", Some("3.1")),
                (2, "Earlier level", Some("3.2")),
                (3, "Child", Some("3.2.1")),
                (2, "Appendix", None),
                (3, "Included", Some("3.3")),
                (2, "Next", Some("3.4")),
                (2, "Setext title", None),
                (1, "Literal {-}", Some("4")),
                (1, "Escaped {-}", Some("5")),
                (1, "{-} in the middle", Some("6")),
            ]
        );
        assert!(
            blocks[2]
                .spans
                .iter()
                .any(|span| span.bold && span.text == "Introduction")
        );
    }

    #[test]
    fn outline_uses_markdown_blocks_and_character_positions() {
        let source = "# Ærlig **tittel**\n\nUndertekst\n----------\n\n```md\n# Code\n```\n\n> ## Ærlig **tittel**\n";
        let blocks = crate::platform::pool(|| parse(source, None));
        let content = EditorContent::from_blocks(&blocks);
        let headings: Vec<_> = content
            .headings
            .iter()
            .map(|heading| {
                let line: String = source
                    .chars()
                    .skip(heading.start)
                    .take_while(|ch| *ch != '\n')
                    .collect();
                (heading.level, heading.title.as_str(), line)
            })
            .collect();
        assert_eq!(
            headings,
            [
                (1, "Ærlig tittel", "# Ærlig **tittel**".to_owned()),
                (2, "Undertekst", "Undertekst".to_owned()),
                (2, "Ærlig tittel", "> ## Ærlig **tittel**".to_owned()),
            ]
        );
    }

    #[test]
    fn extensions_keep_source_positions_and_leave_code_and_currency_literal() {
        let source = r#"# Ærlig tittel

- [x] Jobb
  - [ ] Underpunkt

> [!TIP]
> **Behold dette.**

> > Nestet

<!-- linje:pagebreak -->

🙂 $x_2$ koster $5 og $10. [^én] [^én]

$$
\frac{1}{\sqrt{2}} + \begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}
$$

[^én]: En **fotnote**.

> ```text
> $x_2$
> ```
"#;
        let blocks = crate::platform::pool(|| parse(source, None));
        let tasks: Vec<_> = blocks
            .iter()
            .filter_map(|block| {
                block
                    .task
                    .map(|(index, checked)| (block.indent, index, checked))
            })
            .collect();
        assert_eq!(tasks.len(), 2);
        assert_eq!((tasks[0].0, tasks[0].2), (1, true));
        assert_eq!(source.chars().nth(tasks[0].1), Some('x'));
        assert_eq!((tasks[1].0, tasks[1].2), (2, false));
        assert!(blocks.iter().any(|block| block.alert == Some("Tip")));
        assert!(blocks.iter().any(|block| block.quote_depth == 2));
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block.kind, BlockKind::PageBreak))
        );
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block.kind, BlockKind::Math))
        );
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block.kind, BlockKind::Footnote(1)))
        );
        assert_eq!(
            blocks
                .iter()
                .flat_map(|block| &block.spans)
                .filter(|span| span.footnote == Some(1))
                .count(),
            2
        );
        let inline = blocks
            .iter()
            .flat_map(|block| &block.spans)
            .find(|span| span.math.is_some() && span.text == "$x_2$")
            .unwrap();
        let range = inline.source.clone().unwrap();
        assert_eq!(
            source
                .chars()
                .skip(range.start)
                .take(range.len())
                .collect::<String>(),
            "$x_2$"
        );
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block.kind, BlockKind::Code)
                    && span_text(&block.spans).trim() == "$x_2$")
        );
        assert!(
            blocks
                .iter()
                .flat_map(|block| &block.spans)
                .any(|span| span.text.contains("$5 og $10"))
        );
    }

    #[test]
    fn display_math_keeps_adjacent_prose_and_other_formulas_separate() {
        let source = "Før uttrykket.\n$$α_2$$\nMellom formlene.\n$$\n\\begin{pmatrix}1 & 2 \\\\ 3 & 4\\end{pmatrix}\n$$\n## Etter matrisen\n\n$$\\unsupported{z}$$\nVanlig tekst.\n$$y^2$$";
        let blocks = crate::platform::pool(|| parse(source, None));
        let displays: Vec<_> = blocks
            .iter()
            .filter(|block| matches!(block.kind, BlockKind::Math))
            .map(|block| (&block.spans[0], span_text(&block.spans)))
            .collect();
        assert_eq!(displays.len(), 4);
        assert_eq!(displays[0].1, "$$α_2$$");
        assert!(displays[1].1.contains(r"2 \\ 3"));
        assert!(displays[1].0.math.is_some());
        assert!(displays[2].0.math.is_none());
        assert!(displays[3].0.math.is_some());
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block.kind, BlockKind::Heading(2))
                    && span_text(&block.spans) == "Etter matrisen")
        );
        for prose in ["Før uttrykket.", "Mellom formlene.", "Vanlig tekst."] {
            assert!(
                blocks
                    .iter()
                    .any(|block| matches!(block.kind, BlockKind::Text)
                        && span_text(&block.spans).trim() == prose)
            );
        }
        for (span, text) in displays {
            let source_range = span.source.as_ref().unwrap();
            assert_eq!(
                text,
                source
                    .chars()
                    .skip(source_range.start)
                    .take(source_range.len())
                    .collect::<String>()
            );
        }
    }

    #[test]
    fn renders_definition_lists_and_details_without_executing_html() {
        let source = "Term\n: First definition\n\n<details>\n<summary>Read this</summary>\n**Inside** with <u>underline</u> and <mark>highlight</mark>.\n</details>\n\n<script>ignored()</script>";
        let blocks = crate::platform::pool(|| parse(source, None));
        assert!(blocks.iter().any(|block| {
            block
                .spans
                .iter()
                .any(|span| span.text == "Term" && span.bold)
        }));
        assert!(
            blocks
                .iter()
                .any(|block| block.indent == 1 && span_text(&block.spans) == "First definition")
        );
        assert!(blocks.iter().any(|block| {
            block
                .spans
                .iter()
                .any(|span| span.text == "Read this" && span.bold)
        }));
        assert!(blocks.iter().any(|block| {
            block
                .spans
                .iter()
                .any(|span| span.text == "underline" && span.underline)
        }));
        assert!(blocks.iter().any(|block| {
            block
                .spans
                .iter()
                .any(|span| span.text == "highlight" && span.highlight)
        }));
        assert!(
            blocks
                .iter()
                .any(|block| span_text(&block.spans).contains("<script>ignored()</script>"))
        );
    }

    #[test]
    fn counts_words_in_formatted_text_without_counting_markdown() {
        let source = "# Two words\n\nA [short link](https://example.com) and **fø**r—after.";
        let blocks = crate::platform::pool(|| parse(source, None));
        assert_eq!(EditorContent::from_blocks(&blocks).word_count, 8);
    }
}

#[test]
fn inline_image_targets_preserve_unicode_and_adjacent_source() {
    for label in ["Øy", "", r"\[Nord\]"] {
        let image =
            format!(r#"![{label} {{width=170}}](https://example.org/a.png "Båt (1) \"Nord\"")"#);
        let source = format!("Se ø {image} her.\n\n`{image}`");
        let blocks = parse(&source, None);
        let targets = editor_targets(&source, &blocks);
        assert_eq!(targets.len(), 1, "{source} {:?}", blocks[0].spans);
        assert_eq!(&source[targets[0].bytes.clone()], image);
        let span = blocks[0].spans.iter().find(|s| s.image.is_some()).unwrap();
        assert_eq!(span.title.as_deref(), Some("Båt (1) \"Nord\""), "{span:?}");
        assert_eq!(span.image_width, Some(170.), "{span:?}");
    }
}
