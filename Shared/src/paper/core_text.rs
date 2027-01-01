use super::*;
use core_foundation::attributed_string::CFAttributedStringCreateWithSubstring;

// Core Text's line breaking cost grows with the size of the attributed
// string. Move the window at a real line break, never at an arbitrary
// character in the document. All offsets here are UTF-16 code units.
const WINDOW_UNITS: isize = 1024;
const LOOKAHEAD_UNITS: isize = 64;

// The line breaker queries both edges of every word on a single unwrapped
// left-to-right line. Collect the leading carets in one Core Text traversal.
// A missing edge (including the end of the string) uses the direct query.
pub(super) fn word_offsets(line: &Line) -> impl Fn(usize) -> f64 + '_ {
    use std::cell::Cell;
    let offsets = vec![Cell::new(f64::NAN); line.utf16_len];
    {
        let record = block2::StackBlock::new(|x: f64, index: isize, leading: u8, _: *mut u8| {
            if leading != 0
                && let Some(offset) = offsets.get(index as usize)
            {
                offset.set(x);
            }
        });
        // Core Text calls the block synchronously. Its C bool parameters
        // occupy one byte on macOS. The stop flag is left untouched.
        unsafe { CTLineEnumerateCaretOffsets(line.native.0, &record) };
    }
    move |index| {
        offsets
            .get(index)
            .map(Cell::get)
            .filter(|x| x.is_finite())
            .unwrap_or_else(|| unsafe {
                CTLineGetOffsetForStringIndex(line.native.0, index as isize, std::ptr::null_mut())
            })
    }
}

struct TextWindow {
    start: isize,
    end: isize,
    typesetter: TextObject,
}

impl TextWindow {
    fn new(string: &CFMutableAttributedString, start: isize, size: isize) -> Self {
        let length = string.char_len();
        let content = unsafe { CFAttributedStringGetString(string.as_CFTypeRef()) };
        let mut end = (start + size).min(length);
        if end < length {
            let last = unsafe { CFStringGetRangeOfComposedCharactersAtIndex(content, end - 1) };
            end = last.location + last.length;
        }
        let create = |full: Native| {
            if start == 0 && end == length {
                return TextObject::new(unsafe { CTTypesetterCreateWithAttributedString(full) });
            }
            let range = CFRange {
                location: start,
                length: end - start,
            };
            let slice = TextObject::new(unsafe {
                CFAttributedStringCreateWithSubstring(null(), full.cast(), range).cast()
            });
            TextObject::new(unsafe { CTTypesetterCreateWithAttributedString(slice.0) })
        };
        Self {
            start,
            end,
            typesetter: create(string.as_CFTypeRef()),
        }
    }

    fn suggest(&self, start: isize, width: f64) -> isize {
        let local = start - self.start;
        let suggested = unsafe { CTTypesetterSuggestLineBreak(self.typesetter.0, local, width) };
        if suggested > 0 {
            suggested
        } else {
            unsafe { CTTypesetterSuggestClusterBreak(self.typesetter.0, local, width) }
        }
    }
}

impl Typesetter {
    // All tracking trials use the same untracked hyphen. The language
    // belongs to the typesetter, and the glyph has no source position.
    fn hyphen(&mut self, face: Face, size: f64) -> Option<Rc<Line>> {
        if let Some((digits, line)) = &self.hyphen
            && *digits == self.digits
            && line.base_face == face
            && line.base_size == size
        {
            return Some(Rc::clone(line));
        }
        let line = Rc::new(self.unwrapped("‐", face, size)?);
        self.hyphen = Some((self.digits, Rc::clone(&line)));
        Some(line)
    }

    fn font(&mut self, face: Face, size: f64) -> &CFType {
        let digits = if face == Face::Mono {
            Digits::Natural
        } else {
            self.digits
        };
        self.fonts
            .entry((face, (size * 100.0).round() as u32, digits))
            .or_insert_with(|| {
                let name = self.font_names.entry(face).or_insert_with(|| {
                    let names = face.font_names();
                    names
                        .iter()
                        .copied()
                        .find(|name| {
                            let expected = CFString::new(name);
                            unsafe {
                                let font = TextObject::new(CTFontCreateWithName(
                                    expected.as_concrete_TypeRef(),
                                    12.0,
                                    null(),
                                ));
                                let actual = CFString::wrap_under_create_rule(
                                    CTFontCopyPostScriptName(font.0),
                                );
                                actual == expected
                            }
                        })
                        .unwrap_or(names[2])
                });
                let name = CFString::new(name);
                unsafe {
                    let font = CFType::wrap_under_create_rule(CTFontCreateWithName(
                        name.as_concrete_TypeRef(),
                        size,
                        null(),
                    ));
                    if digits == Digits::Natural {
                        return font;
                    }

                    // Core Text's number-spacing feature uses the SFNT selector values.
                    let descriptor = TextObject::new(CTFontCopyFontDescriptor(font.as_CFTypeRef()));
                    let feature = CFNumber::from(6_i32);
                    let selector = CFNumber::from(i32::from(digits == Digits::Proportional));
                    let variant = TextObject::new(CTFontDescriptorCreateCopyWithFeature(
                        descriptor.0,
                        feature.as_CFTypeRef(),
                        selector.as_CFTypeRef(),
                    ));
                    CFType::wrap_under_create_rule(CTFontCreateWithFontDescriptor(
                        variant.0,
                        size,
                        null(),
                    ))
                }
            })
    }

    pub(super) fn layout(
        &mut self,
        spans: &[Span],
        face: Face,
        size: f64,
        LineLayout {
            wrap_width,
            tracking,
            hyphenate,
            display_math,
            code,
            first_indent,
        }: LineLayout,
    ) -> Vec<Line> {
        let mut string = CFMutableAttributedString::new();
        let mut runs = Vec::new();
        let mut source_runs = Vec::new();
        let mut formulas = Vec::new();
        let mut unbreakable = Vec::new();
        let can_hyphenate = hyphenate && self.hyphenation_locale.is_some() && wrap_width.is_some();
        for span in spans {
            let attachment = span.math.as_ref().and_then(|math| {
                let font_face = face.with_emphasis(span.bold, span.italic);
                let graphic = self.formula_graphic(&span.text, math, font_face, size, display_math);
                let width = if string.char_len() == 0 {
                    wrap_width.map(|width| width - first_indent)
                } else {
                    wrap_width
                };
                let scale = graphic.scale(width, self.formula_height);
                graphic
                    .run_delegate(scale)
                    .map(|delegate| (graphic, scale, delegate))
            });
            let display = if attachment.is_some() {
                "\u{fffc}"
            } else {
                &span.text
            };
            let text = CFString::new(display);
            if text.char_len() == 0 {
                continue;
            }
            let start = string.char_len();
            string.replace_str(
                &text,
                CFRange {
                    location: start,
                    length: 0,
                },
            );
            let range = CFRange {
                location: start,
                length: text.char_len(),
            };
            let font_face = if span.code {
                Face::Mono
            } else {
                face.with_emphasis(span.bold, span.italic)
            };
            let size = if span.code && face != Face::Mono {
                size * self.style.code.inline_scale
            } else {
                size
            };
            // Insertion inherits the previous run's attributes. Start each span clean
            // so links, scripts and formula delegates stop at their source boundaries.
            if start > 0 {
                unsafe {
                    CFAttributedStringSetAttributes(
                        string.as_concrete_TypeRef(),
                        range,
                        self.empty_attributes.as_concrete_TypeRef(),
                        1,
                    );
                }
            }
            unsafe {
                let font_size = if span.script == 0 { size } else { size * 0.72 };
                string.set_attribute(range, kCTFontAttributeName, self.font(font_face, font_size));
                if let Some(language) = &self.language {
                    string.set_attribute(range, kCTLanguageAttributeName, language);
                }
                string.set_attribute(
                    range,
                    kCTForegroundColorFromContextAttributeName,
                    &CFBoolean::true_value(),
                );
                if let Some((graphic, scale, delegate)) = attachment {
                    string.set_attribute(range, formula::kCTRunDelegateAttributeName, &delegate);
                    formulas.push((start, graphic, scale));
                }
                let mut previous_byte = 0;
                let mut previous_unit = 0;
                for (bytes, token) in &span.tokens {
                    let location = previous_unit
                        + span.text[previous_byte..bytes.start].encode_utf16().count();
                    let length = span.text[bytes.clone()].encode_utf16().count();
                    previous_byte = bytes.end;
                    previous_unit = location + length;
                    let range = CFRange {
                        location: start + location as isize,
                        length: length as isize,
                    };
                    if let Some(rgb) = self.style.code.token_color(*token) {
                        set_text_color(&mut string, range, rgb.map(|v| f64::from(v) / 255.0));
                    }
                }
                if let Some(tracking) = tracking
                    && !span.code
                    && span.math.is_none()
                    && span.footnote.is_none()
                {
                    string.set_attribute(range, kCTKernAttributeName, &CFNumber::from(tracking));
                }
                if span.script != 0 {
                    string.set_attribute(
                        range,
                        kCTBaselineOffsetAttributeName,
                        &CFNumber::from(size * if span.script > 0 { 0.32 } else { -0.17 }),
                    );
                }
                if span.underline || span.link.is_some() {
                    string.set_attribute(
                        range,
                        kCTUnderlineStyleAttributeName,
                        &CFNumber::from(1_i32),
                    );
                }
            }
            if span.strike || span.highlight || span.underline || span.link.is_some() {
                runs.push((start, start + text.char_len(), span));
            }
            if can_hyphenate && (span.code || span.link.is_some() || span.math.is_some()) {
                unbreakable.push(start..start + text.char_len());
            }
            if let Some(source) = &span.source {
                // Markdown anchors are scalar offsets. Record only the extra
                // UTF-16 units, avoiding a scan from run start on every line.
                let mut pairs = Vec::new();
                if text.char_len() as usize != display.len() {
                    for (index, ch) in display.chars().enumerate() {
                        if ch.len_utf16() == 2 {
                            pairs.push(index + pairs.len());
                        }
                    }
                }
                source_runs.push((start..start + text.char_len(), source, pairs));
            }
        }

        let length = string.char_len();
        if length == 0 {
            return Vec::new();
        }
        // The typesetter retains the attributed string and each line retains its runs.
        let content = unsafe { CFAttributedStringGetString(string.as_CFTypeRef()) };
        let window_at = |start, size| TextWindow::new(&string, start, size);
        let mut window = window_at(
            0,
            if wrap_width.is_some() && length > 8 * WINDOW_UNITS {
                WINDOW_UNITS
            } else {
                length
            },
        );
        let hyphen = can_hyphenate.then(|| self.hyphen(face, size)).flatten();
        let mut lines = Vec::new();
        let mut start = 0;
        let mut source_runs = source_runs.into_iter().peekable();
        let mut first_run = 0;
        let mut formula_runs = formulas.into_iter().peekable();
        let mut logical_start = 0;
        let mut continuation = 0.0;
        while start < length {
            let inset = if code {
                let new_line = start == 0
                    || matches!(
                        unsafe { CFStringGetCharacterAtIndex(content, start - 1) },
                        0x0a | 0x0d
                    );
                if new_line {
                    logical_start = start;
                    let indent = (start..length)
                        .map(|at| unsafe { CFStringGetCharacterAtIndex(content, at) })
                        .take_while(|character| matches!(character, 0x20 | 0x09))
                        .take(40)
                        .map(|character| if character == 0x09 { 4 } else { 1 })
                        .sum::<usize>();
                    continuation =
                        ((indent + 2) as f64 * size * 0.60).min(wrap_width.unwrap() * 0.26);
                }
                if start == logical_start {
                    0.0
                } else {
                    continuation
                }
            } else if start == 0 {
                first_indent
            } else {
                0.0
            };
            let mut proposed = wrap_width.map_or(length - start, |width| {
                let width = (width - inset).max(1.0);
                loop {
                    let count = window.suggest(start, width);
                    // Retry with more context if a very wide line, trailing
                    // whitespace or a cluster reaches the artificial boundary.
                    if window.end == length || start + count + LOOKAHEAD_UNITS < window.end {
                        break count;
                    }
                    window = window_at(start, WINDOW_UNITS.max((window.end - start) * 2));
                }
            });
            let typesetter = &window.typesetter;
            let local = start - window.start;
            if code && proposed > 0 && start + proposed < length {
                proposed = code_wrap_boundary(content, start, start + proposed) - start;
            }
            let break_at = wrap_width.zip(hyphen.as_ref()).and_then(|(width, hyphen)| {
                if proposed <= 0 || start + proposed >= length {
                    return None;
                }
                let limit = unsafe {
                    CTTypesetterSuggestClusterBreak(
                        typesetter.0,
                        local,
                        (width - inset - hyphen.width).max(1.0),
                    )
                };
                if limit < 5 || limit + 2 < proposed {
                    return None;
                }
                let limit = (start + limit + 1).min(length - 1);
                let at = hyphenation_point(
                    content,
                    start,
                    start + proposed,
                    limit,
                    length,
                    self.hyphenation_locale.as_ref()?,
                )?;
                let first = unbreakable.partition_point(|range| range.end <= at);
                unbreakable
                    .get(first)
                    .is_none_or(|range| range.start > at)
                    .then_some(at)
            });
            let mut count = if let Some(end) = break_at {
                end - start
            } else if proposed > 0 {
                proposed.min(length - start)
            } else {
                unsafe { CFStringGetRangeOfComposedCharactersAtIndex(content, start) }
                    .length
                    .max(1)
            };
            let create = |length| {
                TextObject::new(unsafe {
                    CTTypesetterCreateLine(
                        typesetter.0,
                        CFRange {
                            location: local,
                            length,
                        },
                    )
                })
            };
            let mut native = create(count);
            let (mut ascent, mut descent) = (0.0, 0.0);
            let mut measure = |line: &TextObject| unsafe {
                let width = CTLineGetTypographicBounds(
                    line.0,
                    &mut ascent,
                    &mut descent,
                    std::ptr::null_mut(),
                );
                if wrap_width.is_some() {
                    width - CTLineGetTrailingWhitespaceWidth(line.0)
                } else {
                    width
                }
            };
            let mut line_width = measure(&native);
            if break_at.is_none()
                && let Some(width) = wrap_width
                && line_width > (width - inset).max(1.0) + 0.25
            {
                let fit = unsafe {
                    CTTypesetterSuggestClusterBreak(typesetter.0, local, (width - inset).max(1.0))
                };
                if fit > 0 && fit < count {
                    count = if code && start + fit < length {
                        code_wrap_boundary(content, start, start + fit) - start
                    } else {
                        fit
                    };
                    native = create(count);
                    line_width = measure(&native);
                }
            }
            let end = start + count;
            while runs.get(first_run).is_some_and(|(_, end, _)| *end <= start) {
                first_run += 1;
            }
            let decorations = runs[first_run..]
                .iter()
                .take_while(|(a, _, _)| *a < end)
                .map(|(a, b, span)| {
                    let a = unsafe {
                        CTLineGetOffsetForStringIndex(
                            native.0,
                            (*a).max(start) - window.start,
                            std::ptr::null_mut(),
                        )
                    };
                    let b = unsafe {
                        CTLineGetOffsetForStringIndex(
                            native.0,
                            (*b).min(end) - window.start,
                            std::ptr::null_mut(),
                        )
                    };
                    Decoration {
                        left: a.min(b),
                        right: a.max(b),
                        strike: span.strike,
                        underline: span.underline || span.link.is_some(),
                        highlight: span.highlight,
                        footnote: span.footnote,
                        link: span.link.clone(),
                        link_label: span
                            .link
                            .as_ref()
                            .map(|_| span.text.chars().take(1024).collect()),
                        book_target: span.book_target,
                        title: span.title.clone(),
                    }
                })
                .collect();
            while source_runs
                .peek()
                .is_some_and(|(rendered, _, _)| rendered.end <= start)
            {
                source_runs.next();
            }
            let source = source_runs
                .peek()
                .filter(|(rendered, _, _)| rendered.start < end)
                .map(|(rendered, source, pairs)| {
                    // Interpolate within a run when Markdown and Core Text measure it differently.
                    let offset = start.saturating_sub(rendered.start).max(0) as usize;
                    let chars = offset - pairs.partition_point(|&at| at < offset);
                    source.start + chars * source.len() / (rendered.len() - pairs.len())
                });
            let mut formulas = Vec::new();
            while formula_runs
                .peek()
                .is_some_and(|(position, _, _)| *position < end)
            {
                let (position, graphic, scale) = formula_runs.next().unwrap();
                let position = position - window.start;
                let left = unsafe {
                    CTLineGetOffsetForStringIndex(native.0, position, std::ptr::null_mut())
                };
                let right = unsafe {
                    CTLineGetOffsetForStringIndex(native.0, position + 1, std::ptr::null_mut())
                };
                formulas.push(formula::Placement {
                    position,
                    x: left.min(right),
                    scale,
                    graphic,
                });
            }
            let hyphen = break_at.and(hyphen.clone());
            let width = line_width + hyphen.as_ref().map_or(0.0, |line| line.width);
            // Core Text indices refer to UTF-16, including attachment markers.
            // Keep a replacement for mixed formula lines as well. Quartz loses
            // the parent's text when a Formula tag is nested inside a paragraph.
            let logical_text = (crate::mcp::capture_text() || !formulas.is_empty()).then(|| {
                let mut units: Vec<u16> = (start..start + count)
                    .map(|at| unsafe { CFStringGetCharacterAtIndex(content, at) })
                    .collect();
                for formula in formulas.iter().rev() {
                    let offset = (formula.position - local) as usize;
                    units.splice(
                        offset..offset + 1,
                        formula.graphic.actual_text.encode_utf16(),
                    );
                }
                String::from_utf16_lossy(&units).into_boxed_str()
            });
            lines.push(Line {
                tracking: (tracking.unwrap_or_default() * 1000. / size).round() as i16,
                tag: Default::default(),
                base_face: face,
                base_size: size,
                logical_text,
                utf16_len: count as usize,
                native,
                width,
                inset,
                ascent,
                descent,
                decorations,
                formulas,
                hyphen,
                source,
            });
            start += count;
        }
        lines
    }
}

#[test]
fn automatic_hyphens_reuse_only_matching_font_settings() {
    let mut setter = Typesetter::for_language(Some("en"));
    let face = setter.style.body.regular();
    let original = setter.hyphen(face, 11.).unwrap();
    assert!(Rc::ptr_eq(&original, &setter.hyphen(face, 11.).unwrap()));
    for (face, size, digits) in [
        (face, 13., Digits::Natural),
        (Face::Mono, 13., Digits::Natural),
        (face, 11., Digits::Tabular),
    ] {
        setter.digits = digits;
        let line = setter.hyphen(face, size).unwrap();
        assert!(!Rc::ptr_eq(&line, &original));
        assert_eq!(line.width, setter.unwrapped("‐", face, size).unwrap().width);
    }
}

fn set_text_color(string: &mut CFMutableAttributedString, range: CFRange, [r, g, b]: [f64; 3]) {
    let color = CGColor::rgb(r, g, b, 1.0);
    unsafe {
        string.set_attribute(
            range,
            kCTForegroundColorFromContextAttributeName,
            &CFBoolean::false_value(),
        );
        string.set_attribute(range, kCTForegroundColorAttributeName, &color.as_CFType());
    }
}

fn code_wrap_boundary(text: CFStringRef, start: isize, proposed: isize) -> isize {
    let unit = |index| unsafe { CFStringGetCharacterAtIndex(text, index) };
    let identifier = |ch| {
        matches!(ch, 0xd800..=0xdfff | 0x0300..=0x036f)
            || char::from_u32(u32::from(ch)).is_some_and(|ch| ch == '_' || ch.is_alphanumeric())
    };
    if !identifier(unit(proposed - 1)) || !identifier(unit(proposed)) {
        return proposed;
    }
    let mut at = proposed;
    while at > start && identifier(unit(at - 1)) {
        at -= 1;
    }
    if at > start && (start..at).any(|i| !matches!(unit(i), 0x09 | 0x20)) {
        at
    } else {
        // A single token can exceed even a full page. Let Core Text retain its grapheme boundary.
        proposed
    }
}

fn hyphenation_point(
    text: CFStringRef,
    start: isize,
    natural: isize,
    limit: isize,
    length: isize,
    locale: &CFType,
) -> Option<isize> {
    // Only hyphenate alphabetic words. This excludes dates, numerals and technical identifiers.
    let alphabetic = |position| {
        char::from_u32(u32::from(unsafe {
            CFStringGetCharacterAtIndex(text, position)
        }))
        .is_some_and(|character| character.is_alphabetic())
    };
    let mut word_start = limit;
    while word_start > start && alphabetic(word_start - 1) {
        word_start -= 1;
    }
    // A continuation of a long unbroken word cannot be hyphenated.
    // Avoid scanning its entire remaining suffix again on every line.
    if word_start == start && start > 0 && alphabetic(start - 1) {
        return None;
    }
    let mut word_end = limit;
    while word_end < length && alphabetic(word_end) {
        word_end += 1;
    }
    let technical = |position| {
        let value = unsafe { CFStringGetCharacterAtIndex(text, position) };
        matches!(value, 0x30..=0x39 | 0x5f | 0x40 | 0x2f)
    };
    if word_end - word_start < 9
        || limit - word_start < 4
        || word_end - limit < 3
        || word_start > 0 && technical(word_start - 1)
        || word_end < length && technical(word_end)
    {
        return None;
    }
    let at = unsafe {
        CFStringGetHyphenationLocationBeforeIndex(
            text,
            limit,
            CFRange {
                location: word_start,
                length: word_end - word_start,
            },
            0,
            locale.as_CFTypeRef(),
            std::ptr::null_mut(),
        )
    };
    (at >= word_start + 4 && at <= word_end - 3 && at >= natural + 3).then_some(at)
}
