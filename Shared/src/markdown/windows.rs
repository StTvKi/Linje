use super::*;
fn image_source(value: &str, document: Option<&Path>) -> ImageSource {
    if let Ok(url) = url::Url::parse(value) {
        match url.scheme() {
            "https" => return ImageSource::Remote(value.to_owned()),
            "file" if url.host_str().is_none() => {
                return url
                    .to_file_path()
                    .map_or(ImageSource::Unavailable, ImageSource::Local);
            }
            _ => return ImageSource::Unavailable,
        }
    }
    let decoded = percent_encoding::percent_decode_str(value).decode_utf8_lossy();
    if decoded.starts_with('/') || decoded.starts_with('\\') || decoded.contains(':') {
        return ImageSource::Unavailable;
    }
    document
        .and_then(|p| url::Url::from_file_path(p).ok())
        .and_then(|u| u.join(value).ok())
        .filter(|u| u.scheme() == "file" && u.host_str().is_none())
        .and_then(|u| u.to_file_path().ok())
        .map_or(ImageSource::Unavailable, ImageSource::Local)
}

pub(super) fn parse_inner(source: &str, path: Option<&Path>, details: bool) -> Vec<Block> {
    if source.trim().is_empty() {
        return Vec::new();
    }

    use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
    let mut positions = SourcePositions::new(source);
    let options =
        Options::ENABLE_FOOTNOTES | Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let protected: Vec<_> = if source.contains('$') {
        Parser::new_ext(source, options)
            .into_offset_iter()
            .filter_map(|(event, r)| {
                matches!(
                    event,
                    Event::Code(_) | Event::Start(Tag::CodeBlock(_)) | Event::Html(_)
                )
                .then_some(r)
            })
            .collect()
    } else {
        Vec::new()
    };
    let (masked, formulas) = crate::math::mask(source, &protected);
    let replaced = masked.as_deref().unwrap_or(source);
    let mut lists = Vec::new();
    let mut quotes = Vec::new();
    let mut marker = None;
    let mut style = Span::default();
    let mut stack = Vec::new();
    let mut html = Vec::new();
    let mut current: Option<Block> = None;
    let mut blocks = Vec::new();
    let mut alignment = Vec::new();
    let mut cell: usize = 0;
    let mut skip_html = false;
    let mut skip_image = false;
    let mut in_note = false;
    let finish = |current: &mut Option<Block>, blocks: &mut Vec<Block>| {
        if let Some(b) = current.take() {
            blocks.push(b);
        }
    };
    for (event, range) in Parser::new_ext(replaced, options).into_offset_iter() {
        if skip_image {
            if matches!(event, Event::End(TagEnd::Image)) {
                skip_image = false;
            }
            continue;
        }
        if skip_html {
            if matches!(event, Event::End(TagEnd::HtmlBlock)) {
                skip_html = false;
            }
            continue;
        }
        let start = positions.character(range.start);
        let src = start..positions.character(range.end);
        let line = positions.lines.partition_point(|&at| at <= range.start) - 1;
        let base = Block {
            source_start: positions.line_start(line),
            indent: lists.len(),
            item: !lists.is_empty(),
            list_id: lists.last().map(|&(id, _)| id),
            quote_depth: quotes.len(),
            quote_id: quotes.last().copied(),
            ..Default::default()
        };
        let mut span = style.clone();
        span.source = Some(src);
        let raw = &source[range.clone()];
        match event {
            Event::Start(Tag::FootnoteDefinition(_)) => {
                in_note = true;
                finish(&mut current, &mut blocks);
                let prefix = raw
                    .split_once("]:")
                    .map_or("", |(v, _)| &raw[..v.len() + 2]);
                current = Some(Block {
                    spans: vec![Span {
                        text: prefix.into(),
                        source: Some(start..start + prefix.chars().count()),
                        ..Default::default()
                    }],
                    ..base
                });
                continue;
            }
            Event::Start(Tag::Paragraph) if in_note && current.is_some() => {
                let block = current.as_mut().unwrap();
                if block.spans.len() > 1 {
                    block.spans.push(Span {
                        text: "\n\n".into(),
                        ..Default::default()
                    });
                }
                continue;
            }
            Event::End(TagEnd::Paragraph) if in_note => continue,
            Event::Start(Tag::List(n)) => {
                finish(&mut current, &mut blocks);
                lists.push((start as isize, n));
                continue;
            }
            Event::Start(Tag::Item) => {
                finish(&mut current, &mut blocks);
                let depth = lists.len();
                marker = Some(if let Some((_, Some(n))) = lists.last_mut() {
                    let label = format!("{n}.");
                    *n = n.saturating_add(1);
                    label
                } else {
                    match depth {
                        1 => "•",
                        2 => "◦",
                        _ => "▪",
                    }
                    .into()
                });
                continue;
            }
            Event::Start(Tag::BlockQuote(_)) => {
                finish(&mut current, &mut blocks);
                quotes.push(start as isize);
                continue;
            }
            Event::Start(Tag::Table(a)) => {
                finish(&mut current, &mut blocks);
                alignment = a
                    .into_iter()
                    .map(|v| match v {
                        Alignment::Center => 1,
                        Alignment::Right => 2,
                        Alignment::Left => 3,
                        _ => 0,
                    })
                    .collect();
                continue;
            }
            Event::Start(Tag::TableCell) => {
                cell += 1;
                continue;
            }
            Event::End(TagEnd::TableCell) => continue,
            Event::Start(Tag::HtmlBlock) => {
                finish(&mut current, &mut blocks);
                skip_html = true;
                if details
                    && !in_note
                    && quotes.is_empty()
                    && lists.is_empty()
                    && raw.trim().starts_with("<!-- linje:tracking ")
                {
                    positions.tracking.push(line);
                }
                if let Some(kind) = page_marker(raw)
                    && (matches!(kind, BlockKind::PageBreak)
                        || (details && !in_note && quotes.is_empty() && lists.is_empty()))
                {
                    blocks.push(Block { kind, ..base });
                } else if details && details_markup(raw) {
                    positions
                        .details
                        .push(start..positions.character(range.end));
                    blocks.extend(expand_details(raw, path, start));
                } else if !raw.trim().starts_with("<!--") {
                    span.text = raw.trim_end().into();
                    blocks.push(Block {
                        spans: vec![span],
                        ..base
                    });
                }
                continue;
            }
            Event::Start(
                tag @ (Tag::TableHead
                | Tag::TableRow
                | Tag::Heading { .. }
                | Tag::Paragraph
                | Tag::CodeBlock(_)),
            ) => {
                finish(&mut current, &mut blocks);
                let mut b = base;
                b.marker = marker.take();
                b.kind = match tag {
                    Tag::Heading { level, .. } => BlockKind::Heading(level as usize),
                    Tag::TableHead | Tag::TableRow => {
                        cell = 0;
                        BlockKind::TableRow {
                            header: matches!(tag, Tag::TableHead),
                            cells: vec![vec![]; alignment.len()],
                            alignments: alignment.clone(),
                        }
                    }
                    Tag::CodeBlock(kind) => {
                        if let CodeBlockKind::Fenced(lang) = kind {
                            b.language = lang.split_whitespace().next().map(str::to_owned);
                        }
                        BlockKind::Code
                    }
                    _ => BlockKind::Text,
                };
                current = Some(b);
                continue;
            }
            Event::Rule => {
                finish(&mut current, &mut blocks);
                blocks.push(Block {
                    kind: BlockKind::Rule,
                    ..base
                });
                continue;
            }
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                skip_image = true;
                let label = raw
                    .strip_prefix("![")
                    .and_then(|t| image_label_end(t).map(|end| &t[..end]))
                    .unwrap_or("");
                span.image = Some(image_source(&dest_url, path));
                span.title = (!title.is_empty()).then(|| title.into_string());
                let mut chars = label.chars().peekable();
                let mut plain = String::new();
                while let Some(c) = chars.next() {
                    if c == '\\' && chars.peek().is_some_and(char::is_ascii_punctuation) {
                        plain.push(chars.next().unwrap());
                    } else {
                        plain.push(c);
                    }
                }
                let label = plain.as_str();
                span.text = label.to_owned();
                if let Some((name, width)) = label
                    .strip_suffix('}')
                    .and_then(|s| s.rsplit_once(" {width="))
                    && let Ok(w) = width.parse::<u32>()
                    && w > 0
                {
                    span.image_width = Some(w.min(3000) as f64);
                    span.text = name.into();
                }
            }
            Event::Start(tag) => {
                stack.push(style.clone());
                match tag {
                    Tag::Strong => style.bold = true,
                    Tag::Emphasis => style.italic = true,
                    Tag::Strikethrough => style.strike = true,
                    Tag::Link {
                        dest_url,
                        title,
                        link_type,
                        ..
                    } => {
                        style.link = Some(if link_type == LinkType::Email {
                            format!("mailto:{dest_url}")
                        } else if dest_url.starts_with('#') {
                            percent_encoding::percent_decode_str(&dest_url)
                                .decode_utf8_lossy()
                                .into_owned()
                        } else {
                            dest_url.into_string()
                        });
                        style.title = (!title.is_empty()).then(|| title.into_string());
                    }
                    _ => {}
                }
                continue;
            }
            Event::End(
                TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link,
            ) => {
                style = stack.pop().unwrap_or_default();
                continue;
            }
            Event::End(tag) => {
                finish(&mut current, &mut blocks);
                match tag {
                    TagEnd::List(_) => {
                        lists.pop();
                    }
                    TagEnd::BlockQuote(_) => {
                        quotes.pop();
                    }
                    TagEnd::Item => marker = None,
                    TagEnd::FootnoteDefinition => in_note = false,
                    _ => {}
                }
                html.clear();
                continue;
            }

            Event::FootnoteReference(_) => span.text = raw.to_owned(),
            Event::Text(t) => span.text = t.into_string(),
            Event::Code(t) => {
                span.text = t.into_string();
                span.code = true;
            }
            Event::SoftBreak | Event::HardBreak => {
                span.text = if matches!(event, Event::SoftBreak) {
                    " "
                } else {
                    "\n"
                }
                .into();
                span.source = None;
            }
            Event::Html(t) | Event::InlineHtml(t) => {
                if html_style(t.trim(), &mut html) || t.starts_with("<!--") {
                    continue;
                }
                span.text = if matches!(t.as_ref(), "<br>" | "<br/>" | "<br />" | "<BR>") {
                    "\n".into()
                } else {
                    t.into_string()
                };
            }
            _ => continue,
        }
        span.bold |= html.contains(&"strong");
        span.italic |= html.contains(&"em");
        span.code |= html.contains(&"kbd");
        span.underline = html.contains(&"u");
        span.highlight = html.contains(&"mark");
        span.script = if html.contains(&"sup") {
            1
        } else if html.contains(&"sub") {
            -1
        } else {
            0
        };
        let b = current.get_or_insert_with(|| Block {
            marker: marker.take(),
            ..base
        });
        let code = matches!(b.kind, BlockKind::Code);
        let spans = if let BlockKind::TableRow { cells, .. } = &mut b.kind {
            let Some(c) = cells.get_mut(cell.saturating_sub(1)) else {
                continue;
            };
            c
        } else {
            &mut b.spans
        };
        if let Some(previous) = spans.last_mut()
            && let (Some(a), Some(z)) = (&mut previous.source, &span.source)
            && (code
                || (a.end == z.start
                    && previous.bold == span.bold
                    && previous.italic == span.italic
                    && previous.link == span.link
                    && previous.image.is_none()
                    && span.image.is_none()
                    && !previous.code
                    && !span.code
                    && previous.strike == span.strike
                    && previous.script == span.script
                    && previous.highlight == span.highlight
                    && previous.underline == span.underline))
        {
            previous.text.push_str(&span.text);
            a.end = z.end;
        } else {
            spans.push(span);
        }
    }
    finish(&mut current, &mut blocks);
    finish_blocks(blocks, &positions, &formulas, path, details)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn images_respect_document_directory_and_network_consent() {
        let root = std::env::temp_dir().join("Linje Writer ø");
        let doc = root.join("Notes.md");
        let image = root.join("Figur 1 (blå).png");
        let dest = crate::writing::image_destination(&image, Some(&doc));
        assert!(matches!(image_source(&dest,Some(&doc)), ImageSource::Local(p) if p==image));
        for path in [
            "//server/file.png",
            r"\\server\file.png",
            "file://server/file.png",
            "http://example.org/img.png",
        ] {
            assert!(matches!(
                image_source(path, Some(&doc)),
                ImageSource::Unavailable
            ));
        }
        assert!(matches!(
            image_source("https://example.org/img.png", Some(&doc)),
            ImageSource::Remote(_)
        ));
    }
}
