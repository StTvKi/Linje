//! A single measured layout drives preview and searchable PDF.
#[cfg(target_os = "macos")]
mod bindings;
mod flow;
mod graphics;
mod svg;
pub(crate) use graphics::ImageFormat;
mod photos;
#[cfg(target_os = "macos")]
mod quartz;
use crate::markdown::{self, Paragraph};
use crate::source::*;
#[cfg(target_os = "macos")]
use bindings::*;
#[cfg(target_os = "macos")]
use core_foundation::{
    attributed_string::CFMutableAttributedString,
    base::{CFRange, CFRelease, CFType, TCFType},
    boolean::CFBoolean,
    data::CFData,
    dictionary::{CFDictionary, CFDictionaryRef},
    string::{CFString, CFStringRef},
};
#[cfg(target_os = "macos")]
use core_graphics::{
    color_space::CGColorSpace,
    context::CGContext,
    geometry::{CGPoint, CGRect, CGSize},
};
#[cfg(target_os = "macos")]
use foreign_types::ForeignType;
use std::collections::HashMap;
#[cfg(target_os = "macos")]
use std::{ffi::c_void, ptr::null};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use ark_desktop::paper::PrintLine as TextObject;
use unicode_segmentation::UnicodeSegmentation;
#[cfg(windows)]
use windows::Typesetter;

#[derive(Clone)]
struct Line {
    #[cfg(target_os = "macos")]
    paragraph: usize,
    native: std::rc::Rc<TextObject>,
    width: f64,
    height: f64,
    baseline: f64,
    gap: f64,
    tag: ark_desktop::pdf::TextTag,
    bookmark: Option<std::rc::Rc<str>>,
    keep_next: bool,
    x: f64,
    y: f64,
}

#[cfg(target_os = "macos")]
#[derive(Default)]
struct Typesetter {
    fonts: HashMap<(&'static str, u64), CFType>,
}

#[cfg(target_os = "macos")]
impl Typesetter {
    fn shape(&mut self, p: &Paragraph, frame: &Frame, lines: &mut Vec<Line>) -> Result<(), String> {
        let (size, leading, gap) = markdown::metrics(frame.sizes, p.heading, p.list);
        let width = frame.column_width();
        let mut string = CFMutableAttributedString::new();
        for run in &p.runs {
            let (family, bold, italic, font_size) = run.style.resolve(frame, p.heading, size);
            let face = family.face(bold, italic);
            let font = match self.fonts.entry((face, font_size.to_bits())) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let name = CFString::new(face);
                    let font = unsafe {
                        CFType::wrap_under_create_rule(CTFontCreateWithName(
                            name.as_concrete_TypeRef(),
                            font_size,
                            null(),
                        ))
                    };
                    // Core Text can substitute another family if the user has
                    // deactivated this face since we read the font catalog.
                    let actual = unsafe {
                        CFString::wrap_under_create_rule(CTFontCopyPostScriptName(
                            font.as_CFTypeRef(),
                        ))
                    };
                    if actual != name {
                        return Err(ark_desktop::tr_format!(
                            "Font '{}' is unavailable. Activate it or choose another font.",
                            "Skriften «{}» er utilgjengelig. Aktiver den eller velg en annen.",
                            family.name
                        ));
                    }
                    entry.insert(font)
                }
            };
            let text = CFString::new(&run.text);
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
            unsafe {
                string.set_attribute(range, kCTFontAttributeName, &*font);
                string.set_attribute(
                    range,
                    kCTForegroundColorFromContextAttributeName,
                    &CFBoolean::true_value(),
                );
            }
        }
        if string.char_len() == 0 {
            return Ok(());
        }
        let typesetter = TextObject::new(unsafe {
            CTTypesetterCreateWithAttributedString(string.as_CFTypeRef())
        });
        // Core Text ranges count UTF-16 units. Segment the whole paragraph
        // so a style boundary cannot split an accent or a joined emoji.
        let vertical = frame
            .vertical
            .then(|| p.runs.iter().map(|r| r.text.as_str()).collect::<String>());
        let mut letters = vertical.as_deref().map(|text| text.graphemes(true));
        let paragraph_start = lines.len();
        let mut start = 0;
        while start < string.char_len() {
            let length = if let Some(letters) = &mut letters {
                letters
                    .next()
                    .ok_or(ark_desktop::locale::pick(
                        "Incomplete vertical text.",
                        "Ufullstendig loddrett tekst.",
                    ))?
                    .encode_utf16()
                    .count() as isize
            } else {
                let n = unsafe { CTTypesetterSuggestLineBreak(typesetter.0, start, width) };
                if n == 0 {
                    unsafe { CTTypesetterSuggestClusterBreak(typesetter.0, start, width) }
                } else {
                    n
                }
            };
            if length <= 0 {
                return Err(ark_desktop::locale::pick(
                    "A character is too wide. Widen the column or reduce font.",
                    "Et tegn er for bredt. Gjør spalten bredere eller reduser skriftstørrelsen.",
                )
                .into());
            }
            let native = TextObject::new(unsafe {
                CTTypesetterCreateLine(
                    typesetter.0,
                    CFRange {
                        location: start,
                        length,
                    },
                )
            });
            let (mut ascent, mut descent) = (0., 0.);
            let advance = unsafe {
                CTLineGetTypographicBounds(
                    native.0,
                    &mut ascent,
                    &mut descent,
                    std::ptr::null_mut(),
                ) - CTLineGetTrailingWhitespaceWidth(native.0)
            };
            if advance > width + 0.01 {
                return Err(ark_desktop::locale::pick(
                    "Text is too wide. Widen the column or reduce font.",
                    "Teksten er for bred. Gjør spalten bredere eller reduser skriftstørrelsen.",
                )
                .into());
            }
            let spacing = if frame.vertical { size * 1.12 } else { leading };
            let height = spacing.max(ascent + descent);
            lines.push(Line {
                paragraph: 0,
                native: std::rc::Rc::new(native),
                width: advance,
                height,
                baseline: (height + ascent - descent) * 0.5,
                gap: if start == 0 { gap } else { 0. },
                tag: ark_desktop::pdf::TextTag::new(p.heading, start != 0)
                    .with_list_depth(p.list_depth),
                bookmark: None,
                keep_next: p.heading != 0,
                x: 0.,
                y: 0.,
            });
            start += length;
        }
        // Avoid leaving only the first or last line of a long paragraph
        // on the other side of a column break.
        let count = lines.len() - paragraph_start;
        if count >= 4 {
            lines[paragraph_start].keep_next = true;
            lines[paragraph_start + count - 2].keep_next = true;
        }
        Ok(())
    }
}

// Greedy packing is monotone in the available height. Keep headings with
// a following line where possible, even while balancing short columns.
fn pack(lines: &[Line], limit: f64, count: usize, keep: bool) -> Vec<(usize, f64)> {
    let mut result = Vec::with_capacity(count);
    let mut i = 0;
    for _ in 0..count {
        let start = i;
        let mut used = 0.;
        while i < lines.len() {
            let mut end = used;
            let mut next = i;
            loop {
                let line = &lines[next];
                if next != start {
                    end += line.gap
                }
                end += line.height;
                next += 1;
                if !keep || !line.keep_next || next == lines.len() || end > limit + 0.0001 {
                    break;
                }
            }
            if end > limit + 0.0001 {
                break;
            }
            used = end;
            i = next;
        }
        result.push((i, used));
        if i == lines.len() {
            break;
        }
    }
    result
}

fn minimum_height(lines: &[Line], columns: usize, keep: bool, mut hi: f64) -> f64 {
    let mut lo = 0.;
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        let trial = pack(lines, mid, columns, keep);
        if trial.last().is_some_and(|c| c.0 == lines.len()) {
            hi = mid
        } else {
            lo = mid
        }
    }
    hi
}

fn place(frame: &mut Frame, lines: &mut Vec<Line>, sheet: Page) -> Result<(), String> {
    if frame.line_style.is_some() {
        return Ok(());
    }
    let inset = frame.insets();
    let vertical = inset.top + inset.bottom;
    let available = frame.rect.h - vertical;
    let count = lines.len();
    let fits = |cols: &[(usize, f64)]| cols.last().is_some_and(|c| c.0 == count);
    let keep = fits(&pack(lines, available, frame.columns, true));
    let mut cols = pack(lines, available, frame.columns, keep);
    if frame.columns > 1 && fits(&cols) {
        let balanced = minimum_height(lines, frame.columns, keep, available);
        cols = pack(lines, balanced, frame.columns, keep);
    }
    let max = cols.iter().map(|c| c.1).fold(0., f64::max);
    // Only an omitted or automatic height follows changes in the story.
    // Reserve a line for an empty frame so it remains clickable.
    let available = if frame.auto_height && frame.flexible_story() && fits(&cols) {
        let used = if lines.is_empty() {
            if frame.image.reserve > 0. {
                0.
            } else {
                (frame.sizes.body * 1.49).min(available)
            }
        } else {
            max
        };
        frame.rect.h = used + vertical;
        used
    } else {
        available
    };
    let mut first = 0;
    for (column, (end, _)) in cols.into_iter().enumerate() {
        let mut y = frame.rect.y + inset.top + (available - max) * frame.valign;
        let x = frame.rect.x + inset.left + (frame.column_width() + frame.gap) * column as f64;
        for (j, line) in lines[first..end].iter_mut().enumerate() {
            if j != 0 {
                y += line.gap
            }
            line.x = x + (frame.column_width() - line.width) * frame.align;
            line.y = y + line.baseline;
            y += line.height;
        }
        first = end;
    }
    if first < lines.len() {
        let hidden = lines.len() - first;
        let max_height = sheet.height - frame.rect.y - vertical;
        let hint = if !frame.flexible_story() {
            ark_desktop::locale::pick(
                "Shorten the label, enlarge the shape or use an unrotated rectangle.",
                "Forkort teksten, gjør figuren større eller bruk et rektangel uten rotasjon.",
            )
            .to_owned()
        } else if fits(&pack(lines, max_height, frame.columns, false)) {
            let needed = minimum_height(lines, frame.columns, false, max_height);
            let mm = ((needed + vertical) / MM * 10.).ceil() / 10.;
            ark_desktop::tr_format!(
                "Needs {mm} mm height at this width.",
                "Trenger {mm} mm høyde med denne bredden."
            )
        } else {
            ark_desktop::locale::pick(
                "Widen the box, shorten the text or reduce font.",
                "Gjør boksen bredere, forkort teksten eller reduser skriftstørrelsen.",
            )
            .to_string()
        };
        lines.truncate(first);
        return Err(ark_desktop::tr_format!(
            "Overflow · {hidden} hidden {}. {hint}",
            "For lite plass · {hidden} {} skjult. {hint}",
            if hidden == 1 {
                ark_desktop::locale::pick("line", "linje")
            } else {
                ark_desktop::locale::pick("lines", "linjer")
            }
        ));
    }
    Ok(())
}

pub struct Block {
    photo: Option<photos::Photo>,
    pub page: usize,
    pub group_line: usize,
    pub group_rect: Rect,
    pub hidden_lines: usize,
    pub frame: Frame,
    lines: Vec<Line>,
}
impl Block {
    // A box with visible text keeps its text tag on the Form invocation.
    // The PDF finalizer tags the image itself inside the Form.
    fn layer_image(&self) -> Option<&str> {
        self.photo.as_ref()?;
        self.frame.image.alt.as_deref()
    }

    // A transparency group has one page-level tag. Only retain a list item
    // or heading when the whole group belongs to the same paragraph.
    fn group_tag(&self) -> Option<ark_desktop::pdf::TextTag> {
        let (first, rest) = self.lines.split_first()?;
        Some(
            if rest
                .iter()
                .all(|line| line.tag.continued && line.tag.role == first.tag.role)
            {
                first.tag
            } else {
                Default::default()
            },
        )
    }

    pub fn text_metrics(&self) -> (usize, f64, f64) {
        let mut top = f64::INFINITY;
        let mut bottom = f64::NEG_INFINITY;
        let mut widest = 0_f64;
        for line in &self.lines {
            let y = line.y - line.baseline;
            top = top.min(y);
            bottom = bottom.max(y + line.height);
            widest = widest.max(line.width);
        }
        (self.lines.len(), (bottom - top).max(0.), widest)
    }
}

pub struct Measurement {
    pub lines: usize,
    pub width: f64,
    pub height: f64,
    pub fits: bool,
}

/// Measure a replacement story before placement can truncate overflow.
pub fn measure(frame: &Frame, text: &str, constrained: bool) -> Result<Measurement, String> {
    let inset = frame.insets();
    if frame.line_style.is_some() || frame.column_width() < 1. {
        return Err(ark_desktop::locale::pick(
            "Choose a text frame with a usable column width.",
            "Velg en tekstramme med plass til spaltene.",
        )
        .into());
    }
    let mut lines = Vec::new();
    let mut typesetter = Typesetter::default();
    for p in markdown::paragraphs(text, &mut markdown::Markup::default()) {
        typesetter.shape(&p, frame, &mut lines)?;
    }
    let width = lines.iter().map(|l| l.width).fold(0., f64::max);
    let available = frame.rect.h - inset.top - inset.bottom;
    let fits = |keep| {
        pack(&lines, available, frame.columns, keep)
            .last()
            .is_some_and(|v| v.0 == lines.len())
    };
    let keep = !constrained || fits(true);
    let total = lines
        .iter()
        .enumerate()
        .map(|(i, l)| l.height + if i == 0 { 0. } else { l.gap })
        .sum();
    let height = if frame.columns == 1 {
        total
    } else {
        let limit = minimum_height(&lines, frame.columns, keep, total);
        pack(&lines, limit, frame.columns, keep)
            .into_iter()
            .map(|c| c.1)
            .fold(0., f64::max)
    };
    Ok(Measurement {
        lines: lines.len(),
        width,
        height,
        fits: !constrained || (available > 0. && (keep || fits(false))),
    })
}

#[derive(Default)]
pub struct Paper {
    metadata: ark_desktop::pdf::Metadata,
    pub pending: Option<usize>,
    pub sheet: Page,
    pub words: usize,
    pub source_words: usize,
    pub boxes: usize,
    images: photos::Images,
    pub markup: HashMap<usize, std::rc::Rc<markdown::Markup>>,
    pub pages: usize,
    pub blocks: Vec<Block>,
    pub issues: Vec<Issue>,
}
// All members have their final widths and measured heights. Anchor them
// once, then reserve any vertical overhang without moving their anchors.
fn place_layers(blocks: &mut [Block], rect: &mut Rect, auto: bool, issues: &mut Vec<Issue>) {
    let height = if auto {
        blocks.iter().map(|b| b.frame.rect.h).fold(0., f64::max)
    } else {
        rect.h
    };
    let offset = |f: &Frame| {
        let layer = f.layer.unwrap();
        (height - f.rect.h) * layer.vertical + layer.dy
    };
    let mut top = 0_f64;
    let mut bottom = height;
    for block in blocks.iter() {
        let y = offset(&block.frame);
        let end = y + block.frame.rect.h;
        if auto {
            top = top.min(y);
            bottom = bottom.max(end);
        } else if y < -0.001 || end > height + 0.001 {
            issues.push(Issue {
                line: block.frame.line,
                message: ark_desktop::locale::pick(
                    "Layer extends outside the fixed group. Check height or offset.",
                    "Laget går utenfor gruppen. Sjekk høyde eller forskyvning.",
                )
                .into(),
            });
        }
    }
    if bottom - top > rect.h + 0.001 {
        issues.push(Issue {
            line: blocks[0].group_line,
            message: ark_desktop::locale::pick(
                "Layers exceed the available height. Reduce the offset or height, or use flow.",
                "Lagene er for høye. Reduser forskyvning eller høyde, eller bruk flow.",
            )
            .into(),
        });
    }
    rect.h = bottom - top;
    for block in blocks {
        let dy = offset(&block.frame) - top;
        block.frame.rect.y += dy;
        for line in &mut block.lines {
            line.y += dy;
        }
    }
}

impl Paper {
    pub fn has_images(&self) -> bool {
        self.blocks.iter().any(|b| b.frame.image.file.is_some())
    }
    fn bookmarks(&self) -> Vec<ark_desktop::paper::Bookmark> {
        let mut result = Vec::new();
        for block in &self.blocks {
            let frame = &block.frame;
            for line in &block.lines {
                let (Some(title), ark_desktop::pdf::TextRole::Heading(level)) =
                    (&line.bookmark, line.tag.role)
                else {
                    continue;
                };
                // A rotated label's untransformed line can fall outside the
                // visible text. Reveal the whole box in that case.
                let (x, y) = if frame.rotation != 0. || frame.text_rotation != 0. {
                    (frame.rect.x, frame.rect.y)
                } else {
                    (line.x, line.y - line.baseline)
                };
                result.push(ark_desktop::paper::Bookmark {
                    title: title.to_string(),
                    level: usize::from(level),
                    page: block.page,
                    x,
                    y,
                });
            }
        }
        result
    }

    pub fn pdf(&self, title: &str) -> std::io::Result<Vec<u8>> {
        self.pdf_with(title, ark_desktop::pdf::Profile::Standard)
    }
    pub fn pdf_with(
        &self,
        title: &str,
        profile: ark_desktop::pdf::Profile,
    ) -> std::io::Result<Vec<u8>> {
        Ok(self.prepare_pdf(title, profile)?.bytes)
    }

    pub fn prepare_pdf(
        &self,
        title: &str,
        profile: ark_desktop::pdf::Profile,
    ) -> std::io::Result<ark_desktop::pdf::Output> {
        self.metadata.finish(
            self.render_pdf(title)?,
            profile,
            ark_desktop::native::Product::Folio,
            title,
            self.pages,
            (self.sheet.width, self.sheet.height),
        )
    }
    pub fn layout(src: &str) -> Self {
        Self::layout_at(src, None, None)
    }
    pub fn layout_at(
        src: &str,
        document: Option<&std::path::Path>,
        previous: Option<&Self>,
    ) -> Self {
        Self::editing(src, document, previous, None)
    }

    pub fn editing(
        src: &str,
        document: Option<&std::path::Path>,
        previous: Option<&Self>,
        pending: Option<usize>,
    ) -> Self {
        // Reuse only complete, error-free stories. Repack all retained
        // lines, including every continuation, for the new page geometry.
        let mut reusable = HashMap::new();
        if let Some(previous) = previous.filter(|p| p.issues.is_empty()) {
            for story in previous
                .blocks
                .chunk_by(|a, b| a.frame.line == b.frame.line)
            {
                let line = story[0].frame.line;
                reusable.insert(line, (story, &previous.markup[&line]));
            }
        }
        let mut images = photos::Images::default();
        let mut markup = HashMap::new();
        let (mut words, mut boxes) = (0, 0);
        let (items, mut issues, flow, sheet, metadata) = crate::source::document(src, pending);
        let mut page = 0;
        let mut blocks = Vec::new();
        let mut occupied: Vec<(usize, Rect)> = Vec::new();
        let mut typesetter = Typesetter::default();
        let mut bottom: Option<f64> = None;
        for item in items {
            let automatic = item.flow().filter(|_| flow);
            let split = automatic.is_some() && matches!(item, Item::Box(_));
            let Group {
                line,
                mut rect,
                auto_height,
                frames,
            } = match item.resolve(if automatic.is_some() { None } else { bottom }, sheet) {
                Ok(group) => group,
                Err(issue) => {
                    issues.push(issue);
                    continue;
                }
            };
            let start = blocks.len();
            let mut fragmented = false;
            for mut frame in frames {
                boxes += 1;
                let photo = match images.prepare(previous.map(|p| &p.images), document, &mut frame)
                {
                    Ok(photo) => photo,
                    Err(issue) => {
                        issues.push(issue);
                        None
                    }
                };
                let mut lines = Vec::new();
                let shaped = if let Some((story, marks)) =
                    reusable.remove(&frame.line).filter(|(story, _)| {
                        let old = &story[0].frame;
                        old.text == frame.text
                            && old.vertical == frame.vertical
                            && old.sizes == frame.sizes
                            && old.body.name == frame.body.name
                            && old.headings.name == frame.headings.name
                            && old.column_width() == frame.column_width()
                    }) {
                    words += marks.words;
                    markup.insert(frame.line, marks.clone());
                    lines.extend(story.iter().flat_map(|block| block.lines.iter().cloned()));
                    Ok(())
                } else {
                    let mut marks = markdown::Markup::default();
                    let paragraphs = markdown::paragraphs(&frame.text, &mut marks);
                    words += marks.words;
                    markup.insert(frame.line, std::rc::Rc::new(marks));
                    paragraphs.iter().enumerate().try_for_each(|(_index, p)| {
                        let start = lines.len();
                        typesetter.shape(p, &frame, &mut lines)?;
                        // SVG reconstructs the styled text ranges only on export. Keep
                        // the index when a paragraph continues in another column or page.
                        #[cfg(target_os = "macos")]
                        for line in &mut lines[start..] {
                            line.paragraph = _index;
                        }
                        // Keep the complete visible title with the first line. Both
                        // travel with the story when columns or pages are repacked.
                        if p.heading != 0
                            && let Some(first) = lines.get_mut(start)
                        {
                            let title = p.runs.iter().map(|r| r.text.as_str()).collect::<String>();
                            if !title.trim().is_empty() {
                                first.bookmark = Some(title.trim().into());
                            }
                        }
                        Ok(())
                    })
                };
                if split
                    && auto_height
                    && frame.flexible_story()
                    && photo.is_none()
                    && shaped.is_ok()
                    && !lines.is_empty()
                {
                    fragmented = true;
                    let (margin, space) = automatic.unwrap();
                    let first = bottom.map_or(margin, |b| margin.max(b + space));
                    let fragments = flow::fragments(frame, lines, first, page, sheet, &mut issues);
                    if let Some(last) = fragments.last() {
                        if last.page != page {
                            occupied.clear();
                            bottom = None;
                        }
                        page = last.page;
                        rect = last.frame.rect;
                    }
                    blocks.extend(fragments);
                    continue;
                }
                let measured = lines.len();
                let placement = place(&mut frame, &mut lines, sheet);
                if let Err(message) = shaped.and(placement) {
                    issues.push(Issue {
                        line: frame.line,
                        message,
                    });
                }
                let hidden_lines = measured - lines.len();
                blocks.push(Block {
                    photo,
                    page,
                    frame,
                    lines,
                    group_line: line,
                    group_rect: rect,
                    hidden_lines,
                });
            }
            if blocks.len() == start {
                continue;
            }
            if blocks[start].frame.layer.is_some() {
                place_layers(&mut blocks[start..], &mut rect, auto_height, &mut issues);
            } else if auto_height && !fragmented {
                let members = &mut blocks[start..];
                rect.h = members.iter().map(|b| b.frame.rect.h).fold(0., f64::max);
                // Widths are final before shaping. Extra height only changes
                // the background and the vertical origin of measured text.
                for block in members.iter_mut().filter(|b| b.frame.auto_height) {
                    let extra = rect.h - block.frame.rect.h;
                    let offset = if block.frame.flexible_story() {
                        block.frame.rect.h = rect.h;
                        let offset = extra * block.frame.valign;
                        if let Some(photo) = &mut block.photo {
                            photo.offset += offset;
                        }
                        offset
                    } else {
                        // Center a shorter shape without stretching its silhouette.
                        block.frame.rect.y += extra * 0.5;
                        extra * 0.5
                    };
                    for text in &mut block.lines {
                        text.y += offset;
                    }
                }
            }
            if let Some((margin, space)) = automatic
                && !fragmented
            {
                let mut y = bottom.map_or(margin, |b| margin.max(b + space));
                if rect.h > sheet.height - 2. * margin + 0.001 {
                    issues.push(Issue {
                        line,
                        message:
                            ark_desktop::locale::pick("This group exceeds a full page. Reduce the height or split the group.", "Gruppen er høyere enn en hel side. Reduser høyden eller del opp gruppen.")
                                .into(),
                    });
                } else if bottom.is_some() && y + rect.h > sheet.height - margin + 0.001 {
                    page += 1;
                    y = margin;
                    occupied.clear();
                    bottom = None;
                }
                for block in &mut blocks[start..] {
                    block.page = page;
                    block.frame.rect.y += y - rect.y;
                    for text in &mut block.lines {
                        text.y += y - rect.y;
                    }
                }
                rect.y = y;
            }
            if let Some((other, _)) = occupied.iter().find(|(_, prior)| prior.overlaps(rect)) {
                issues.push(Issue {
                    line,
                    message: ark_desktop::tr_format!(
                        "Overlaps content on line {other}. Move or resize one of them.",
                        "Overlapper innhold på linje {other}. Endre plassering eller størrelse."
                    ),
                });
            }
            // The cell spans the final row, even when the shape is shorter
            // or the whole row moved to the next page.
            for block in &mut blocks[start..] {
                if !fragmented {
                    block.group_rect = rect;
                }
                if let Some((cell, _)) = &mut block.frame.cell_background {
                    cell.y = rect.y;
                    cell.h = rect.h;
                }
            }
            occupied.push((line, rect));
            bottom = Some(bottom.unwrap_or_default().max(rect.y + rect.h));
        }
        issues.sort_by_key(|issue| issue.line);
        Self {
            metadata,
            pending,
            blocks,
            issues,
            pages: page + 1,
            sheet,
            words,
            source_words: src.unicode_words().count(),
            boxes,
            images,
            markup,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tagged_pdf_compacts_gaps_without_restyling_columns_and_translucent_boxes() {
        let source = "Defaults\n  mode: flow\nBox\n  columns: 2\n\n# Main heading\n\nText\n\n### Smaller heading\n\nBody.\n\nBox\n  opacity: 75%\n\n## Overlay";
        let paper = Paper::layout(source);
        assert!(paper.issues.is_empty(), "{:?}", paper.issues);
        let tags: Vec<_> = paper
            .blocks
            .iter()
            .flat_map(|b| &b.lines)
            .filter(|l| !l.tag.continued)
            .map(|l| l.tag.role)
            .collect();
        use ark_desktop::pdf::TextRole::*;
        assert_eq!(
            tags,
            [Heading(1), Paragraph, Heading(3), Paragraph, Heading(2)]
        );
        let bytes = paper.pdf("Order").unwrap();
        let details = ark_desktop::pdf::inspect(&bytes).unwrap();
        assert_eq!(details["tagged"], true);
        assert_eq!(
            details["headings"]["by_level"],
            serde_json::json!([1, 2, 0, 0, 0, 0])
        );
        let first = Paper::layout("Box\n  opacity: 65%\n\n#### Start\n\nBox\n\n###### Child");
        let details = ark_desktop::pdf::inspect(&first.pdf("Standalone").unwrap()).unwrap();
        assert_eq!(
            details["headings"]["by_level"],
            serde_json::json!([1, 1, 0, 0, 0, 0])
        );
    }

    #[test]
    fn preview_words_follow_paragraphs_across_formatting_and_cached_edits() {
        let src =
            "Box\n  font: 12.5\n\n# Ocean **life**\n\n1. Sea**weed**\n2. [Deep sea](ocean)\n\n---";
        let original = Paper::layout(src);
        assert_eq!((original.words, original.source_words), (5, 12));
        for edited in [
            src.replace("12.5", "14"),
            src.replace("12.5", "12.5\n  fill: mint"),
        ] {
            let cached = Paper::layout_at(&edited, None, Some(&original));
            let fresh = Paper::layout(&edited);
            assert!(cached.issues.is_empty(), "{:?}", cached.issues);
            assert_eq!(cached.words, 5);
            assert_eq!(
                cached.source_words,
                if edited.contains("mint") { 14 } else { 12 }
            );
            assert_eq!(
                (cached.words, cached.source_words),
                (fresh.words, fresh.source_words)
            );
        }
    }

    #[test]
    fn radius_rounds_only_the_background_and_uses_the_final_box_size() {
        let src = "Defaults\n  margin: 10\n  fill: navy\n  radius: 6\n  height: 30\nRow\n  radius: 100\nBox\nText\nBox\n  radius: 0\nText\nEnd Row\nBox\nText";
        let p = Paper::layout(src);
        assert!(p.issues.is_empty(), "{:?}", p.issues);
        let [a, b, c] = p.blocks.as_slice() else {
            panic!()
        };
        assert_eq!(a.frame.corner_radius(), 15. * MM);
        assert_eq!(b.frame.corner_radius(), 0.);
        assert_eq!(c.frame.corner_radius(), 6. * MM);
        let image = p.preview(840);
        let white = eframe::egui::Color32::WHITE;
        assert_eq!(image[(42, 42)], white);
        assert_ne!(image[(110, 42)], white);
        assert_ne!(image[((b.frame.rect.x / MM * 4.) as usize + 2, 42)], white);
        assert!(p.pdf("Rounded").is_ok());
        let auto = Paper::layout("Box\n  radius: 80\n  fill: navy\nText");
        let frame = &auto.blocks[0].frame;
        assert_eq!(frame.corner_radius(), frame.rect.h / 2.);
        assert_eq!(
            frame.rect.h,
            Paper::layout("Box\n  fill: navy\nText").blocks[0]
                .frame
                .rect
                .h
        );
    }

    #[test]
    fn font_roles_inherit_independently_and_change_shaping() {
        let p = Paper::layout(
            "Defaults\n  body: Georgia\n  headings: Baskerville\nRow\n  body: Arial\nBox\n# First\nText\nBox\n  headings: auto\n  body: Times New Roman\n# Next\nText\nEnd Row\nBox\n# Title\nText",
        );
        assert!(p.issues.is_empty());
        let roles: Vec<_> = p
            .blocks
            .iter()
            .map(|b| (b.frame.body.name, b.frame.headings.name))
            .collect();
        assert_eq!(
            roles,
            [
                ("Arial", "Baskerville"),
                ("Times New Roman", "Times New Roman"),
                ("Georgia", "Baskerville")
            ]
        );
        let a = Paper::layout("Box\n# Heading\nSample");
        let b = Paper::layout("Box\n  headings: Palatino\n# Heading\nSample");
        let c = Paper::layout("Box\n  body: Menlo\n# Heading\nSample");
        assert_ne!(a.blocks[0].lines[0].width, b.blocks[0].lines[0].width);
        assert_eq!(a.blocks[0].lines[1].width, b.blocks[0].lines[1].width);
        assert_ne!(a.blocks[0].lines[1].width, c.blocks[0].lines[1].width);
        assert_eq!(c.blocks[0].frame.headings.name, "Menlo");
    }

    #[test]
    fn font_and_radius_errors_stop_export_on_the_correct_line() {
        for prop in ["radius: -1", "radius: more", "body: nope", "headings: 14"] {
            let page = Paper::layout(&format!("Box\n  {prop}\nTest"));
            assert_eq!(page.issues[0].line, 2);
            assert!(page.pdf("Invalid").is_err());
        }
    }

    #[test]
    fn every_family_and_style_is_searchable_and_studio_fits() {
        for font in fonts::LEGACY {
            let p = Paper::layout(&format!(
                "Box\n  body: {}\n# Hello\nÆrlig **Bold** *Italic* ***Both***",
                font.name
            ));
            let bytes = p.pdf("Font sample").unwrap();
            let text = crate::native::pdfkit::pdf_page_text(&bytes, 0);
            for word in ["Hello", "Ærlig", "Bold", "Italic", "Both"] {
                assert!(text.contains(word), "{text}");
            }
        }
        let p = Paper::layout(include_str!("../tests/fixtures/Studio.layout"));
        let bytes = p.pdf("Binder").unwrap();
        assert!(crate::native::pdfkit::pdf_page_text(&bytes, 0).contains("coast"));
    }

    #[test]
    fn tour_title_fits_one_line_with_the_windows_font_substitutions() {
        let windows = crate::EXAMPLE
            .replace("Baskerville", "Georgia")
            .replace("Avenir Next", "Arial");
        for source in [crate::EXAMPLE, &windows] {
            let page = Paper::layout(source);
            assert!(page.issues.is_empty(), "{:?}", page.issues);
            assert_eq!(page.pages, 1);
            let title = &page.blocks[0];
            assert!(title.frame.text.contains("# Linje Layout"));
            assert_eq!(title.lines.len(), 1, "{}", title.frame.headings.name);
        }
    }

    #[test]
    fn tour_flows_without_coordinates_or_fixed_box_sizes() {
        for (kind, line) in crate::source::lines(crate::EXAMPLE) {
            if kind == Kind::Property {
                let (key, value) = line.split_once(':').unwrap();
                let key = key.trim().to_ascii_lowercase();
                assert!(
                    !matches!(key.as_str(), "at" | "x" | "y" | "size" | "height")
                        && (key != "width" || value.trim().ends_with('%')),
                    "Keep placement automatic in the tour: {line}"
                );
                if key == "widths" {
                    assert!(
                        !value.to_ascii_lowercase().contains("mm"),
                        "Use shares for the tour rows"
                    );
                }
            }
        }
        let page = Paper::layout(crate::EXAMPLE);
        assert!(page.issues.is_empty(), "{:?}", page.issues);
        assert!(page.blocks.len() > 1);
        assert!(page.blocks.iter().all(|b| b.frame.auto_height));
        let bytes = page.pdf("Tour").unwrap();
        let text = crate::native::pdfkit::pdf_page_text(&bytes, 0);
        assert!(text.to_lowercase().contains("linje layout"));
        assert!(
            page.preview(600)
                .pixels()
                .iter()
                .any(|p| *p != eframe::egui::Color32::WHITE)
        );
    }

    #[test]
    fn tour_invitation_title_moves_the_date_and_stays_on_one_page() {
        let original = Paper::layout(crate::EXAMPLE);
        let edited = crate::EXAMPLE.replacen("## Dawn walk", "## Sunrise on the ridge", 1);
        let page = Paper::layout_at(&edited, None, Some(&original));
        let date_y = |p: &Paper| {
            p.blocks
                .iter()
                .find(|b| b.frame.text.contains("Saturday 12 June"))
                .unwrap()
                .frame
                .rect
                .y
        };
        assert!(date_y(&page) > date_y(&original));
        assert_eq!(page.pages, 1);
        let pdf = page.pdf("Invitation").unwrap();
        assert!(crate::native::pdfkit::pdf_page_text(&pdf, 0).contains("Sunrise"));
        assert_eq!(
            page.preview(600).pixels(),
            Paper::layout(&edited).preview(600).pixels()
        );
    }

    #[test]
    fn tour_margin_edit_keeps_the_line_between_margins_on_one_page() {
        let original = Paper::layout(crate::EXAMPLE);
        let edited = crate::EXAMPLE
            .replacen("line style: solid", "line style: solid\n  size: auto, 1", 1)
            .replacen("margin: 16", "margin: 20", 1);
        let page = Paper::layout_at(&edited, None, Some(&original));
        let line = page
            .blocks
            .iter()
            .find(|b| b.frame.line_style.is_some())
            .unwrap()
            .frame
            .rect;
        assert!((line.x / crate::source::MM - 20.).abs() < 1e-6);
        assert!((line.w / crate::source::MM - 170.).abs() < 1e-6);
        assert!((line.h / crate::source::MM - 1.).abs() < 1e-6);
        assert_eq!(page.pages, 1);
        page.pdf("Edited tour").unwrap();
        assert_eq!(
            page.preview(600).pixels(),
            Paper::layout(&edited).preview(600).pixels()
        );
    }

    #[test]
    fn harbour_paints_searchable_text_and_a_colored_page() {
        let paper = Paper::layout(include_str!("../tests/fixtures/Harbour.layout"));
        assert!(paper.issues.is_empty(), "{:?}", paper.issues);
        let pdf = paper.pdf("Harbour").unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let text = crate::native::pdfkit::pdf_page_text(&pdf, 0);
        for word in ["harbour", "crossing", "passengers", "Friday", "DEPARTURE"] {
            assert!(text.contains(word), "{text}");
        }
        assert!(!text.contains("Box at"));
        let legacy = Paper::layout(include_str!("../tests/fixtures/Harbour.md"));
        assert_eq!(
            text,
            crate::native::pdfkit::pdf_page_text(&legacy.pdf("Harbour").unwrap(), 0)
        );
        let image = paper.preview(840);
        assert_eq!(image[(2, 2)], eframe::egui::Color32::WHITE);
        let pixel = image[(75, 120)];
        assert!(pixel.b() > pixel.r() + 30);
    }

    #[test]
    fn overflow_stays_in_the_source_and_blocks_export() {
        let story = "A long sentence with several words. ".repeat(9);
        let source = format!("Box at 8 10 size 52 14\n{story}");
        let page = Paper::layout(&source);
        assert!(page.issues[0].message.contains("Overflow"));
        assert_eq!(page.issues[0].line, 1);
        assert!(page.pdf("draft").is_err());
        assert!(page.blocks[0].frame.text.contains(&story));
        let bigger = Paper::layout(&source.replace("52 14", "82 180"));
        assert!(bigger.issues.is_empty());
        assert_eq!(
            bigger.blocks[0].frame.sizes.body,
            page.blocks[0].frame.sizes.body
        );
    }

    #[test]
    fn columns_are_balanced_and_stay_inside_the_padding() {
        let source = format!(
            "Box at 10 12 size 180 160 columns 3 pad 4 gap 5\n{}",
            "City routes from the waterfront. ".repeat(16)
        );
        let page = Paper::layout(&source);
        assert!(page.issues.is_empty());
        let b = &page.blocks[0];
        let mut counts = [0_u32; 3];
        for line in &b.lines {
            let x =
                (line.x - b.frame.rect.x - b.frame.pad) / (b.frame.column_width() + b.frame.gap);
            counts[x.round() as usize] += 1;
            assert!(line.x + line.width <= b.frame.rect.x + b.frame.rect.w - b.frame.pad + 0.01);
            assert!(line.y < b.frame.rect.y + b.frame.rect.h - b.frame.pad);
        }
        assert!(counts[2] > 0);
        assert!(counts[0].abs_diff(counts[2]) <= 2);
    }

    #[test]
    fn invalid_geometry_fails_without_losing_the_next_box() {
        for header in [
            "0 0 size 250 1",
            "0 0 size 10 3 pad 5",
            "5 5 size 50 50 columns 0",
            "1 1 size 30 30 columns 6 gap 8",
            "NaN 0 size 40 20",
            "1 1 size 30 30 fill nope",
        ] {
            let page = Paper::layout(&format!(
                "Box at {header}\nBad\nBox at 10 10 size 60 38\nGood"
            ));
            assert_eq!(page.issues.len(), 1);
            assert_eq!(page.blocks[0].frame.line, 3);
            assert!(page.pdf("invalid").is_err());
        }
    }

    #[test]
    fn adjacent_boxes_can_touch_but_not_hide_one_another() {
        let s = "Box at 10 12 size 80 30\nA\nBox at 90 12 size 70 30\nB";
        assert!(Paper::layout(s).issues.is_empty());
        assert!(
            Paper::layout(&s.replace("90 12", "89 12"))
                .pdf("collision")
                .is_err()
        );
    }

    #[test]
    fn plain_markdown_reserves_only_the_height_it_uses() {
        let page = Paper::layout(include_str!("../tests/fixtures/Boxes.md"));
        assert!(page.issues.is_empty(), "{:?}", page.issues);
        assert_eq!(page.blocks.len(), 4);
        assert!(page.blocks[0].frame.rect.h < 34. * MM);
        assert_eq!(page.blocks[1].frame.rect.h, 46. * MM);
        assert!(page.pdf("Boxes").is_ok());
    }

    #[test]
    fn avoid_single_lines_at_column_breaks() {
        let text = "Box at 12 12 size 170 160 columns 2\nShort.\n\n".to_owned()
            + &"Longer text. ".repeat(15);
        let page = Paper::layout(&text);
        let block = &page.blocks[0];
        let first = block.lines.iter().take_while(|l| l.x < 90. * MM).count();
        assert!(first >= 3 && block.lines.len() - first >= 2);
    }

    #[test]
    fn unicode_markdown_and_decimal_comma() {
        let page = Paper::layout(
            "Box at 12,5 4 size 178 90 fill 133552 align right valign bottom\n# Ålesund\n**Coast** and *sea*\n\n- Æ Ø Å\n- pier",
        );
        let b = &page.blocks[0];
        assert!((b.frame.rect.x - 12.5 * MM).abs() < 0.001);
        assert_eq!(b.frame.fill, Some(NAVY));
        assert!(b.lines[0].x > 100. && b.lines[0].y > 100.);
        let pdf = page.pdf("Travel").unwrap();
        let text = crate::native::pdfkit::pdf_page_text(&pdf, 0);
        assert!(
            text.contains("Ålesund") && text.contains("Coast") && !text.contains('*'),
            "{text}"
        );
        assert!(
            Paper::layout("# Simple\nPlain Markdown")
                .pdf("Simple")
                .is_ok()
        );
    }

    #[test]
    fn defaults_flow_and_local_overrides_are_independent() {
        let paper = Paper::layout(include_str!("../tests/fixtures/Flow.md"));
        assert!(paper.issues.is_empty(), "{:?}", paper.issues);
        let [a, b, c, d] = paper.blocks.as_slice() else {
            panic!("Expected four boxes")
        };
        assert_eq!(a.frame.fill, Some(NAVY));
        assert_eq!(b.frame.fill, Some([229, 237, 244]));
        assert_eq!(b.frame.sizes.body, 11.);
        assert_eq!(c.frame.columns, 2);
        assert_eq!(d.frame.columns, 1);
        assert_eq!(d.frame.fill, None);
        assert_eq!(d.frame.pad, 0.);
        for block in &paper.blocks {
            assert!((block.frame.rect.x - 20. * MM).abs() < 0.001);
            assert!((block.frame.rect.w - 170. * MM).abs() < 0.001);
        }
        for pair in paper.blocks.windows(2) {
            let r = pair[0].frame.rect;
            assert!((pair[1].frame.rect.y - r.y - r.h - 8. * MM).abs() < 0.001);
        }
        let pdf = paper.pdf("Flow").unwrap();
        let text = crate::native::pdfkit::pdf_page_text(&pdf, 0);
        for key in ["Defaults", "margin:", "Box", "columns:"] {
            assert!(!text.contains(key))
        }
    }

    #[test]
    fn automatic_boxes_follow_measured_content_but_fixed_heights_still_overflow() {
        let source = "Defaults\n  margin: 10\n  height: 12\n  font: 12\n\nBox\n  height: auto\n  margin: 15\n  font: 10\n\nFirst\n\nBox\n\nLast";
        let short = Paper::layout(source);
        let long = Paper::layout(&source.replace("First", &"Word ".repeat(120)));
        assert!(long.issues.is_empty());
        assert!(long.blocks[1].frame.rect.y > short.blocks[1].frame.rect.y);
        assert_eq!(long.blocks[1].frame.rect.x, 10. * MM);
        assert_eq!(long.blocks[1].frame.rect.h, 12. * MM);
        assert_eq!(long.blocks[1].frame.sizes.body, 12.);
        let overflow = Paper::layout(&source.replace("Last", &"Word ".repeat(120)));
        assert!(overflow.pdf("Fixed").is_err());
        assert_eq!(overflow.blocks[1].frame.rect.h, 12. * MM);
    }

    #[test]
    fn pairs_and_legacy_syntax_have_identical_output() {
        let modern = "Box\n  at: 12,5, 20,5\n  size: 178,60\n  fill: navy\n  font: 12,5\n  valign: middle\n\n# Heading\nText";
        let legacy =
            "Box at 12.5 20.5 size 178 60 fill navy font 12.5 valign middle\n# Heading\nText";
        let page = Paper::layout(modern);
        assert!(page.issues.is_empty());
        assert_eq!(
            page.preview(400).pixels(),
            Paper::layout(legacy).preview(400).pixels()
        );
    }

    #[test]
    fn syntax_issues_point_to_property_and_block_pdf() {
        for prop in [
            "at: 16 26",
            "size: 5, 6, 3",
            "font: 0",
            "fill:",
            "bad: navy",
            "pad 8",
        ] {
            let page = Paper::layout(&format!("Defaults\n  margin: 16\n\nBox\n  {prop}\n\nHello"));
            assert_eq!(page.issues[0].line, 5, "{prop}");
            assert!(page.pdf("invalid").is_err());
        }
        let page = Paper::layout("Defaults\n  pad: 3\n\nBox\n\nText\n\nDefaults\n  pad: 8");
        assert_eq!(page.issues[0].line, 8);
    }

    #[test]
    fn fenced_markdown_is_untouched() {
        let page =
            Paper::layout("Box\n  font: 12\n\n```\nDefaults\n  margin: 9\nBox\n  fill: red\n```");
        assert_eq!(page.blocks.len(), 1);
        assert!(page.blocks[0].frame.text.contains("fill: red"));
        assert!(page.issues.is_empty());
    }
}

#[cfg(test)]
mod layers;
#[cfg(test)]
mod rows;

#[cfg(test)]
mod edges;

#[cfg(test)]
mod formats;

#[cfg(test)]
mod shapes;

#[cfg(test)]
mod typography_tests {
    use super::*;

    #[test]
    fn exact_sizes_override_each_level_independently_and_auto_restores_the_scale() {
        let src = "Defaults\n  h1: 28\n  h2: 20\nStyle Lead\n  h1: 32\nRow\n  h1: 26\n  Box Lead\n    h2: 15,5\n    # First\n  Box Lead\n    h1: auto\n    font: 16\n    # Relative\n  Box\n    # Third\nEnd Row\n# Last";
        let p = Paper::layout(src);
        assert!(p.issues.is_empty(), "{:?}", p.issues);
        let sizes: Vec<_> = p.blocks.iter().map(|b| b.frame.sizes).collect();
        assert_eq!(sizes[0].headings[0..2], [Some(32.), Some(15.5)]);
        assert_eq!(sizes[1].headings[0..2], [None, Some(20.)]);
        assert_eq!(sizes[2].headings[0], Some(26.));
        assert_eq!(sizes[3].headings[0], Some(28.));
        assert_eq!(markdown::metrics(sizes[1], 1, false).0, 23. * (16. / 11.));
        assert_eq!(markdown::metrics(sizes[1], 2, false).0, 20.);
        for (i, points) in [11., 23., 15.5, 12., 11., 11., 11.].into_iter().enumerate() {
            assert_eq!(markdown::metrics(TypeSizes::default(), i, false).0, points);
        }
    }

    #[test]
    fn cached_heading_edits_match_fresh_layout_and_leave_body_size_alone() {
        let src = include_str!("../tests/fixtures/Typography.layout");
        let initial = Paper::layout(src);
        let changed = src.replace("h1: 28", "h1: 42");
        let cached = Paper::layout_at(&changed, None, Some(&initial));
        let fresh = Paper::layout(&changed);
        assert!(cached.issues.is_empty());
        assert!(cached.blocks[0].lines[0].height > initial.blocks[0].lines[0].height);
        assert_eq!(
            cached.blocks[0].lines[1].height,
            initial.blocks[0].lines[1].height
        );
        assert_eq!(cached.preview(500).pixels(), fresh.preview(500).pixels());
        let reset = src.replace("h1: 28", "h1: auto");
        let automatic = Paper::layout_at(&reset, None, Some(&cached));
        assert_eq!(
            automatic.preview(500).pixels(),
            Paper::layout(&src.replace("  h1: 28\n", ""))
                .preview(500)
                .pixels()
        );
    }

    #[test]
    fn an_empty_heading_does_not_resize_the_next_paragraph() {
        let page = Paper::layout("Defaults\n  h1: 45\n\n#\nBody");
        let line = &page.blocks[0].lines[0];
        assert!(!line.tag.is_heading());
        assert_eq!(line.height, Paper::layout("Body").blocks[0].lines[0].height);
    }

    #[test]
    fn invalid_heading_sizes_and_fixed_box_overflow_block_export() {
        for bad in [
            "h1: 4.9",
            "h6: 121",
            "h2: NaN",
            "h3: -3",
            "h4: large",
            "h5:",
            "h7: 14",
        ] {
            let p = Paper::layout(&format!("Box\n  {bad}\n\n# Test"));
            assert_eq!(p.issues[0].line, 2);
            assert!(p.pdf("Invalid").is_err());
        }
        let p = Paper::layout("Box\n  height: 10\n  h1: 60\n\n# Title");
        assert_eq!(p.blocks[0].frame.rect.h, 10. * MM);
        assert_eq!(p.blocks[0].frame.sizes.headings[0], Some(60.));
        assert!(p.pdf("Overflow").is_err());
    }
}

impl Paper {
    pub fn preview(&self, pixels: usize) -> eframe::egui::ColorImage {
        self.preview_page(0, pixels)
    }
    pub fn preview_page(&self, page: usize, pixels: usize) -> eframe::egui::ColorImage {
        self.preview_region(
            page,
            pixels.clamp(64, 2600),
            Rect {
                x: 0.,
                y: 0.,
                w: self.sheet.width,
                h: self.sheet.height,
            },
        )
    }

    fn check_export(&self) -> std::io::Result<()> {
        if let Some(line) = self.pending {
            return Err(std::io::Error::other(format!(
                "Line {line} is still being edited. Finish the property or move to another line before exporting."
            )));
        }
        if let Some(issue) = self.issues.first() {
            return Err(std::io::Error::other(issue.to_string()));
        }
        Ok(())
    }
}

#[test]
fn pdf_defaults_keep_case_and_do_not_add_visible_text() {
    let source = "Defaults\n  pdf title: Plan & Kart\n  pdf author: Åse\n  pdf subject: Test\n  pdf language: nb\n\n# Title";
    let page = Paper::layout(source);
    let pdf = page.pdf("filename").unwrap();
    let details = ark_desktop::pdf::inspect(&pdf).unwrap();
    assert_eq!(details["language"], "nb");
    assert_eq!(details["metadata"]["Title"], "Plan & Kart");
    assert_eq!(details["metadata"]["Author"], "Åse");
    assert_eq!(page.words, Paper::layout("# Title").words);
    for bad in [
        "Box\n  pdf author: Åse\n\nText",
        "Defaults\n  pdf language: xx\n\nText",
        "Defaults\n  pdf title: A\n  pdf title: B\n\nText",
    ] {
        assert!(Paper::layout(bad).pdf("bad").is_err());
    }
}
