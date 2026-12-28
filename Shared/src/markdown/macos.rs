use super::*;
use objc2::AnyThread;
use objc2::runtime::AnyObject;
use objc2_foundation::{
    NSAttributedString, NSAttributedStringMarkdownParsingOptions,
    NSAttributedStringMarkdownSourcePosition, NSDictionary, NSImageURLAttributeName,
    NSInlinePresentationIntentAttributeName, NSMarkdownSourcePositionAttributeName, NSNumber,
    NSPresentationIntent, NSPresentationIntentAttributeName, NSPresentationIntentKind as Kind,
    NSRange, NSString, NSURL,
};
use std::collections::HashSet;

fn attr<T: objc2::DowncastTarget>(
    attributes: &NSDictionary<NSString, AnyObject>,
    key: &NSString,
) -> Option<objc2::rc::Retained<T>> {
    attributes.objectForKey(key)?.downcast().ok()
}

impl SourcePositions<'_> {
    fn range(
        &self,
        position: &NSAttributedStringMarkdownSourcePosition,
        code: Option<&str>,
    ) -> Option<Range<usize>> {
        let first = usize::try_from(position.startLine()).ok()?.checked_sub(1)?;
        let last = usize::try_from(position.endLine()).ok()?.checked_sub(1)?;
        let line = |i| self.lines.get(i).copied().unwrap_or(self.text.len());
        // Foundation's columns are one-based UTF-8 byte positions with an inclusive end.
        let mut start = (line(first)
            + usize::try_from(position.startColumn())
                .ok()?
                .saturating_sub(1))
        .min(line(first + 1));
        let mut end =
            (line(last) + usize::try_from(position.endColumn()).ok()?).min(line(last + 1));
        if let Some(code) = code {
            let opening = &self.text[line(first)..line(first + 1)];
            if opening.contains("```") || opening.contains("~~~") {
                start = line(first + 1);
                end = line(first + 1 + code.lines().count());
            }
        }
        let start = self.character(start);
        let end = self.character(end);
        Some(start..end.max(start))
    }
}

#[test]
fn relative_image_preserves_workspace_spelling() {
    for directory in ["/tmp/År 1", "/tmp/A\u{30a}r 1"] {
        let folder = Path::new(directory);
        let source = folder.join("Prøve.md");
        let blocks = parse_inner("![Logo](Logo.png)", Some(&source), false);
        let image = blocks
            .iter()
            .flat_map(|block| &block.spans)
            .find_map(|span| span.image.as_ref());
        assert!(
            matches!(image, Some(ImageSource::Local(path)) if path == &folder.join("Logo.png")),
            "{image:?}"
        );
    }
}

pub(super) fn parse_inner(source: &str, path: Option<&Path>, details: bool) -> Vec<Block> {
    if source.trim().is_empty() {
        return Vec::new();
    }
    let link_key = NSString::from_str("NSLink");
    // Preserve the document directory's filesystem spelling when Foundation
    // resolves relative images, including composed Norwegian characters.
    let base = path.and_then(NSURL::from_file_path);
    let options = NSAttributedStringMarkdownParsingOptions::new();
    options.setAppliesSourcePositionAttributes(true);
    let read = |input: &str| {
        NSAttributedString::initWithMarkdownString_options_baseURL_error(
            NSAttributedString::alloc(),
            &NSString::from_str(input),
            Some(&options),
            base.as_deref(),
        )
    };
    let Ok(mut parsed) = read(source) else {
        return vec![Block {
            spans: vec![Span {
                text: source.into(),
                source: Some(0..source.chars().count()),
                ..Default::default()
            }],
            ..Default::default()
        }];
    };
    let mut positions = SourcePositions::new(source);
    let position_key = unsafe { NSMarkdownSourcePositionAttributeName };
    // Foundation consumes [^id]: word as a reference link definition.
    // Mask just its colon, preserving every UTF-8 and UTF-16 offset, including
    // when math also needs masking. Never change a literal code or HTML range.
    let mut notes = None;
    if source.contains("[^") && source.contains("]:") {
        let protected = literal_ranges(&parsed, &positions);
        for &start in &positions.lines {
            let line = source[start..].split('\n').next().unwrap_or_default();
            if let Some((key, _)) = line.strip_prefix("[^").and_then(|s| s.split_once("]:"))
                && crate::footnotes::valid_label(key)
                && !protected.iter().any(|r| r.contains(&start))
            {
                let at = start + key.len() + 3;
                notes
                    .get_or_insert_with(|| source.to_owned())
                    .replace_range(at..at + 1, ";");
            }
        }
        if let Some(text) = &notes
            && let Ok(new) = read(text)
        {
            parsed = new;
        }
    }
    let mut formulas = Vec::new();
    if source.contains('$') {
        let protected = literal_ranges(&parsed, &positions);
        let (masked, math) = crate::math::mask(notes.as_deref().unwrap_or(source), &protected);
        if let Some(masked) = masked
            && let Ok(reparsed) = read(&masked)
        {
            parsed = reparsed;
            formulas = math;
        }
    }
    // Foundation omits positions for empty image labels. Probe with a one-byte
    // label to distinguish actual images from code and escaped examples. Keep
    // the original parse and map only the missing positions back to it.
    let mut recovered = Vec::new().into_iter();
    if source.contains("![](") {
        let probe = notes.as_deref().unwrap_or(source).replace("![](", "![x](");
        if let Ok(marked) = read(&probe) {
            let index = SourcePositions::new(&probe);
            let mut decorations = Vec::new();
            for (n, (byte, _)) in source.match_indices("![](").enumerate() {
                decorations.push((index.character(byte + n + 2), positions.character(byte + 2)));
            }
            let mut at = 0;
            let mut images = Vec::new();
            while at < marked.length() {
                let mut range = NSRange::new(0, 0);
                let attrs = unsafe { marked.attributesAtIndex_effectiveRange(at, &mut range) };
                if range.length == 0 {
                    break;
                }
                at = range.location + range.length;
                if let Some(url) = attr::<NSURL>(&attrs, unsafe { NSImageURLAttributeName })
                    && let Some(pos) =
                        attr::<NSAttributedStringMarkdownSourcePosition>(&attrs, position_key)
                    && let Some(r) = index.range(&pos, None)
                    && let Ok(i) = decorations.binary_search_by_key(&r.start, |item| item.0)
                {
                    images.push((url, decorations[i].1));
                }
            }
            recovered = images.into_iter();
        }
    }
    let string = parsed.string();
    let reference_titles = reference_titles(source);
    let length = parsed.length();
    let mut offset = 0;
    let mut last_identity = None;
    let mut shown_items = HashSet::new();
    let mut blocks = Vec::<Block>::new();
    let mut html = Vec::new();
    while offset < length {
        let mut range = NSRange::new(0, 0);
        // The offset comes from the attributed string's own UTF-16 ranges.
        let attributes = unsafe { parsed.attributesAtIndex_effectiveRange(offset, &mut range) };
        if range.length == 0 {
            break;
        }
        offset = range.location + range.length;
        // These are constant Foundation attribute keys.
        let (inline_key, block_key, image_key) = unsafe {
            (
                NSInlinePresentationIntentAttributeName,
                NSPresentationIntentAttributeName,
                NSImageURLAttributeName,
            )
        };
        let inline =
            attr::<NSNumber>(&attributes, inline_key).map_or(0, |v| v.unsignedIntegerValue());
        let image = attr::<NSURL>(&attributes, image_key);
        let intent = attr::<NSPresentationIntent>(&attributes, block_key);
        let kind = intent.as_ref().map(|intent| intent.intentKind());
        let position = attr::<NSAttributedStringMarkdownSourcePosition>(&attributes, position_key);
        let source_line = position
            .as_ref()
            .and_then(|position| usize::try_from(position.startLine()).ok())
            .and_then(|line| line.checked_sub(1));
        let missing_label = if position.is_none()
            && let Some(url) = &image
        {
            recovered
                .next()
                .filter(|(candidate, _)| candidate == url)
                .map(|(_, at)| at..at)
        } else {
            None
        };
        let source_start = source_line
            .and_then(|line| positions.line_start(line))
            .or_else(|| missing_label.as_ref().map(|r| r.start.saturating_sub(2)));
        let mut text = if inline & (1 << 7) != 0 {
            "\n".into()
        } else {
            string.substringWithRange(range).to_string()
        };
        if inline & ((1 << 8) | (1 << 9)) != 0 {
            let tag = text.trim();
            if details
                && inline & (1 << 9) != 0
                && intent.as_ref().and_then(|i| i.parentIntent()).is_none()
                && let Some(line) = source_line
                && tag.starts_with("<!-- linje:tracking ")
            {
                positions.tracking.push(line);
            }
            if inline & (1 << 9) != 0
                && let Some(kind) = page_marker(tag)
                && (matches!(kind, BlockKind::PageBreak)
                    || (details
                        && source_line
                            .and_then(|line| positions.lines.get(line))
                            .is_some_and(|&start| {
                                source[start..]
                                    .lines()
                                    .next()
                                    .is_some_and(|s| s.trim() == tag)
                            })
                        && intent.as_ref().and_then(|i| i.parentIntent()).is_none()))
            {
                blocks.push(Block {
                    kind,
                    source_start,
                    ..Block::default()
                });
                last_identity = None;
                continue;
            }
            match tag {
                _ if details && inline & (1 << 9) != 0 && details_markup(text.trim()) => {
                    if let Some(at) = source_start {
                        positions.details.push(at..at + text.chars().count());
                    }
                    let mut expanded = expand_details(&text, path, source_start.unwrap_or(0));
                    blocks.append(&mut expanded);
                    last_identity = None;
                    continue;
                }
                tag if tag.starts_with("<!--") && tag.ends_with("-->") => continue,
                "<br>" | "<br/>" | "<br />" | "<BR>" => text = "\n".into(),
                tag if html_style(tag, &mut html) => continue,
                _ => {}
            }
        }
        let source = position
            .as_ref()
            .and_then(|position| {
                positions.range(
                    position,
                    (kind == Some(Kind::CodeBlock)).then_some(text.as_str()),
                )
            })
            .or(missing_label);
        let mut link = attr::<NSURL>(&attributes, &link_key).and_then(|url| {
            if url.isFileURL()
                && let Some(fragment) = url.fragment()
                && let (Some(base), Some(target)) = (&base, url.path())
                && base.path().is_some_and(|path| *path == *target)
            {
                return Some(format!("#{fragment}"));
            }
            url.absoluteString().map(|value| value.to_string())
        });
        if let Some(value) = link.as_mut()
            && let Some(fragment) = value.strip_prefix('#')
        {
            let decoded = NSString::from_str(fragment);
            if let Some(decoded) = decoded.stringByRemovingPercentEncoding() {
                *value = format!("#{decoded}");
            }
        }
        if link.is_none() && inline & (1 << 2) == 0 {
            let token = text.trim();
            if !token.is_empty() && token == text && !token.chars().any(char::is_whitespace) {
                if token.starts_with("https://") || token.starts_with("http://") {
                    link = Some(token.into());
                } else if let Some((address, domain)) = token.split_once('@')
                    && !address.is_empty()
                    && domain.contains('.')
                    && domain
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '.'))
                {
                    link = Some(format!("mailto:{token}"));
                }
            }
        }
        let image = image.map(|url| {
            if url.isFileURL() || url.scheme().is_none() {
                return url
                    .path()
                    .map(|path| PathBuf::from(path.to_string()))
                    .filter(|path| path.is_absolute())
                    .map_or(ImageSource::Unavailable, ImageSource::Local);
            }
            if url
                .scheme()
                .as_deref()
                .is_some_and(|scheme| scheme.to_string().eq_ignore_ascii_case("https"))
            {
                return url
                    .absoluteString()
                    .map(|url| ImageSource::Remote(url.to_string()))
                    .unwrap_or(ImageSource::Unavailable);
            }
            ImageSource::Unavailable
        });
        // Foundation represents an empty Markdown image description with
        // the object replacement character. It is neither a caption nor alt text.
        if image.is_some() && text == "\u{fffc}" {
            text.clear();
        }
        let mut image_width = None;
        if image.is_some()
            && let Some((label, width)) = text
                .strip_suffix('}')
                .and_then(|alt| alt.rsplit_once(" {width="))
            && let Ok(width) = width.parse::<u32>()
            && width > 0
        {
            image_width = Some(width.min(3000) as f64);
            text.truncate(label.len());
        }
        let title = if image.is_some() || link.is_some() {
            source
                .as_ref()
                .and_then(|range| positions.characters.get(range.end))
                .and_then(|&byte| markdown_title(&positions.text[byte..], &text, &reference_titles))
        } else {
            None
        };
        if notes.is_some()
            && text.starts_with("[^")
            && let Some((prefix, _)) = text.split_once("];")
            && let Some(byte) = source
                .as_ref()
                .and_then(|r| positions.characters.get(r.start))
            && positions.text[*byte..].starts_with(&format!("{prefix}]:"))
        {
            let i = prefix.len() + 1;
            text.replace_range(i..i + 1, ":");
        }
        let span = Span {
            text,
            italic: inline & 1 != 0 || html.contains(&"em"),
            bold: inline & (1 << 1) != 0 || html.contains(&"strong"),
            code: inline & (1 << 2) != 0 || html.contains(&"kbd"),
            underline: html.contains(&"u"),
            highlight: html.contains(&"mark"),
            script: if html.contains(&"sup") {
                1
            } else if html.contains(&"sub") {
                -1
            } else {
                0
            },
            tokens: Vec::new(),
            footnote: None,
            math: None,
            strike: inline & (1 << 5) != 0,
            link,
            book_target: None,
            title,
            image,
            image_width,
            source,
        };
        let Some(intent) = intent else {
            if inline & (1 << 9) != 0
                || blocks
                    .last()
                    .is_none_or(|block| matches!(block.kind, BlockKind::PageBreak))
            {
                blocks.push(Block {
                    source_start,
                    ..Block::default()
                });
            }
            if let Some(block) = blocks.last_mut() {
                block.spans.push(span);
            }
            continue;
        };

        let identity = intent.identity();
        let kind = intent.intentKind();
        if kind == Kind::TableCell {
            let Some(row) = intent.parentIntent() else {
                continue;
            };
            let Some(table) = row.parentIntent() else {
                continue;
            };
            if last_identity != Some(row.identity()) {
                let count = table.columnCount().max(1) as usize;
                let mut alignments: Vec<usize> = table
                    .columnAlignments()
                    .map(|values| {
                        values
                            .to_vec()
                            .iter()
                            .map(|value| value.unsignedIntegerValue())
                            .collect()
                    })
                    .unwrap_or_default();
                let header = row.intentKind() == Kind::TableHeaderRow;
                if header
                    && let Some(line) = source_line
                    && let Some(separator) = positions.lines.get(line + 1)
                    && let Some(text) = positions.text.get(*separator..)
                {
                    // Foundation reports both automatic and explicit left alignment as zero.
                    let fields = text
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .trim_start_matches(|ch: char| ch.is_whitespace() || ch == '>')
                        .trim_matches('|')
                        .split('|');
                    alignments.resize(count, 0);
                    for (alignment, field) in alignments.iter_mut().zip(fields) {
                        let field = field.trim();
                        if *alignment == 0 && field.starts_with(':') && field.ends_with('-') {
                            *alignment = 3;
                        }
                    }
                }
                let mut block = Block {
                    kind: BlockKind::TableRow {
                        header,
                        cells: vec![Vec::new(); count],
                        alignments,
                    },
                    source_start,
                    ..Default::default()
                };
                read_container(&mut block, table.parentIntent(), &mut shown_items);
                blocks.push(block);
                last_identity = Some(row.identity());
            }
            if let Some(Block {
                kind: BlockKind::TableRow { cells, .. },
                ..
            }) = blocks.last_mut()
                && let Some(cell) = cells.get_mut(intent.column() as usize)
            {
                cell.push(span);
            }
            continue;
        }
        if last_identity != Some(identity) {
            let mut block = Block {
                kind: match kind {
                    Kind::Header => BlockKind::Heading(intent.headerLevel().clamp(1, 6) as usize),
                    Kind::CodeBlock => BlockKind::Code,
                    Kind::ThematicBreak => BlockKind::Rule,
                    _ => BlockKind::Text,
                },
                source_start,
                language: (kind == Kind::CodeBlock)
                    .then(|| intent.languageHint())
                    .flatten()
                    .map(|hint| hint.to_string()),
                ..Default::default()
            };
            read_container(&mut block, intent.parentIntent(), &mut shown_items);
            blocks.push(block);
            last_identity = Some(identity);
        }
        if let Some(block) = blocks.last_mut() {
            block.spans.push(span);
        }
    }
    finish_blocks(blocks, &positions, &formulas, path, details)
}
fn literal_ranges(
    parsed: &NSAttributedString,
    positions: &SourcePositions<'_>,
) -> Vec<Range<usize>> {
    let (position_key, inline_key, block_key) = unsafe {
        (
            NSMarkdownSourcePositionAttributeName,
            NSInlinePresentationIntentAttributeName,
            NSPresentationIntentAttributeName,
        )
    };
    let mut offset = 0;
    let mut protected = Vec::<Range<usize>>::new();
    while offset < parsed.length() {
        let mut range = NSRange::new(0, 0);
        let attributes = unsafe { parsed.attributesAtIndex_effectiveRange(offset, &mut range) };
        if range.length == 0 {
            break;
        }
        offset = range.location + range.length;
        let inline = attr::<NSNumber>(&attributes, inline_key)
            .map_or(0, |value| value.unsignedIntegerValue());
        let code = attr::<NSPresentationIntent>(&attributes, block_key)
            .is_some_and(|intent| intent.intentKind() == Kind::CodeBlock);
        if !code && inline & ((1 << 2) | (1 << 8) | (1 << 9)) == 0 {
            continue;
        }
        if let Some(range) =
            attr::<NSAttributedStringMarkdownSourcePosition>(&attributes, position_key)
                .and_then(|pos| positions.range(&pos, None))
        {
            let byte = |index| {
                positions
                    .characters
                    .get(index)
                    .copied()
                    .unwrap_or(positions.text.len())
            };
            let range = byte(range.start)..byte(range.end);
            if !range.is_empty() {
                protected.push(range);
            }
        }
    }
    protected.sort_unstable_by_key(|range| range.start);
    let mut regions: Vec<Range<usize>> = Vec::new();
    for region in protected {
        if let Some(last) = regions.last_mut()
            && region.start <= last.end
        {
            last.end = last.end.max(region.end);
        } else {
            regions.push(region);
        }
    }
    regions
}

fn reference_titles(source: &str) -> std::collections::HashMap<String, String> {
    if !source.contains("]:") {
        return std::collections::HashMap::new();
    }
    source
        .lines()
        .filter_map(|line| {
            let (label, destination) = line.trim_start().strip_prefix('[')?.split_once("]:")?;
            if label.starts_with('^') || label.is_empty() {
                return None;
            }
            let key = reference_key(label);
            quoted_title(destination).map(|title| (key, title))
        })
        .collect()
}

fn reference_key(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn quoted_title(destination: &str) -> Option<String> {
    let destination = destination.trim();
    let title = if destination.starts_with('<') {
        destination.split_once('>')?.1
    } else {
        destination.split_once(char::is_whitespace)?.1
    };
    let title = title.trim();
    let boundary = title.chars().next()?;
    let closing = match boundary {
        '\'' | '"' => boundary,
        '(' => ')',
        _ => return None,
    };
    let text = title.strip_prefix(boundary)?.strip_suffix(closing)?;
    (!text.is_empty()).then(|| {
        let mut chars = text.chars().peekable();
        let mut title = String::new();
        while let Some(c) = chars.next() {
            if c == '\\'
                && chars
                    .peek()
                    .is_some_and(|&next| next == closing || next == '\\')
            {
                title.push(chars.next().unwrap());
            } else {
                title.push(c);
            }
        }
        title
    })
}

fn markdown_title(
    source: &str,
    label: &str,
    titles: &std::collections::HashMap<String, String>,
) -> Option<String> {
    let (_, tail) = source.lines().next()?.split_once(']')?;
    if let Some(target) = tail.strip_prefix('(') {
        quoted_title(&target[..link_target_end(target)?])
    } else {
        let reference = tail
            .strip_prefix('[')
            .and_then(|rest| rest.split_once(']').map(|(reference, _)| reference))
            .filter(|reference| !reference.is_empty())
            .unwrap_or(label);
        titles.get(&reference_key(reference)).cloned()
    }
}

fn read_container(
    block: &mut Block,
    mut parent: Option<objc2::rc::Retained<NSPresentationIntent>>,
    shown_items: &mut HashSet<isize>,
) {
    while let Some(node) = parent {
        let kind = node.intentKind();
        if kind == Kind::BlockQuote {
            block.quote_depth += 1;
            block.quote_id.get_or_insert_with(|| node.identity());
        } else if kind == Kind::ListItem {
            block.indent += 1;
            if !block.item {
                block.item = true;
                let list = node.parentIntent();
                block.list_id = list.as_ref().map(|list| list.identity());
                if shown_items.insert(node.identity()) {
                    let ordered = list.is_some_and(|list| list.intentKind() == Kind::OrderedList);
                    block.marker = Some(if ordered {
                        format!("{}.", node.ordinal())
                    } else {
                        "•".into()
                    });
                }
            }
        }
        parent = node.parentIntent();
    }
    if block.marker.as_deref() == Some("•") {
        block.marker = Some(
            match block.indent {
                1 => "•",
                2 => "◦",
                _ => "▪",
            }
            .into(),
        );
    }
}

#[cfg(test)]
pub(super) fn inspect(source: &str) {
    let options = NSAttributedStringMarkdownParsingOptions::new();
    options.setAppliesSourcePositionAttributes(true);
    let parsed = NSAttributedString::initWithMarkdownString_options_baseURL_error(
        NSAttributedString::alloc(),
        &NSString::from_str(source),
        Some(&options),
        None,
    )
    .unwrap();
    let mut i = 0;
    while i < parsed.length() {
        let mut range = NSRange::new(0, 0);
        let attributes = unsafe { parsed.attributesAtIndex_effectiveRange(i, &mut range) };
        let position = attr::<NSAttributedStringMarkdownSourcePosition>(&attributes, unsafe {
            NSMarkdownSourcePositionAttributeName
        });
        let intent =
            attr::<NSPresentationIntent>(&attributes, unsafe { NSPresentationIntentAttributeName });
        let inline = attr::<NSNumber>(&attributes, unsafe {
            NSInlinePresentationIntentAttributeName
        })
        .map_or(0, |v| v.unsignedIntegerValue());
        eprintln!(
            "{:?} {:?} {:?} {inline}",
            parsed.string().substringWithRange(range).to_string(),
            intent.map(|i| (i.intentKind(), i.parentIntent().map(|pi| pi.intentKind()))),
            position.map(|p| (p.startLine(), p.startColumn(), p.endLine(), p.endColumn()))
        );
        i = range.location + range.length;
    }
}
