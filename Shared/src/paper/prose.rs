//! Reuse immutable lines for paragraphs and page fields. Independently
//! paged book chapters have their own cache. Linked files are resolved
//! again on each composition.
use super::*;
use std::cell::RefCell;

/// One active document or book. Publishing and printing always compose afresh.
#[derive(Default)]
pub struct PreviewLayout {
    pub(super) book: RefCell<book::Cache>,
    style: Option<crate::document::DocumentStyle>,
    language: Option<String>,
    lines: Rc<RefCell<LineCache>>,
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
            Reuse::Preview(self),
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
            Reuse::Preview(self),
        )
    }

    pub(super) fn line_cache(
        &mut self,
        settings: &Settings,
        language: Option<&str>,
    ) -> &Rc<RefCell<LineCache>> {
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
pub(super) struct LineCache {
    limits: Limits,
    pub(super) fields: page_fields::Cache,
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
    expanded: bool,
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
    fill: Option<fine::LineFill>,
    text_bytes: usize,
    runs: Vec<u8>,
}

impl Paragraph {
    fn new(request: breaks::Request<'_>, digits: Digits) -> Option<(Self, usize)> {
        let breaks::Request {
            spans,
            face,
            size,
            width,
            indent,
            base,
            fill,
        } = request;
        if spans.len() > 48 {
            return None;
        }
        let bytes = spans.iter().map(|s| s.text.len()).sum::<usize>();
        if bytes > 16384 {
            return None;
        }
        let origin = spans.first()?.source.as_ref()?.start;
        // One contiguous key for both hashing and exact equality. Each run
        // has a fixed header followed by its UTF-8 bytes. The rendered length
        // is independent of the source range (e.g. Markdown delimiters).
        const HEADER: usize = 3 * size_of::<usize>() + 3;
        let mut runs = Vec::with_capacity(bytes + spans.len() * HEADER);
        for span in spans {
            let source = span.source.as_ref()?;
            if !span.simple_text() || source.start < origin || source.end < source.start {
                return None;
            }
            runs.extend_from_slice(&span.text.len().to_ne_bytes());
            runs.extend_from_slice(&(source.start - origin).to_ne_bytes());
            runs.extend_from_slice(&(source.end - origin).to_ne_bytes());
            runs.extend_from_slice(&[span.bold as u8, span.italic as u8, span.code as u8]);
            runs.extend_from_slice(span.text.as_bytes());
        }
        Some((
            Self {
                face,
                digits,
                size: size.to_bits(),
                width: width.to_bits(),
                indent: indent.to_bits(),
                tracking: base,
                fill,
                text_bytes: bytes,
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

impl LineCache {
    // Filled alternatives must never displace the base measurements that
    // the next spacing search needs. Both forms use the variant budget.
    pub(super) fn reserve_variant(&mut self, count: usize) -> bool {
        if self.optimized_lines + count > self.limits.variants {
            return false;
        }
        self.optimized_lines += count;
        true
    }

    // Bound retained native lines and input text per tab. Discard paragraphs
    // absent from the latest layout, including deleted and superseded text.
    pub(super) fn finish(&mut self) {
        self.fields.finish();
        self.entries.retain(|key, cached| {
            if std::mem::take(&mut cached.used) {
                return true;
            }
            self.line_count -= cached.lines.len();
            for variant in cached.optimized.iter().filter_map(|(_, v)| v.as_ref()) {
                self.optimized_lines -= variant.line_count() + variant.filled_line_count();
            }
            self.bytes -= key.text_bytes;
            false
        });
    }

    fn lookup(&mut self, key: &Paragraph, origin: usize) -> Option<(Vec<Line>, bool)> {
        let cached = self.entries.get_mut(key)?;
        #[cfg(test)]
        {
            self.hits += 1;
        }
        cached.used = true;
        let mut lines = cached.lines.clone();
        for line in &mut lines {
            line.source = line.source.map(|offset| offset + origin);
        }
        Some((lines, cached.expanded))
    }

    fn store(&mut self, key: Paragraph, origin: usize, lines: &[Line], expanded: bool) {
        let bytes = key.text_bytes;
        if !lines.is_empty()
            && self.line_count + lines.len() <= self.limits.lines
            && self.bytes + bytes <= self.limits.bytes
        {
            let mut relative = lines.to_vec();
            for line in &mut relative {
                line.source = line.source.map(|offset| offset - origin);
            }
            self.line_count += lines.len();
            self.bytes += bytes;
            self.entries.insert(
                key,
                Cached {
                    lines: relative,
                    expanded,
                    probes: Vec::new(),
                    optimized: Vec::new(),
                    used: true,
                },
            );
        }
    }
}

// A tracking search and its dynamic line breaks use the same base
// paragraph. Look it up once, even when several line counts are tried.
pub(super) struct Trials<'a> {
    setter: &'a mut Typesetter,
    request: breaks::Request<'a>,
    cached: Option<CachedTrials<'a>>,
}

struct CachedTrials<'a> {
    paragraph: &'a mut Cached,
    origin: usize,
    optimized_lines: &'a mut usize,
    limit: usize,
}

impl Trials<'_> {
    pub(super) fn tracking(&mut self, tracking: i16) -> fine::Measure {
        if let Some(cached) = &self.cached
            && let Some((_, result)) = cached.paragraph.probes.iter().find(|(v, _)| *v == tracking)
        {
            return *result;
        }
        let breaks::Request {
            spans,
            face,
            size,
            width,
            indent,
            ..
        } = self.request;
        let lines = self
            .setter
            .shape_prose(spans, face, size, width, indent, tracking);
        let result = fine::Measure::new(&lines, width, spans);
        if let Some(cached) = &mut self.cached {
            cached.paragraph.probes.push((tracking, result));
        }
        result
    }

    // One result per target line count. Bound alternatives separately so
    // early trials cannot crowd out base paragraphs later in the document.
    pub(super) fn variant(&mut self, count: usize) -> Option<breaks::Variant> {
        let Some(cached) = &mut self.cached else {
            return self.request.optimize(self.setter, count);
        };
        let variants = &mut cached.paragraph.optimized;
        if let Some((_, result)) = variants.iter().find(|(n, _)| *n == count) {
            return result.as_ref().map(|v| v.at_origin(cached.origin));
        }
        let mut result = self.request.optimize(self.setter, count);
        if *cached.optimized_lines + count <= cached.limit || result.is_none() {
            if let Some(v) = &mut result {
                if self.request.fill.is_some() {
                    v.enable_fill_reuse();
                }
                *cached.optimized_lines += count;
            }
            variants.push((count, result.clone()));
        }
        result
    }
}

impl Typesetter {
    pub(super) fn with_trials<T>(
        &mut self,
        request: breaks::Request<'_>,
        choose: impl FnOnce(&mut Trials<'_>) -> T,
    ) -> T {
        let cache = self.line_cache.clone();
        let mut cache = cache.as_ref().map(|c| c.borrow_mut());
        let cached = cache.as_deref_mut().and_then(|c| {
            let (key, origin) = Paragraph::new(request, self.digits)?;
            let paragraph = c.entries.get_mut(&key)?;
            // A reused chapter can enter the spacing search without shaping
            // its base paragraphs again. Keep the measurements it still uses.
            paragraph.used = true;
            Some(CachedTrials {
                paragraph,
                origin,
                optimized_lines: &mut c.optimized_lines,
                limit: c.limits.variants,
            })
        });
        choose(&mut Trials {
            setter: self,
            request,
            cached,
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
        width: f64,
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
            let changed = self.expand_lines(spans, &mut trial, tracking, width, max);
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
            width,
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
        self.paragraph_lines(
            breaks::Request {
                spans,
                face,
                size,
                width,
                indent: first_indent,
                base: tracking,
                fill: None,
            },
            None,
        )
        .0
    }

    // Cache the final spacing for ordinary paragraphs. Lookahead and
    // single-line measurements request unfilled lines. A prescribed break
    // pattern is a separate shape and must never replace the native wrap.
    pub(super) fn paragraph_lines(
        &mut self,
        request: breaks::Request<'_>,
        variant: Option<&breaks::Variant>,
    ) -> (Vec<Line>, bool) {
        let breaks::Request {
            spans,
            face,
            size,
            width,
            indent,
            base,
            fill,
        } = request;
        if let Some(v) = variant.filter(|v| v.width == width) {
            return v.place(self, request);
        }
        let key = if self.line_cache.is_some() {
            Paragraph::new(request, self.digits)
        } else {
            None
        };
        if let (Some(cache), Some((key, origin))) = (&self.line_cache, &key)
            && let Some(lines) = cache.borrow_mut().lookup(key, *origin)
        {
            return lines;
        }
        // No cache borrow while filling. The shaper may reuse individual
        // lines shared by other paragraphs.
        let mut lines = self.shape_prose(spans, face, size, width, indent, base);
        let expanded =
            fill.is_some_and(|fill| self.fill_lines(spans, &mut lines, base, width, fill));
        if let (Some(cache), Some((key, origin))) = (&self.line_cache, key) {
            cache.borrow_mut().store(key, origin, &lines, expanded);
        }
        (lines, expanded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::DocumentStyle, markdown};

    #[test]
    fn identical_text_and_source_ranges_still_distinguish_style_boundaries() {
        // Rendered byte lengths need not follow source offsets, e.g. for
        // escaped text. Keep the emphasis boundary in the paragraph key.
        let runs = |first: &str, second: &str| {
            [
                Span {
                    text: first.into(),
                    source: Some(2..6),
                    ..Span::default()
                },
                Span {
                    text: second.into(),
                    source: Some(6..11),
                    bold: true,
                    ..Span::default()
                },
            ]
        };
        let cache = Rc::new(RefCell::new(LineCache::default()));
        let mut setter = Typesetter {
            line_cache: Some(cache.clone()),
            ..Default::default()
        };
        let face = setter.style.body.regular();
        for spans in [runs("ø", "yene"), runs("øy", "ene"), runs("ø", "yene")] {
            setter.prose_lines(&spans, face, 11., 300., 0., 0);
        }
        assert_eq!(cache.borrow().entries.len(), 2);
        assert_eq!(cache.borrow().hits, 1);
    }

    #[test]
    fn filled_lines_keep_their_spacing_and_count_across_edits_and_settings() {
        let paragraph = "Mange **ord** i teksten ved den gamle brygga. ".repeat(5);
        let mut preview = PreviewLayout::default();
        for (prefix, step) in [
            ("", 0),
            ("Æble 🍏", 0),
            ("Litt mer tekst", 2),
            ("Kort", -2),
            ("", 1),
            ("", -1),
            ("", 0),
        ] {
            let text =
                format!("{prefix}\n\n{paragraph}\n\n<!-- linje:tracking 0% -->\n\n{paragraph}");
            let mut doc = Document::from_markdown(&text);
            doc.settings.layout.disable_fine_tuning = step == -2;
            doc.settings.layout.fine_tuning_strength = step.max(-1);
            let blocks = markdown::parse(&doc.text, None);
            let fresh = Paper::compose(&doc, &blocks, "", None, Some("nb"));
            for _ in 0..2 {
                let warm = preview.compose(&doc, &blocks, "", None, Some("nb"));
                assert_eq!(warm.page_count(), fresh.page_count());
                assert_eq!(warm.adjusted_paragraphs, fresh.adjusted_paragraphs);
                for page in 1..=fresh.page_count() {
                    assert_eq!(
                        warm.inspect_layout(page).unwrap(),
                        fresh.inspect_layout(page).unwrap(),
                        "step {step}"
                    );
                }
            }
        }
        let cache = preview.lines.borrow();
        assert!(cache.hits > 0);
        assert!(cache.entries.values().any(|entry| entry.expanded));
    }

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
        let cache = Rc::new(RefCell::new(LineCache::default()));
        cache.borrow_mut().limits.lines = 1;
        t.line_cache = Some(cache.clone());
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
        let cache = Rc::new(RefCell::new(LineCache::default()));
        c.typesetter.line_cache = Some(cache.clone());
        let blocks = markdown::parse_shared("Båter i kveldssol ved fjorden.", None);
        let spans = &blocks[0].spans;
        let base = c
            .typesetter
            .prose_lines(spans, c.body_face, 11., 100., 0., 0);
        for _ in 0..2 {
            c.typesetter.with_trials(
                breaks::Request {
                    spans,
                    face: c.body_face,
                    size: 11.,
                    width: 100.,
                    indent: 0.,
                    base: 0,
                    fill: None,
                },
                |trials| {
                    for value in [-1, -2, 1] {
                        trials.tracking(value);
                    }
                    trials.tracking(2);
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
    fn dynamic_fill_follows_source_edits_and_respects_the_line_budget() {
        let cache = Rc::new(RefCell::new(LineCache::default()));
        let mut setter = Typesetter {
            line_cache: Some(cache.clone()),
            ..Default::default()
        };
        let mut reference = Typesetter::default();
        let text = "Ved brygga står fem små båter. ".repeat(10);
        let metrics = |(lines, expanded): (Vec<Line>, bool)| {
            let positions = lines
                .iter()
                .map(|l| (l.source, l.width, l.tracking))
                .collect::<Vec<_>>();
            (positions, expanded)
        };
        // First consider the breaks without placing them. Then move the
        // paragraph in both directions, including before the original offset.
        for origin in [100, 500, 0, 20] {
            let spans = [Span {
                text: text.clone(),
                source: Some(origin..origin + text.chars().count()),
                ..Default::default()
            }];
            let req = breaks::Request {
                spans: &spans,
                face: setter.style.body.regular(),
                size: 11.,
                width: 320.,
                indent: 0.,
                base: 0,
                fill: Some(fine::LineFill {
                    limit: 20,
                    extra: 8,
                }),
            };
            let n = setter.paragraph_lines(req, None).0.len();
            let expected = [n, n + 1]
                .into_iter()
                .find_map(|count| req.optimize(&mut reference, count))
                .unwrap();
            let variant = setter
                .with_trials(req, |trials| trials.variant(expected.line_count()))
                .unwrap();
            if origin == 100 {
                assert_eq!(variant.filled_line_count(), 0);
                continue;
            }
            if origin == 500 {
                let limit = cache.borrow().optimized_lines;
                cache.borrow_mut().limits.variants = limit;
                let placed = setter.paragraph_lines(req, Some(&variant));
                assert!(placed.1);
                assert_eq!(
                    metrics(placed),
                    metrics(reference.paragraph_lines(req, Some(&expected)))
                );
                assert_eq!(variant.filled_line_count(), 0);
                assert_eq!(cache.borrow().optimized_lines, limit);
                cache.borrow_mut().limits = Limits::default();
            } else {
                assert_eq!(variant.filled_line_count(), variant.line_count());
            }
            for change in [
                req,
                breaks::Request { fill: None, ..req },
                breaks::Request { base: 20, ..req },
                breaks::Request {
                    fill: Some(fine::LineFill { limit: 0, extra: 8 }),
                    ..req
                },
            ] {
                assert_eq!(
                    metrics(setter.paragraph_lines(change, Some(&variant))),
                    metrics(reference.paragraph_lines(change, Some(&expected)))
                );
            }
            assert_eq!(variant.filled_line_count(), variant.line_count());
            cache.borrow_mut().finish();
        }
        cache.borrow_mut().finish();
        assert_eq!(cache.borrow().line_count, 0);
        assert_eq!(cache.borrow().optimized_lines, 0);
    }

    #[test]
    fn variants_do_not_crowd_out_base_measurements_or_change_uncached_output() {
        let mut t = Typesetter::default();
        let cache = Rc::new(RefCell::new(LineCache::default()));
        t.line_cache = Some(cache.clone());
        let text = ["Den lille båten ligger ved brygga."; 8].join(" ");
        let blocks = markdown::parse_shared(&text, None);
        let req = breaks::Request {
            spans: &blocks[0].spans,
            face: t.style.body.regular(),
            size: 11.,
            width: 320.,
            indent: 0.,
            base: 0,
            fill: None,
        };
        let original = t.prose_lines(req.spans, req.face, req.size, req.width, 0., 0);
        let n = original.len();
        let compare = |v: breaks::Variant| {
            v.for_measurement(req.width)
                .unwrap()
                .iter()
                .map(|l| (l.source, l.width))
                .collect::<Vec<_>>()
        };
        let count = [n, n + 1]
            .into_iter()
            .find(|&n| req.optimize(&mut t, n).is_some())
            .unwrap();
        let result = compare(t.with_trials(req, |trials| trials.variant(count)).unwrap());
        assert_eq!(cache.borrow().line_count, n);
        assert_eq!(cache.borrow().optimized_lines, count);
        cache.borrow_mut().finish();
        cache.borrow_mut().finish();
        assert_eq!(cache.borrow().optimized_lines, 0);
        cache.borrow_mut().optimized_lines = Limits::default().variants;
        t.prose_lines(req.spans, req.face, req.size, req.width, 0., 0);
        assert_eq!(
            compare(t.with_trials(req, |trials| trials.variant(count)).unwrap()),
            result
        );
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

    fn check_preview(preview: &mut PreviewLayout, doc: &Document, blocks: &[Block]) -> Paper {
        let warm = preview.compose(doc, blocks, "", None, Some("nb"));
        let published = Paper::compose(doc, blocks, "", None, Some("nb"));
        let reference =
            Paper::compose_settings(doc, blocks, "", None, Some("nb"), None, Reuse::Disabled);
        reference.assert_same_layout(&[&warm, &published]);
        warm
    }

    fn locked_lines(paper: &Paper, range: &Range<usize>, expected: i16) -> Range<usize> {
        let mut pages = paper.pages.iter().enumerate().flat_map(|(page, marks)| {
            marks.0.iter().filter_map(move |mark| match mark {
                Mark::Text { line, .. } if line.source.is_some_and(|at| range.contains(&at)) => {
                    assert_eq!(line.tracking, expected);
                    Some(page)
                }
                _ => None,
            })
        });
        let first = pages.next().expect("missing locked text");
        let last = pages.fold(first, |_, page| page);
        first..last + 1
    }

    #[test]
    fn switching_pagination_settings_keeps_explicit_tracking_and_breaks() {
        // Deliberately identical prose. The zero override, custom values and
        // automatic paragraph must remain distinct when reusing earlier trials.
        let paragraph =
            "På brygga veide vi **tolv** kasser med blåbær. Det ble 10 kg i hver. ".repeat(3);
        let text = format!(
            "# Målinger\n\n{paragraph}\n\n\
             <!-- linje:tracking 0% -->\n\n{paragraph}\n\n\
             <!-- linje:tracking -0.7% -->\n\n{paragraph}\n\n\
             <!-- linje:pagebreak -->\n\n\
             <!-- linje:tracking 2% -->\n\n## Resultat\n\n\
             <!-- linje:tracking 1.4% -->\n\n{paragraph}\n\n\
             - Kontroll[^a]\n- Neste måling\n\n\
             | Vare | Vekt |\n| --- | ---: |\n| Blåbær | 10 kg |\n\n[^a]: Sjekk vekten."
        );
        let mut doc = Document::from_markdown(&text);
        let blocks = markdown::parse(&doc.text, None);
        let locks: Vec<_> = blocks
            .iter()
            .filter_map(|block| {
                let tracking = block.tracking?;
                Some((tracking.start..tracking.end, tracking.value?))
            })
            .collect();
        assert_eq!(
            locks.iter().map(|(_, value)| *value).collect::<Vec<_>>(),
            [0, -7, 20, 14]
        );

        let mut preview = PreviewLayout::default();
        for style in [DocumentStyle::Contemporary, DocumentStyle::Editorial] {
            doc.settings.document_style = Some(style);
            for fill in [-2, 2, -1, 1, 0] {
                for step in [2, -2, 1, -1, 0] {
                    let layout = &mut doc.settings.layout;
                    layout.pagination_balance = fill;
                    layout.disable_fine_tuning = step == -2;
                    layout.fine_tuning_strength = step.max(-1);
                    layout.body_tracking = 8;
                    layout.paragraph_gap = Some(5.);
                    let warm = check_preview(&mut preview, &doc, &blocks);
                    if step == -2 {
                        assert_eq!(warm.adjusted_paragraphs, 0);
                    }
                    let pages: Vec<_> = locks
                        .iter()
                        .map(|(range, value)| locked_lines(&warm, range, *value))
                        .collect();
                    assert!(pages[1].end <= pages[2].start);
                }
            }
        }
    }

    #[test]
    fn preview_and_publication_match_layout_without_line_reuse() {
        let mut preview = PreviewLayout::default();
        let mut text = String::new();
        for i in 0..14 {
            if i == 6 {
                text.push_str("<!-- linje:pagebreak -->\n\n## Bak kaia\n\n");
            }
            if i == 9 {
                text.push_str("<!-- linje:tracking 0% -->\n\n");
            }
            text.push_str(&format!("Måling {i}. "));
            text.push_str(
                &"En **liten båt** går fra brygga. Vi veier 12 kg *tang* og ser på blåbær 🍎. "
                    .repeat(3),
            );
            text.push_str("Ferdig.\n\n");
        }
        text.push_str("Siste måling[^a].\n\n[^a]: Notat om målingene.");
        for (style, strength, balance) in [
            (DocumentStyle::Contemporary, 0, 0),
            (DocumentStyle::Literary, 2, -1),
            (DocumentStyle::Editorial, 1, 0),
            (DocumentStyle::Technical, 2, 2),
        ] {
            for prefix in ["", "Ny øy 🏝️.\n\n", ""] {
                let mut doc = Document::from_markdown(&format!("{prefix}{text}"));
                doc.settings.document_style = Some(style);
                doc.settings.layout.fine_tuning_strength = strength;
                doc.settings.layout.pagination_balance = balance;
                let blocks = markdown::parse(&doc.text, None);
                check_preview(&mut preview, &doc, &blocks);
            }
        }
    }
}
