//! Reuse immutable lines, never page positions or the contents of linked files.
use super::*;
use std::cell::RefCell;

/// One active document or book. Publishing and printing always compose afresh.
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
        Paper::compose_settings(
            document,
            blocks,
            date,
            remote_images,
            language,
            None,
            Some(self),
        )
    }

    pub fn compose_with_chapters(
        &mut self,
        document: &Document,
        blocks: &[Block],
        date: &str,
        remote_images: Option<&dyn RemoteImages>,
        language: Option<&str>,
        chapters: &[ChapterMargins],
    ) -> Paper {
        Paper::compose_settings(
            document,
            blocks,
            date,
            remote_images,
            language,
            Some(chapters),
            Some(self),
        )
    }

    pub(super) fn paragraphs(
        &mut self,
        settings: &Settings,
        language: Option<&str>,
    ) -> &Rc<RefCell<Paragraphs>> {
        if self.style != settings.document_style || self.language.as_deref() != language {
            self.style = settings.document_style;
            self.language = language.map(str::to_owned);
            self.lines = Rc::default();
        }
        self.lines.borrow_mut().limits = Limits::PREVIEW;
        &self.lines
    }
}

#[derive(Default)]
pub(super) struct Paragraphs {
    limits: Limits,
    pub(super) pages: ark_core::composition::Cache,
    entries: HashMap<Paragraph, Cached>,
    #[cfg(test)]
    hits: usize,
    line_count: usize,
    optimized_lines: usize,
    bytes: usize,
}

struct Cached {
    lines: Vec<Line>,
    // Store scalar metrics for tracking probes and shaped lines for the
    // dynamic breaks. Evict both with the base paragraph, never cache pages.
    probes: Vec<(i16, fine::Measure)>,
    optimized: Vec<(usize, Option<breaks::Variant>)>,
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
        if spans.len() > 48 || spans.iter().map(|s| s.text.len()).sum::<usize>() > 16384 {
            return None;
        }
        let origin = spans.first()?.source.as_ref()?.start;
        let mut runs = Vec::with_capacity(spans.len());
        for span in spans {
            let source = span.source.as_ref()?;
            if !span.simple_text() || source.start < origin || source.end < source.start {
                return None;
            }
            runs.push(RunKey {
                text: span.text.clone(),
                source: source.start - origin..source.end - origin,
                bold: span.bold,
                italic: span.italic,
                code: span.code,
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

struct Limits {
    lines: usize,
    variants: usize,
    bytes: usize,
}

impl Limits {
    // Active previews need room for the unchanged body, line fill trials
    // and alternative breaks. The 500-page editing fixture uses about
    // 30,000 lines, 18,000 alternative lines and 2 MB of input keys.
    // These are ceilings, never preallocated. A miss always shapes afresh.
    const PREVIEW: Self = Self {
        lines: 32 * 1024,
        variants: 20 * 1024,
        bytes: 2 * 1024 * 1024,
    };
}

// A single publication only reuses work between layout trials.
impl Default for Limits {
    fn default() -> Self {
        Self {
            lines: 6144,
            variants: 4096,
            bytes: 512 * 1024,
        }
    }
}

impl Paragraphs {
    // Bound retained native lines and input text per tab. Discard paragraphs
    // absent from the latest layout, including deleted and superseded text.
    pub(super) fn finish(&mut self) {
        self.entries.retain(|key, cached| {
            if std::mem::take(&mut cached.used) {
                return true;
            }
            self.line_count -= cached.lines.len();
            self.optimized_lines -= cached
                .optimized
                .iter()
                .filter_map(|(_, v)| v.as_ref())
                .map(|v| v.lines.len())
                .sum::<usize>();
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
            && self.line_count + lines.len() <= self.limits.lines
            && self.bytes + bytes <= self.limits.bytes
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
                    optimized: Vec::new(),
                    used: true,
                },
            );
        }
        lines
    }
}

impl Typesetter {
    // Every tracking proposal uses the real measure. Only the spacing
    // differs, so create and hash the paragraph key once per search.
    pub(super) fn measure_variants(
        &mut self,
        req: breaks::Request<'_>,
        choose: impl FnOnce(&mut dyn FnMut(i16) -> fine::Measure),
    ) {
        let breaks::Request {
            spans,
            face,
            size,
            width,
            indent,
            base,
        } = req;
        let cache = self.paragraphs.clone();
        let mut cache = cache.as_ref().map(|c| c.borrow_mut());
        let mut entry = cache.as_mut().and_then(|c| {
            let (key, _) = Paragraph::new(spans, face, self.digits, size, width, indent, base)?;
            c.entries.get_mut(&key)
        });
        choose(&mut |tracking| {
            if let Some(cached) = &entry
                && let Some((_, result)) = cached.probes.iter().find(|(v, _)| *v == tracking)
            {
                return *result;
            }
            let lines = self.shape_prose(spans, face, size, width, indent, tracking);
            let result = fine::Measure::new(&lines, width, spans);
            if let Some(cached) = &mut entry {
                cached.probes.push((tracking, result));
            }
            result
        })
    }

    // Smooth the extra space from both ends. The last line retains the
    // paragraph's spacing and a nearly full line limits its neighbours.
    // Only the two stronger stops can exceed this step and need lookahead.
    const MAX_TRACKING_CHANGE: i16 = 8;

    fn fill_limits(lines: &[Line], width: f64, max: i16) -> Vec<i16> {
        if max <= Self::MAX_TRACKING_CHANGE {
            return Vec::new();
        }
        let mut next = 0;
        let mut limits = vec![0; lines.len()];
        for (line, limit) in lines.iter().zip(&mut limits).rev() {
            #[cfg(target_os = "macos")]
            let units = line.utf16_len;
            #[cfg(windows)]
            let units = line.logical_text.encode_utf16().count();
            let room = (width - line.inset - line.width).max(0.);
            let estimate = (room * 1000. / (line.base_size * units.max(1) as f64)) as i16;
            next = estimate.min(max).min(next + Self::MAX_TRACKING_CHANGE);
            *limit = next;
        }
        limits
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
        let max = fill.extra.min(fill.limit - tracking);
        if max > Self::MAX_TRACKING_CHANGE {
            // A font can veto a predicted expansion. Check actual neighbours
            // before replacing the original, including the untouched tail.
            let mut trial = lines.to_vec();
            let changed = self.expand_lines(spans, &mut trial, tracking, fill.width, max);
            if trial.windows(2).all(|pair| {
                (pair[1].tracking - pair[0].tracking).abs() <= Self::MAX_TRACKING_CHANGE
            }) {
                if changed {
                    for (line, replacement) in lines.iter_mut().zip(trial) {
                        *line = replacement;
                    }
                }
                return changed;
            }
        }
        self.expand_lines(
            spans,
            lines,
            tracking,
            fill.width,
            max.min(Self::MAX_TRACKING_CHANGE),
        )
    }

    fn expand_lines(
        &mut self,
        spans: &[Span],
        lines: &mut [Line],
        tracking: i16,
        measure: f64,
        max: i16,
    ) -> bool {
        let mut changed = false;
        let mut runs = spans.iter();
        let mut remaining = runs.next().map(|s| (s, s.text.as_str()));
        let mut slice = Vec::new();
        let count = lines.len() - 1;
        let limits = Self::fill_limits(&lines[..count], measure, max);
        let mut previous = max;
        for (i, line) in lines[..count].iter_mut().enumerate() {
            let allowed = limits
                .get(i)
                .copied()
                .unwrap_or(max)
                .min(previous + Self::MAX_TRACKING_CHANGE);
            previous = 0;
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
            if chars < 2 || line.width + line.inset >= measure {
                continue;
            }
            let width = measure - line.inset;
            let size = line.base_size;
            let estimate =
                ((width - line.width) * 1000. / (size * f64::from(chars))).floor() as i16;
            let delta = estimate.min(allowed);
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
                        previous = step;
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

impl Typesetter {
    // One memo per target line count. Only store relative source anchors
    // and bound these lines separately. Storing early alternatives must
    // never prevent later base paragraphs from caching their measurements.
    pub(super) fn paragraph_variant(
        &mut self,
        req: breaks::Request<'_>,
        count: usize,
    ) -> Option<breaks::Variant> {
        let Some(cache) = self.paragraphs.clone() else {
            return req.optimize(self, count);
        };
        let Some((key, origin)) = Paragraph::new(
            req.spans,
            req.face,
            self.digits,
            req.size,
            req.width,
            req.indent,
            req.base,
        ) else {
            return req.optimize(self, count);
        };
        let mut cache = cache.borrow_mut();
        let space = cache.optimized_lines + count <= cache.limits.variants;
        let Some(cached) = cache.entries.get_mut(&key) else {
            return req.optimize(self, count);
        };
        if let Some((_, result)) = cached.optimized.iter().find(|(n, _)| *n == count) {
            let mut result = result.clone()?;
            result.rebase(0, origin);
            return Some(result);
        }
        let result = req.optimize(self, count);
        if space || result.is_none() {
            let mut relative = result.clone();
            if let Some(v) = &mut relative {
                v.rebase(origin, 0);
            }
            cached.optimized.push((count, relative));
            if result.is_some() {
                cache.optimized_lines += count;
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::DocumentStyle, markdown};

    #[test]
    fn edits_before_between_and_after_page_breaks_match_fresh_layout() {
        let mut preview = PreviewLayout::default();
        let mut paragraphs: Vec<_> = (0..120)
            .map(|n| {
                format!(
                    "Avsnitt {n}. {}",
                    "Målinger ved **brygga** etter flommen. ".repeat(5)
                )
            })
            .collect();
        let tail = paragraphs.pop().unwrap();
        for edit in [None, Some(0), Some(59), Some(118)] {
            if let Some(index) = edit {
                paragraphs[index].insert_str(0, "Ny måling 🍎. ");
            }
            let source = format!(
                "# Oversikt\n\n{}\n\n<!-- linje:pagebreak -->\n\n## Etterpå\n\n{tail}[^n]\n\n[^n]: Kilde.",
                paragraphs.join("\n\n")
            );
            let mut document = Document::from_markdown(&source);
            document.settings.contents = true;
            let blocks = markdown::parse_shared(&document.text, None);
            let warm = preview.compose(&document, &blocks, "", None, Some("nb"));
            let fresh = Paper::compose(&document, &blocks, "", None, Some("nb"));
            assert_eq!(warm.page_count(), fresh.page_count());
            assert_eq!(warm.adjusted_paragraphs, fresh.adjusted_paragraphs);
            for n in 1..=fresh.page_count() {
                assert_eq!(
                    warm.inspect_layout(n).unwrap(),
                    fresh.inspect_layout(n).unwrap()
                );
            }
            for anchor in &fresh.source_positions {
                let p = anchor.position;
                assert_eq!(
                    warm.source_at(p.page, 100., p.y),
                    fresh.source_at(p.page, 100., p.y)
                );
            }
        }
    }

    #[test]
    fn a_full_cache_still_shapes_misses_and_releases_unused_lines() {
        let mut t = Typesetter::default();
        let cache = Rc::new(RefCell::new(Paragraphs::default()));
        cache.borrow_mut().limits.lines = 1;
        t.paragraphs = Some(cache.clone());
        let blocks = markdown::parse_shared("Kort.\n\nAnnen tekst.", None);
        let face = t.style.body.regular();
        let shape = |t: &mut Typesetter, i: usize| {
            t.prose_lines(&blocks[i].spans, face, 11., 300., 0., 0)[0].width
        };
        let first = shape(&mut t, 0);
        cache.borrow_mut().finish();
        let second = shape(&mut t, 1);
        assert_ne!(first, second);
        assert_eq!(cache.borrow().line_count, 1);
        cache.borrow_mut().finish();
        assert!(cache.borrow().entries.is_empty());
        assert_eq!(shape(&mut t, 1), second);
        assert_eq!(cache.borrow().line_count, 1);
    }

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
            c.typesetter.measure_variants(
                breaks::Request {
                    spans,
                    face: c.body_face,
                    size: 11.,
                    width: 100.,
                    indent: 0.,
                    base: 0,
                },
                |measure| {
                    for value in [-1, -2, 1] {
                        measure(value);
                    }
                    measure(2);
                },
            );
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
    fn variants_do_not_crowd_out_base_measurements_or_change_uncached_output() {
        let mut t = Typesetter::default();
        let cache = Rc::new(RefCell::new(Paragraphs::default()));
        t.paragraphs = Some(cache.clone());
        let text = ["Den lille båten ligger ved brygga."; 8].join(" ");
        let blocks = markdown::parse_shared(&text, None);
        let req = breaks::Request {
            spans: &blocks[0].spans,
            face: t.style.body.regular(),
            size: 11.,
            width: 320.,
            indent: 0.,
            base: 0,
        };
        let original = t.prose_lines(req.spans, req.face, req.size, req.width, 0., 0);
        let n = original.len();
        let compare = |v: breaks::Variant| {
            v.lines
                .iter()
                .map(|l| (l.source, l.width))
                .collect::<Vec<_>>()
        };
        let count = [n, n + 1]
            .into_iter()
            .find(|&n| req.optimize(&mut t, n).is_some())
            .unwrap();
        let result = compare(t.paragraph_variant(req, count).unwrap());
        assert_eq!(cache.borrow().line_count, n);
        assert_eq!(cache.borrow().optimized_lines, count);
        cache.borrow_mut().finish();
        cache.borrow_mut().finish();
        assert_eq!(cache.borrow().optimized_lines, 0);
        cache.borrow_mut().optimized_lines = Limits::default().variants;
        t.prose_lines(req.spans, req.face, req.size, req.width, 0., 0);
        assert_eq!(compare(t.paragraph_variant(req, count).unwrap()), result);
        assert_eq!(cache.borrow().line_count, n);
        assert_eq!(cache.borrow().optimized_lines, Limits::default().variants);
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
                assert!(warm.preview(page, 256).pixels() == fresh.preview(page, 256).pixels());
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
                assert_eq!(
                    (cache.bytes, cache.line_count, cache.optimized_lines),
                    (0, 0, 0)
                );
            }
        }
    }
}
