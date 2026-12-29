//! Reuse immutable lines, never page positions or the contents of linked files.
use super::*;
use std::cell::RefCell;

/// One document's preview. Publishing and printing use Paper::compose directly.
#[derive(Default)]
pub struct PreviewLayout {
    style: Option<crate::document::DocumentStyle>,
    language: Option<String>,
    lines: Rc<RefCell<Paragraphs>>,
}

impl PreviewLayout {
    pub fn compose(
        &mut self,
        document: &Document,
        blocks: &[Block],
        date: &str,
        remote_images: Option<&dyn RemoteImages>,
        language: Option<&str>,
    ) -> Paper {
        let settings = document.output_settings();
        if self.style != settings.document_style || self.language.as_deref() != language {
            self.style = settings.document_style;
            self.language = language.map(str::to_owned);
            self.lines = Rc::default();
        }
        let paper = Paper::compose_settings(
            document,
            &settings,
            blocks,
            date,
            remote_images,
            language,
            &[],
            Some(&self.lines),
        );
        self.lines.borrow_mut().finish();
        paper
    }
}

#[derive(Default)]
pub(super) struct Paragraphs {
    entries: HashMap<Paragraph, Cached>,
    #[cfg(test)]
    hits: usize,
    line_count: usize,
    bytes: usize,
}

struct Cached {
    lines: Vec<Line>,
    // Keep only measurements for alternative spacing, never extra native
    // lines or a pagination decision. Evict them with their base paragraph.
    probes: Vec<(u64, i16, fine::Measure)>,
    used: bool,
}

#[derive(PartialEq, Eq, Hash)]
struct Paragraph {
    face: Face,
    digits: Digits,
    size: u64,
    width: u64,
    indent: u64,
    tracking: i16,
    runs: Vec<RunKey>,
}

#[derive(PartialEq, Eq, Hash)]
struct RunKey {
    text: String,
    source: Range<usize>,
    bold: bool,
    italic: bool,
    code: bool,
}

impl Paragraph {
    fn bytes(&self) -> usize {
        self.runs.iter().map(|r| r.text.len()).sum()
    }

    fn new(
        spans: &[Span],
        face: Face,
        digits: Digits,
        size: f64,
        width: f64,
        indent: f64,
        tracking: i16,
    ) -> Option<(Self, usize)> {
        if spans.len() > 16 || spans.iter().map(|s| s.text.len()).sum::<usize>() > 8192 {
            return None;
        }
        let origin = spans.first()?.source.as_ref()?.start;
        let mut runs = Vec::with_capacity(spans.len());
        for span in spans {
            // Keep attachments, decorations, links and generated text on the
            // normal path. New span attributes must be considered here too.
            let Span {
                text,
                bold,
                italic,
                code,
                source: Some(source),
                strike: false,
                underline: false,
                highlight: false,
                script: 0,
                footnote: None,
                math: None,
                tokens,
                link: None,
                book_target: None,
                title: None,
                image: None,
                image_width: None,
            } = span
            else {
                return None;
            };
            if !tokens.is_empty() || source.start < origin || source.end < source.start {
                return None;
            }
            runs.push(RunKey {
                text: text.clone(),
                source: source.start - origin..source.end - origin,
                bold: *bold,
                italic: *italic,
                code: *code,
            });
        }
        Some((
            Self {
                face,
                digits,
                size: size.to_bits(),
                width: width.to_bits(),
                indent: indent.to_bits(),
                tracking,
                runs,
            },
            origin,
        ))
    }
}

impl Paragraphs {
    // Bound retained native lines and input text per tab. Discard paragraphs
    // absent from the latest layout, including deleted and superseded text.
    fn finish(&mut self) {
        self.entries.retain(|key, cached| {
            if std::mem::take(&mut cached.used) {
                return true;
            }
            self.line_count -= cached.lines.len();
            self.bytes -= key.bytes();
            false
        });
    }

    fn lines(
        &mut self,
        key: Paragraph,
        origin: usize,
        shape: impl FnOnce() -> Vec<Line>,
    ) -> Vec<Line> {
        if let Some(cached) = self.entries.get_mut(&key) {
            #[cfg(test)]
            {
                self.hits += 1;
            }
            cached.used = true;
            let mut lines = cached.lines.clone();
            for line in &mut lines {
                line.source = line.source.map(|offset| offset + origin);
            }
            return lines;
        }
        let lines = shape();
        let bytes = key.bytes();
        if !lines.is_empty()
            && self.line_count + lines.len() <= 4096
            && self.bytes + bytes <= 512 * 1024
        {
            let mut relative = lines.clone();
            for line in &mut relative {
                line.source = line.source.map(|offset| offset - origin);
            }
            self.line_count += lines.len();
            self.bytes += bytes;
            self.entries.insert(
                key,
                Cached {
                    lines: relative,
                    probes: Vec::new(),
                    used: true,
                },
            );
        }
        lines
    }
}

impl Typesetter {
    // Create and hash the paragraph key once for the whole search. A
    // candidate changes only the line measure and the tracking, never
    // the base paragraph or its source offsets.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn measure_variants<T>(
        &mut self,
        spans: &[Span],
        face: Face,
        size: f64,
        width: f64,
        indent: f64,
        base: i16,
        choose: impl FnOnce(&mut dyn FnMut(f64, i16) -> fine::Measure) -> T,
    ) -> T {
        let cache = self.paragraphs.clone();
        let mut cache = cache.as_ref().map(|c| c.borrow_mut());
        let mut entry = cache.as_mut().and_then(|c| {
            let (key, _) = Paragraph::new(spans, face, self.digits, size, width, indent, base)?;
            c.entries.get_mut(&key)
        });
        choose(&mut |measure, tracking| {
            if let Some(cached) = &entry
                && let Some((_, _, result)) = cached
                    .probes
                    .iter()
                    .find(|(w, v, _)| *w == measure.to_bits() && *v == tracking)
            {
                return *result;
            }
            let lines = self.shape_prose(
                spans,
                face,
                size,
                measure,
                indent.min(measure * 0.15),
                tracking,
            );
            let result = fine::Measure::new(&lines, measure);
            if let Some(cached) = &mut entry {
                cached.probes.push((measure.to_bits(), tracking, result));
            }
            result
        })
    }

    // Keep the chosen word boundaries, including a deliberately earlier
    // break. Reshape each complete line against the real column width.
    pub(super) fn fill_lines(
        &mut self,
        spans: &[Span],
        lines: &mut [Line],
        tracking: i16,
        fill: fine::LineFill,
    ) -> bool {
        if lines.len() < 2 || tracking >= fill.limit {
            return false;
        }
        let mut changed = false;
        let mut runs = spans.iter();
        let mut remaining = runs.next().map(|s| (s, s.text.as_str()));
        let mut slice = Vec::new();
        let count = lines.len() - 1;
        for line in &mut lines[..count] {
            // Markdown offsets need not match the rendered text. Walk the
            // original styled runs once, using the native line lengths.
            #[cfg(target_os = "macos")]
            let mut units = line.utf16_len;
            #[cfg(windows)]
            let mut units = line.logical_text.encode_utf16().count();
            slice.clear();
            let mut chars = 0;
            while units > 0 {
                let Some((span, rest)) = remaining else {
                    return changed;
                };
                let mut end = 0;
                for ch in rest.chars() {
                    let Some(left) = units.checked_sub(ch.len_utf16()) else {
                        return changed;
                    };
                    units = left;
                    end += ch.len_utf8();
                    chars += 1;
                    if units == 0 {
                        break;
                    }
                }
                if end > 0 {
                    slice.push(Span {
                        text: rest[..end].to_owned(),
                        ..span.clone()
                    });
                }
                remaining = if end == rest.len() {
                    runs.next().map(|s| (s, s.text.as_str()))
                } else {
                    Some((span, &rest[end..]))
                };
            }
            if chars < 2 || line.width + line.inset >= fill.width {
                continue;
            }
            let width = fill.width - line.inset;
            let size = line.base_size;
            let estimate =
                ((width - line.width) * 1000. / (size * f64::from(chars))).floor() as i16;
            let delta = estimate.min(fill.limit - tracking);
            // Kerning and ligatures can change when tracking first becomes
            // nonzero. Accept only a measured improvement with identical height.
            for step in [delta, delta - 1] {
                if step <= 0 {
                    break;
                }
                let mut trial =
                    self.prose_lines(&slice, line.base_face, size, width, 0., tracking + step);
                if trial.len() == 1 {
                    let mut wider = trial.pop().unwrap();
                    #[cfg(target_os = "macos")]
                    if let Some(hyphen) = &line.hyphen {
                        wider.width += hyphen.width;
                        wider.hyphen = line.hyphen.clone();
                    }
                    if wider.width > line.width
                        && wider.width <= width
                        && wider.ascent == line.ascent
                        && wider.descent == line.descent
                    {
                        wider.inset = line.inset;
                        wider.source = line.source;
                        wider.tag = line.tag;
                        *line = wider;
                        changed = true;
                        break;
                    }
                }
            }
        }
        changed
    }

    pub(super) fn prose_lines(
        &mut self,
        spans: &[Span],
        face: Face,
        size: f64,
        width: f64,
        first_indent: f64,
        tracking: i16,
    ) -> Vec<Line> {
        if let Some(cache) = self.paragraphs.clone()
            && let Some((key, origin)) = Paragraph::new(
                spans,
                face,
                self.digits,
                size,
                width,
                first_indent,
                tracking,
            )
        {
            return cache.borrow_mut().lines(key, origin, || {
                self.shape_prose(spans, face, size, width, first_indent, tracking)
            });
        }
        self.shape_prose(spans, face, size, width, first_indent, tracking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::DocumentStyle, markdown};

    #[test]
    fn fine_tuning_reuses_measurements_without_evicting_base_lines() {
        let settings = Settings::default();
        let mut c = Composer::new(&settings, None, None);
        let cache = Rc::new(RefCell::new(Paragraphs::default()));
        c.typesetter.paragraphs = Some(cache.clone());
        let blocks = markdown::parse_shared("Båter i kveldssol ved fjorden.", None);
        let spans = &blocks[0].spans;
        let base = c
            .typesetter
            .prose_lines(spans, c.body_face, 11., 100., 0., 0);
        for _ in 0..2 {
            c.typesetter
                .measure_variants(spans, c.body_face, 11., 100., 0., 0, |measure| {
                    for value in [-1, -2, 1] {
                        measure(100., value);
                    }
                    measure(95., 1);
                });
        }
        let mut cache = cache.borrow_mut();
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.line_count, base.len());
        assert_eq!(cache.entries.values().next().unwrap().probes.len(), 4);
        cache.finish();
        cache.finish();
        assert!(cache.entries.is_empty());
    }

    #[test]
    fn preview_reuses_only_current_prose_and_rebases_unicode_offsets() {
        let mut layout = PreviewLayout::default();
        let paragraph = "Blåbær og **epler** 🍎, litt `kode` og *kursiv* i teksten. ".repeat(2);
        let mut document = Document::from_markdown(&format!(
            "# Tittel\n\n{paragraph}\n\n<!-- linje:pagebreak -->\n\n{paragraph}\n\nEn [lenke](https://example.org) og en note[^1].\n\n[^1]: Fotnote"
        ));
        for step in 0..10 {
            match step {
                1 => document.text.insert_str(0, "Nytt 🍎 avsnitt.\n\n"),
                2 => document.text = document.text.replacen("**epler**", "*epler*", 1),
                3 => document.settings.layout.left = Some(125.),
                4 => document.settings.layout.body_size = Some(14.),
                5 => document.settings.document_style = Some(DocumentStyle::Editorial),
                7 => {
                    document.settings.layout.body_tracking = 20;
                    document.settings.layout.heading_tracking = 100;
                    document.settings.layout.pagination_balance = -2;
                }
                8 => document.settings.layout.body_tracking = -10,
                9 => document.text.clear(),
                _ => {}
            }
            let language = if step < 6 { Some("nb") } else { Some("en") };
            let blocks = markdown::parse_shared(&document.text, None);
            let fresh = Paper::compose(&document, &blocks, "", None, language);
            let warm = layout.compose(&document, &blocks, "", None, language);
            assert_eq!(warm.page_count(), fresh.page_count());
            for page in 0..fresh.page_count() {
                assert_eq!(
                    warm.inspect_layout(page + 1).unwrap(),
                    fresh.inspect_layout(page + 1).unwrap()
                );
                for dark in [false, true] {
                    assert!(
                        warm.preview(page, dark, 256).pixels()
                            == fresh.preview(page, dark, 256).pixels()
                    );
                }
            }
            assert_eq!(warm.source_positions.len(), fresh.source_positions.len());
            for anchor in &fresh.source_positions {
                let p = anchor.position;
                assert_eq!(
                    warm.source_at(p.page, 100., p.y),
                    fresh.source_at(p.page, 100., p.y)
                );
            }
            let cache = layout.lines.borrow();
            if step == 0 {
                assert!(cache.hits > 0);
            }
            if step == 9 {
                assert!(cache.entries.is_empty());
                assert_eq!((cache.bytes, cache.line_count), (0, 0));
            }
        }
    }
}
