//! Bounded paragraph line breaking for ragged-right prose. Word edges are
//! proposals, never substitutes for the platform's final shaping and metrics.
use super::*;
use std::cell::OnceCell;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Quality {
    pub penalty: f64,
    pub conflict: bool,
}

pub(super) fn text_of(spans: &[Span]) -> std::borrow::Cow<'_, str> {
    match spans {
        [span] => std::borrow::Cow::Borrowed(&span.text),
        _ => std::borrow::Cow::Owned(spans.iter().map(|s| s.text.as_str()).collect()),
    }
}

fn number(word: &str) -> bool {
    let digits = word.trim_start_matches(['(', '«', '+', '-', '−']);
    digits.starts_with(|c: char| c.is_ascii_digit())
        && digits
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ':' | '–' | '-'))
}

fn together(left: &str, right: &str) -> bool {
    let right = right.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '»']);
    if matches!(left, "§" | "§§" | "kl." | "Kl." | "nr." | "Fig." | "fig.") {
        return number(right);
    }
    const UNITS: &[&str] = &[
        "%", "‰", "°", "°C", "°F", "kg", "g", "mg", "µg", "t", "m", "mm", "cm", "km", "m²", "m³",
        "cm²", "mm²", "km²", "l", "ml", "dl", "L", "s", "ms", "min", "h", "km/t", "m/s", "Hz",
        "kHz", "V", "A", "W", "kW", "kWh", "N", "Pa", "kPa", "kr", "NOK", "EUR", "USD", "MB", "GB",
    ];
    number(left) && UNITS.contains(&right)
}

pub(super) fn tail(fraction: f64) -> f64 {
    ((0.35 - fraction).max(0.) / 0.15).powi(2)
}

// A gentle slope through common right edges, steep below 80%. The last
// line has no right-edge target. Scores are expressed in body-line units.
fn body(fill: f64, previous: Option<f64>, indent: f64) -> f64 {
    // An opening with white space at both margins looks shorter. Increase
    // the right-edge cost in proportion to the actual first-line indent.
    (6. + 128. * indent) * (0.96 - fill).max(0.).powi(2)
        + 42. * (0.80 - fill).max(0.).powi(2)
        + previous.map_or(0., |p| 4. * ((fill - p).abs() - 0.06).max(0.).powi(2))
}

fn isolated(word: &str, fill: f64) -> f64 {
    if fill >= 0.34 || word.contains(char::is_whitespace) {
        return 0.;
    }
    // A ninth letter does not suddenly make a very short ending natural.
    let target = 0.34 * 8. / word.graphemes(true).count().max(8) as f64;
    2.5 * (1. - fill / target).max(0.)
}

fn address_or_identifier(token: &str) -> bool {
    token.contains(['@', '_'])
        || token.contains("://")
        || token.starts_with("www.")
        || token
            .split_once('/')
            .is_some_and(|(host, _)| host.contains('.'))
}

impl Quality {
    // Compare the actual shaped lines, including any automatic hyphens.
    // Tracking varies only on filled intermediate lines.
    pub fn assess<'a>(lines: impl Iterator<Item = &'a Line>, width: f64, text: &str) -> Self {
        let mut q = Self::default();
        let mut previous = None;
        let mut last_tracking = None;
        let mut hyphen = false;
        let mut remaining = text;
        let mut lines = lines.peekable();
        while let Some(line) = lines.next() {
            let fill = (line.width + line.inset) / width;
            let Some((part, rest)) = split_line(remaining, line) else {
                break;
            };
            remaining = rest;
            if lines.peek().is_none() {
                if previous.is_some() {
                    let orphan = isolated(part.trim(), fill);
                    q.penalty += orphan;
                    q.conflict |= orphan > 0.35;
                }
                break;
            }
            let left = part.split_whitespace().next_back().unwrap_or("");
            let right = rest.split_whitespace().next().unwrap_or("");
            if part.ends_with(char::is_whitespace) || rest.starts_with(char::is_whitespace) {
                if together(left, right) {
                    q.penalty += 5.;
                    q.conflict = true;
                }
            } else {
                // The break can be inside the scheme or the host. Inspect
                // both halves together, including the punctuation at the cut.
                let at = text.len() - rest.len();
                if address_or_identifier(&text[at - left.len()..at + right.len()]) {
                    q.penalty += 1.5;
                    q.conflict = true;
                }
            }
            let divided = line.ends_with_hyphen();
            if divided {
                q.penalty += if hyphen { 3. } else { 0.15 };
            }
            q.conflict |= hyphen && divided || fill < 0.78;
            q.penalty += body(fill, previous, line.inset / width);
            if let Some(old) = last_tracking {
                let change: f64 = f64::from(line.tracking) - old;
                q.penalty += 0.002 * (change.abs() - 4.).max(0.).powi(2);
            }
            last_tracking = Some(f64::from(line.tracking));
            previous = Some(fill);
            hyphen = divided;
        }
        q
    }
}

#[cfg(target_os = "macos")]
fn split_line<'a>(s: &'a str, line: &Line) -> Option<(&'a str, &'a str)> {
    let mut units = line.utf16_len;
    for (i, ch) in s.char_indices() {
        if units == 0 {
            return s.split_at_checked(i);
        }
        units = units.checked_sub(ch.len_utf16())?;
    }
    (units == 0).then_some((s, ""))
}
#[cfg(windows)]
fn split_line<'a>(s: &'a str, line: &Line) -> Option<(&'a str, &'a str)> {
    s.split_at_checked(line.logical_text.len())
}

// Widths of a whole shaped paragraph at legal word boundaries. The final
// native remeasurement can veto e.g. a change of kerning at a line end.
struct Word<'a> {
    start: f64,
    end: f64,
    offset: usize,
    text: &'a str,
    tied: bool,
}

// Native shaping can introduce additional breaks (e.g. hyphenation).
// New breaks only at a Unicode line opportunity after a space, and
// never between parts of a single displayed character across styled runs.
fn boundaries(text: &str) -> impl Iterator<Item = usize> + '_ {
    let mut clusters = text.grapheme_indices(true).map(|(i, _)| i).peekable();
    unicode_linebreak::linebreaks(text).filter_map(move |(i, _)| {
        if i == text.len() {
            return Some(i);
        }
        if !text[..i].ends_with(' ') {
            return None;
        }
        while clusters.peek().is_some_and(|n| *n < i) {
            clusters.next();
        }
        (clusters.peek() == Some(&i)).then_some(i)
    })
}

fn simple_direction(text: &str) -> bool {
    use unicode_bidi::BidiClass::*;
    text.chars().all(|c| {
        !c.is_control()
            && !matches!(c, '\u{2028}' | '\u{2029}')
            && !matches!(
                unicode_bidi::bidi_class(c),
                R | AL | AN | RLE | LRE | RLO | LRO | PDF | RLI | LRI | FSI | PDI | B | S
            )
    })
}

fn words<'a>(text: &'a str, line: &Line) -> Option<Vec<Word<'a>>> {
    #[cfg(target_os = "macos")]
    let mut offset = {
        let offsets = core_text::word_offsets(line);
        let mut bytes = 0;
        let mut units = 0;
        move |at| {
            units += text[bytes..at].encode_utf16().count();
            bytes = at;
            offsets(units)
        }
    };
    #[cfg(windows)]
    let mut offset = {
        let mut base = 0;
        let mut glyphs = line
            .runs
            .iter()
            .flat_map(move |run| {
                let start = base;
                base += run.text.len();
                run.glyphs
                    .iter()
                    .map(move |g| (start + g.bytes.start, g.advance))
            })
            .peekable();
        let mut x = 0.;
        move |at| {
            while glyphs.peek().is_some_and(|g| g.0 < at) {
                x += glyphs.next().unwrap().1;
            }
            x
        }
    };
    let mut words = Vec::new();
    let mut start = 0;
    for end in boundaries(text) {
        let token = text[start..end].trim_end_matches(' ');
        if !token.is_empty() {
            let left = offset(start);
            let right = offset(start + token.len());
            if right < left || words.len() >= 512 {
                return None;
            }
            words.push(Word {
                start: left,
                end: right,
                offset: start,
                text: token,
                tied: false,
            });
            start = end;
        }
    }
    for i in 1..words.len() {
        words[i - 1].tied = together(words[i - 1].text, words[i].text);
    }
    Some(words)
}

#[derive(Clone, Copy)]
struct State {
    cost: f64,
    fill: f64,
    start: usize,
}

// A layered shortest path. At a given (line number, word boundary) retain
// the lowest cost prefix, approximating the neighbour term with its last
// fill. No time-dependent pruning: typing history must not affect output.
fn solve(words: &[Word<'_>], width: f64, indent: f64, count: usize) -> Option<Vec<usize>> {
    if words.len() < count {
        return None;
    }
    let size = words.len() + 1;
    let mut states = vec![
        State {
            cost: f64::INFINITY,
            fill: 0.,
            start: 0
        };
        size * (count + 1)
    ];
    states[0].cost = 0.;
    for row in 0..count {
        let last = row + 1 == count;
        for start in row..=words.len() - (count - row) {
            let prefix = states[row * size + start];
            if !prefix.cost.is_finite() {
                continue;
            }
            let inset = if row == 0 { indent } else { 0. };
            let first = if last { words.len() - 1 } else { start };
            for end in first..=words.len() - (count - row) {
                let line = words[end].end - words[start].start + inset;
                if line > width + 0.01 {
                    break;
                }
                let fill = line / width;
                if !last && fill < 0.60 {
                    continue;
                }
                let cost = prefix.cost
                    + if last {
                        tail(fill)
                            + if start == end {
                                isolated(words[end].text, fill)
                            } else {
                                0.
                            }
                    } else {
                        body(fill, (row > 0).then_some(prefix.fill), inset / width)
                            + if words[end].tied { 5. } else { 0. }
                    };
                let node = &mut states[(row + 1) * size + end + 1];
                if cost < node.cost {
                    *node = State { cost, fill, start };
                }
            }
        }
    }
    let mut end = words.len();
    let mut cuts = Vec::new();
    for row in (1..=count).rev() {
        let node = states[row * size + end];
        if !node.cost.is_finite() {
            return None;
        }
        end = node.start;
        if end > 0 {
            cuts.push(words[end].offset);
        }
    }
    cuts.reverse();
    Some(cuts)
}

#[derive(Clone)]
pub(super) struct Variant {
    pub measure: fine::Measure,
    pub width: f64,
    lines: Rc<[Line]>,
    original: usize,
    origin: usize,
    filled: Option<Rc<OnceCell<Filled>>>,
}

// Spacing is applied only after the break pattern wins. Neither the score
// nor opening measurements should ever read the expanded lines.
struct Filled {
    tracking: i16,
    fill: fine::LineFill,
    lines: Option<Box<[Line]>>,
}

impl Variant {
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn for_measurement(&self, width: f64) -> Option<&[Line]> {
        (self.width == width).then_some(&self.lines)
    }

    pub fn enable_fill_reuse(&mut self) {
        self.filled = Some(Rc::default());
    }

    pub fn at_origin(&self, origin: usize) -> Self {
        Self {
            origin,
            ..self.clone()
        }
    }

    pub fn filled_line_count(&self) -> usize {
        self.filled
            .as_ref()
            .and_then(|slot| slot.get())
            .and_then(|saved| saved.lines.as_ref())
            .map_or(0, |lines| lines.len())
    }

    // Keep the original source offsets until placement. Rejected proposals
    // need only their measure, even if an edit moved the entire paragraph.
    pub fn place(&self, setter: &mut Typesetter, request: Request<'_>) -> (Vec<Line>, bool) {
        let (mut lines, expanded) = self.spaced_lines(setter, request);
        if self.origin != self.original {
            for line in &mut lines {
                line.source = line.source.map(|n| n - self.original + self.origin);
            }
        }
        (lines, expanded)
    }

    fn spaced_lines(&self, setter: &mut Typesetter, request: Request<'_>) -> (Vec<Line>, bool) {
        let Some(fill) = request.fill else {
            return (self.lines.to_vec(), false);
        };
        if let Some(saved) = self.filled.as_ref().and_then(|slot| slot.get())
            && saved.tracking == request.base
            && saved.fill == fill
        {
            let lines = saved.lines.as_deref().unwrap_or(&self.lines);
            return (lines.to_vec(), saved.lines.is_some());
        }

        // fill_lines preserves the anchors of its input. Save before rebasing
        // even if the first actual placement occurs in a later revision.
        let mut lines = self.lines.to_vec();
        let expanded = setter.fill_lines(request.spans, &mut lines, request.base, self.width, fill);
        if let Some(slot) = &self.filled
            && slot.get().is_none()
            && let Some(cache) = &setter.line_cache
            && (!expanded || cache.borrow_mut().reserve_variant(lines.len()))
        {
            slot.get_or_init(|| Filled {
                tracking: request.base,
                fill,
                lines: expanded.then(|| lines.clone().into_boxed_slice()),
            });
        }
        (lines, expanded)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Request<'a> {
    pub spans: &'a [Span],
    pub face: Face,
    pub size: f64,
    pub width: f64,
    pub indent: f64,
    pub base: i16,
    pub fill: Option<fine::LineFill>,
}

impl Request<'_> {
    pub fn optimize(self, setter: &mut Typesetter, count: usize) -> Option<Variant> {
        let Self {
            spans,
            face,
            size,
            width,
            indent,
            base,
            ..
        } = self;
        let text = text_of(spans);
        // Only introduce ordinary space boundaries in left-to-right prose.
        // A single-token external link can move intact. Keep multiword
        // labels native: splitting their run would truncate the PDF name.
        if !simple_direction(&text)
            || spans.iter().any(|s| {
                s.book_target.is_some()
                    || s.link.as_deref().is_some_and(|link| {
                        !external_link(link) || s.text.contains(char::is_whitespace)
                    })
            })
        {
            return None;
        }
        let full = setter.layout_lines(spans, face, size, None, letter_spacing(base, size));
        if full.len() != 1 {
            return None;
        }
        let words = words(&text, &full[0])?;
        let cuts = solve(&words, width, indent, count)?;
        let mut start = 0usize;
        let mut lines = Vec::with_capacity(count);
        for end in cuts.into_iter().chain([text.len()]) {
            let mut slice = Vec::new();
            let mut offset = 0;
            for span in spans {
                let a = start.saturating_sub(offset);
                let b = (end - offset).min(span.text.len());
                if a < b {
                    let source = span.source.as_ref().map(|s| {
                        let units = span.text.chars().count();
                        let at = |i| s.start + span.text[..i].chars().count() * s.len() / units;
                        at(a)..at(b)
                    });
                    slice.push(Span {
                        text: span.text[a..b].to_owned(),
                        source,
                        ..span.clone()
                    });
                }
                offset += span.text.len();
                if offset >= end {
                    break;
                }
            }
            let inset = if start == 0 { indent } else { 0. };
            let mut trial = setter.shape_prose(&slice, face, size, width, inset, base);
            if trial.len() != 1 || trial[0].width + inset > width + 0.01 {
                return None;
            }
            lines.push(trial.pop().unwrap());
            start = end;
        }
        let origin = spans
            .first()?
            .source
            .as_ref()
            .map_or(0, |range| range.start);
        Some(Variant {
            measure: fine::Measure::new(&lines, width, spans),
            width,
            lines: lines.into(),
            original: origin,
            origin,
            filled: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn word_edges_match_individual_core_text_queries() {
        let mut t = Typesetter::for_language(Some("nb"));
        for style in crate::document::DocumentStyle::ALL {
            t.style = Style::for_document(Some(style));
            let face = t.style.body.regular();
            for sample in [
                "  Luft   mellom ord.  ",
                "office fi fl Åse e\u{301}tt steg 👩‍🔬 i 10 kg.",
                "船 の 記録 हिन्दी प्रार्थना 2027",
                "et\u{a0}par ord \u{301}og et sværtlangtsammensattord",
            ] {
                let spans = [
                    plain(sample),
                    Span {
                        bold: true,
                        text: " Fet".into(),
                        ..Default::default()
                    },
                    Span {
                        italic: true,
                        text: " kursiv".into(),
                        ..Default::default()
                    },
                ];
                let text = text_of(&spans);
                assert!(simple_direction(&text));
                for tracking in [-8, 0, 12] {
                    let full =
                        t.layout_lines(&spans, face, 11., None, letter_spacing(tracking, 11.));
                    let line = &full[0];
                    for word in words(&text, line).unwrap() {
                        for (byte, actual) in [
                            (word.offset, word.start),
                            (word.offset + word.text.len(), word.end),
                        ] {
                            let index = text[..byte].encode_utf16().count() as isize;
                            let expected = unsafe {
                                CTLineGetOffsetForStringIndex(
                                    line.native.0,
                                    index,
                                    std::ptr::null_mut(),
                                )
                            };
                            assert_eq!(actual, expected, "{text:?} at {byte}, tracking {tracking}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn language_pairs_distinguish_quantities_and_near_matches() {
        for pair in [
            ("10", "kg,"),
            ("25", "%"),
            ("§", "3"),
            ("kl.", "14.30"),
            ("−3,5", "°C."),
            ("20", "km/t"),
        ] {
            assert!(together(pair.0, pair.1));
        }
        for pair in [
            ("med", "kg"),
            ("kl.", "tid"),
            ("10", "kaker"),
            ("§", "tre"),
            ("vekt10", "kg"),
        ] {
            assert!(!together(pair.0, pair.1));
        }
    }

    #[test]
    fn legal_space_edges_and_fallbacks() {
        let s = "Blå 👩‍🔬 e\u{301}tt\u{a0}steg";
        assert_eq!(boundaries(s).collect::<Vec<_>>(), [5, 17, s.len()]);
        assert!(!boundaries("A \u{301}B").any(|i| i == 2));
        assert!(!boundaries("Før !").any(|i| i == 5));
        for s in [
            "A\tB",
            "A\nB",
            "at القاهرة",
            "A\u{1e900}",
            "B\u{2067}C",
            "a\u{2028}b",
        ] {
            assert!(!simple_direction(s));
        }
    }

    #[test]
    fn technical_tokens_use_surrounding_spaces_for_dynamic_breaks() {
        for token in [
            "https://example.org/path?a=b",
            "www.example.org",
            "example.org/path",
            "person@example.org",
            "annual_average_velocity",
        ] {
            assert!(address_or_identifier(token));
            let text = format!("Left {token} right");
            assert_eq!(
                boundaries(&text).collect::<Vec<_>>(),
                [5, 6 + token.len(), text.len()]
            );
        }
        for token in ["and/or", "km/t", "v1.2"] {
            assert!(!address_or_identifier(token));
        }
    }

    #[test]
    fn short_indented_openings_and_single_words_have_gradual_costs() {
        // Two four-line arrangements with the same final line. The first
        // fills are measured to the right edge, including the indentation.
        let score = |first, second, indent| {
            body(first, None, indent)
                + body(second, Some(first), 0.)
                + body(0.933, Some(second), 0.)
        };
        let early = |indent| score(0.783, 0.918, indent);
        let late = |indent| score(0.928, 0.772, indent);
        assert!(early(0.) < late(0.));
        assert!(early(0.03) > late(0.03));
        assert!(early(0.01) > early(0.));
        let cost = |word| isolated(word, 0.13);
        assert_eq!(cost("blåbæret"), cost("bla\u{30a}bæret"));
        assert!(cost("blåbæret") > cost("blåbæret."));
        assert!(cost("blåbæret.") > cost("måleperiode."));
        assert!(cost("måleperiode.") > 0.35);
        assert_eq!(cost("to ord"), 0.);
        assert_eq!(isolated("måleperiode.", 0.3), 0.);
    }

    #[test]
    fn external_links_move_intact_and_keep_their_pdf_name_and_destination() {
        const URL: &str = "https://example.org/source";
        let short = "https://eksempel.no/kontakt";
        let long = format!("{short}/{}", "rapport/".repeat(25));
        for label in [short, &long] {
            let prefix = "Kontrolløren målte trykket i det siste røret langs sjøveggen og noterte";
            let rest = "som del av denne kontrollen. I forrige uke fikk vi et noe annet svar fra prøvene som lå i hyllen.";
            let source = format!("{prefix} [{label}]({URL}) {rest}");
            let doc = Document::from_markdown(&source);
            let blocks = crate::markdown::parse_shared(&doc.text, None);
            let paper = Paper::compose(&doc, &blocks, "", None, None);
            assert_eq!(paper.page_count(), 1);
            let mut hits = 0;
            for mark in &paper.pages[0].0 {
                let Mark::Text {
                    x, baseline, line, ..
                } = mark
                else {
                    continue;
                };
                for d in line.decorations.iter().filter(|d| d.link.is_some()) {
                    hits += 1;
                    assert_eq!(d.label(), label);
                    assert!(matches!(
                        paper.preview_link(0, x + (d.left + d.right) / 2., *baseline),
                        Some(PreviewLink::External { url, .. }) if url == URL
                    ));
                }
            }
            if label == short {
                assert_eq!(hits, 1);
            } else {
                assert!(hits > 1);
            }
            let bytes = paper.pdf().unwrap();
            let pdf = lopdf::Document::load_mem(&bytes).unwrap();
            let links = pdf
                .objects
                .values()
                .filter_map(|o| o.as_dict().ok())
                .filter(|d| {
                    d.get(b"Subtype").and_then(lopdf::Object::as_name).ok() == Some(b"Link")
                });
            let mut annotations = 0;
            for link in links {
                annotations += 1;
                let action = link.get_deref(b"A", &pdf).unwrap().as_dict().unwrap();
                assert_eq!(
                    action.get_deref(b"URI", &pdf).unwrap().as_str().unwrap(),
                    URL.as_bytes()
                );
                assert_eq!(
                    lopdf::decode_text_string(link.get(b"Contents").unwrap()).unwrap(),
                    label
                );
            }
            assert_eq!(annotations, hits);
            #[cfg(target_os = "macos")]
            {
                let text = crate::native::pdf_page_text(&bytes, 0);
                let visible = |s: &str| s.split_whitespace().collect::<String>().replace('‐', "");
                assert!(
                    visible(&text).contains(&visible(&format!("{prefix} {label} {rest}"))),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn shortest_path_can_change_a_previous_line_and_respect_a_pair() {
        // 4 + 4 + 1 words would leave a single word. A coupled pair
        // straddles the first greedy break. Each word is 2 and space is 1.
        let words: Vec<_> = (0..9)
            .map(|i| Word {
                start: (3 * i) as f64,
                end: (3 * i + 2) as f64,
                offset: 3 * i,
                text: "ab",
                tied: i == 3,
            })
            .collect();
        let cuts = solve(&words, 11., 0., 3).unwrap();
        assert_eq!(cuts[0], 9);
        assert!(cuts[1] <= 21);
        assert!(solve(&words, 11., 0., 2).is_none());
    }

    #[test]
    fn dynamic_lines_retain_mixed_text_and_anchors_when_reused() {
        let mut t = Typesetter::default();
        let cache = Rc::new(std::cell::RefCell::new(prose::LineCache::default()));
        t.line_cache = Some(cache);
        let text = "Når vinden snur, legger båtene til ved den andre brygga. ".repeat(5);
        let make = |origin| {
            let mut offset = origin;
            text.split_inclusive("til ")
                .enumerate()
                .map(|(i, s)| {
                    let start = offset;
                    offset += s.chars().count();
                    Span {
                        text: s.into(),
                        italic: i % 2 == 1,
                        source: Some(start..offset),
                        ..Default::default()
                    }
                })
                .collect::<Vec<_>>()
        };
        let mut render = |origin| {
            let spans = make(origin);
            let req = Request {
                spans: &spans,
                face: t.style.body.regular(),
                size: 11.,
                width: 453.,
                indent: 0.,
                base: 0,
                fill: None,
            };
            let original = t.prose_lines(req.spans, req.face, req.size, req.width, 0., 0);
            let v = t
                .with_trials(req, |trials| trials.variant(original.len()))
                .unwrap();
            let mut rest = text.as_str();
            let mut positions = Vec::new();
            for line in &v.place(&mut t, req).0 {
                let at = text.chars().count() - rest.chars().count();
                assert_eq!(line.source, Some(at + origin));
                positions.push(at);
                let (part, next) = split_line(rest, line).unwrap();
                assert!(part.ends_with(' '));
                rest = next;
            }
            assert!(rest.is_empty());
            positions
        };
        let positions = render(10);
        assert_eq!(positions, render(500));
        assert_eq!(positions, render(0));
    }
}
