use super::*;
use crate::{
    document::{Settings, Style},
    markdown::{Block, BlockKind, Span},
    paper::Ink,
};
use std::collections::HashMap;

pub(super) fn run(out: &mut String, text: &str, properties: &str) {
    out.push_str("<w:r>");
    if !properties.is_empty() {
        out.push_str("<w:rPr>");
        out.push_str(properties);
        out.push_str("</w:rPr>");
    }
    for piece in text.split_inclusive(['\n', '\t']) {
        let word = piece.trim_end_matches(['\n', '\t']);
        if !word.is_empty() {
            out.push_str(r#"<w:t xml:space="preserve">"#);
            out.push_str(&xml(word));
            out.push_str("</w:t>");
        }
        if piece.ends_with('\n') {
            out.push_str("<w:br/>");
        }
        if piece.ends_with('\t') {
            out.push_str("<w:tab/>");
        }
    }
    out.push_str("</w:r>");
}

pub(super) struct Writer<'a> {
    settings: &'a Settings,
    anchors: HashMap<String, usize>,
    pub media: media::Media<'a>,
    pub body_rels: media::Relationships,
    heading: usize,
    pub placed_contents: bool,
    pub notes: notes::Notes,
    pub numbering: numbering::Numbering,
}

impl<'a> Writer<'a> {
    pub fn new(
        blocks: &[Block],
        remote: Option<&'a dyn RemoteImages>,
        page_height: f64,
        notes: notes::Notes,
        settings: &'a Settings,
    ) -> Self {
        Self {
            settings,
            anchors: paper::heading_anchors(
                blocks.iter().filter_map(|b| b.heading().map(|(_, s)| s)),
            ),
            media: media::Media::new(remote, page_height),
            body_rels: media::Relationships::default(),
            heading: 0,
            placed_contents: false,
            notes,
            numbering: numbering::Numbering::default(),
        }
    }

    fn spans(
        &mut self,
        out: &mut String,
        spans: &[Span],
        bold: bool,
        note: Option<notes::Kind>,
        spacing: &str,
        width: u32,
    ) -> io::Result<()> {
        for s in spans {
            if let Some(id) = s.footnote {
                if note.is_some() {
                    return Err(Error::other(tr(
                        "Word cannot nest notes. Move the reference to the body.",
                        "Word støtter ikke noter inni noter. Flytt henvisningen til brødteksten.",
                    )));
                }
                self.notes.reference(out, id)?;
                continue;
            }
            let rels = match note {
                Some(kind) => &mut self.notes.part(kind).rels,
                None => &mut self.body_rels,
            };
            if let Some(link) = &s.link {
                if let Some(number) = link.strip_prefix('#').and_then(|key| self.anchors.get(key)) {
                    out.push_str(&format!(r#"<w:hyperlink w:anchor="Heading{number}">"#));
                } else if paper::external_link(link) && !link.chars().any(char::is_control) {
                    let id = rels.link(link);
                    out.push_str(&format!(r#"<w:hyperlink r:id="link{id}">"#));
                } else {
                    return Err(Error::other(tr(
                        "Word export supports heading links and web or email links. Check the link targets.",
                        "Word-eksport støtter overskriftslenker og nett- eller e-postlenker. Kontroller lenkemålene.",
                    )));
                }
            }
            if let Some(source) = &s.image {
                let image = self.media.image(source)?;
                self.media.draw(out, rels, image, s, width);
            } else if let Some(expression) = &s.math {
                equations::inline(out, expression);
            } else {
                Self::text(out, s, bold, spacing);
            }
            if s.link.is_some() {
                out.push_str("</w:hyperlink>");
            }
        }
        Ok(())
    }

    fn text(out: &mut String, s: &Span, bold: bool, spacing: &str) {
        let mut p = String::new();
        if s.code {
            p.push_str(r#"<w:rStyle w:val="LinjeInlineCode"/>"#);
        }
        if bold || s.bold {
            p.push_str("<w:b/>");
        }
        if s.italic {
            p.push_str("<w:i/>");
        }
        if s.strike {
            p.push_str("<w:strike/>");
        }
        if s.link.is_some() {
            p.push_str(r#"<w:color w:val="205F99"/>"#);
        }
        if !s.code {
            p.push_str(spacing);
        }
        if s.highlight {
            p.push_str(r#"<w:highlight w:val="yellow"/>"#);
        }
        if s.underline || s.link.is_some() {
            p.push_str(r#"<w:u w:val="single"/>"#);
        }
        if s.script != 0 {
            let v = if s.script > 0 {
                "superscript"
            } else {
                "subscript"
            };
            p.push_str(&format!(r#"<w:vertAlign w:val="{v}"/>"#));
        }
        run(out, &s.text, &p);
    }

    fn row(
        &mut self,
        out: &mut String,
        header: bool,
        cells: &[Vec<Span>],
        alignments: &[usize],
        table: &Table,
    ) -> io::Result<()> {
        let style = self.settings.style();
        let col = table.column_width;
        let mut properties = String::new();
        if header {
            let rule = styles::border(
                "bottom",
                style.table.head_rule,
                0,
                &styles::color(style, Ink::Rule),
            );
            properties.push_str(&format!("<w:tcBorders>{rule}</w:tcBorders>"));
        }
        if let Some(fill) = style.table_inks(table.index).1 {
            properties.push_str(&styles::shading(&styles::color(style, fill)));
        }
        let paragraph = if header {
            "LinjeTableHeader"
        } else {
            "LinjeTableText"
        };
        out.push_str("<w:tr>");
        if header {
            out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
        }
        for (i, cell) in cells.iter().enumerate() {
            let align = match alignments.get(i) {
                Some(1) => "center",
                Some(2) => "right",
                _ => "left",
            };
            out.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{col}" w:type="dxa"/>{properties}</w:tcPr><w:p><w:pPr><w:pStyle w:val="{paragraph}"/><w:jc w:val="{align}"/></w:pPr>"#));
            self.spans(
                out,
                cell,
                false,
                None,
                "",
                col.saturating_sub(2 * table.pad),
            )?;
            out.push_str("</w:p></w:tc>");
        }
        out.push_str("</w:tr>");
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn paragraph(
        &mut self,
        out: &mut String,
        blocks: &[Block],
        index: usize,
        alert: Option<&'static str>,
        page_break: bool,
        language: Language,
        width: u32,
    ) -> io::Result<()> {
        let settings = self.settings;
        let block = &blocks[index];
        let diagram = block.diagram();
        out.push_str("<w:p><w:pPr>");
        if let BlockKind::Heading(level) = block.kind {
            let style = if block.omit_from_contents {
                "LinjeNoToc"
            } else {
                "Heading"
            };
            out.push_str(&format!(r#"<w:pStyle w:val="{style}{level}"/>"#));
        } else if let Some(title) = alert {
            out.push_str(&format!(r#"<w:pStyle w:val="Linje{title}"/>"#));
        } else if matches!(block.kind, BlockKind::Code) && diagram.is_none() {
            out.push_str(r#"<w:pStyle w:val="LinjeCode"/>"#);
        } else if index > 0
            && matches!(blocks[index-1].spans.as_slice(), [span] if span.image.is_some())
            && Block::has_figure_text(&blocks[index - 1], Some(block))
        {
            out.push_str(r#"<w:pStyle w:val="Caption"/>"#);
        } else if block.quote_depth > 0 && matches!(block.kind, BlockKind::Text) {
            out.push_str(r#"<w:pStyle w:val="Quote"/>"#);
        } else if settings.layout.body_spacing() != 0 && block.is_body_text(&blocks[..index]) {
            out.push_str(r#"<w:pStyle w:val="LinjeBody"/>"#);
        }
        let heading = self.heading;
        let figure = matches!(block.kind, BlockKind::Text)
            && !block.item
            && block.alert.is_none()
            && matches!(block.spans.as_slice(), [span] if span.image.is_some());
        let explicit = figure && Block::has_figure_text(block, blocks.get(index + 1));
        let caption = if figure && !explicit {
            let image = &block.spans[0];
            image.title.as_deref().unwrap_or(&image.text).trim()
        } else {
            ""
        };
        if explicit || !caption.is_empty() {
            out.push_str("<w:keepNext/>");
        }
        if page_break {
            out.push_str("<w:pageBreakBefore/>");
        }
        let instance = self.numbering.item(block);
        let indent = numbering::properties(out, block, instance);
        if indent == 0 {
            let first = paper::paragraph_indent(
                settings.style(),
                settings.body_metrics().0,
                &blocks[..index],
                block,
            );
            if first > 0. {
                out.push_str(&format!(
                    r#"<w:ind w:firstLine="{}"/>"#,
                    twips(first).min(width * 15 / 100)
                ));
            }
        }
        if figure || diagram.is_some() {
            out.push_str(r#"<w:jc w:val="center"/>"#);
        }
        out.push_str("</w:pPr>");
        if matches!(block.kind, BlockKind::Heading(_)) {
            out.push_str(&format!(
                r#"<w:bookmarkStart w:id="{heading}" w:name="Heading{heading}"/>"#
            ));
            if settings.numbered_headings
                && let Some(n) = &block.heading_number
            {
                run(out, &format!("{n} "), "");
            }
        }
        numbering::marker(out, block, instance, index + 1);
        if let Some(title) = block.alert {
            run(
                out,
                paper::alert_title(language, title),
                &format!(r#"<w:rStyle w:val="Linje{title}Label"/>"#),
            );
            run(out, "\n", "");
        }
        let width = width.saturating_sub(indent);
        if let Some(scene) = diagram {
            let image = self.media.diagram(settings, scene, &block.spans)?;
            let span = Span {
                text: media::diagram_description(scene, language, block.spans.is_empty()),
                ..Default::default()
            };
            self.media
                .draw(out, &mut self.body_rels, image, &span, width);
        } else if matches!(block.kind, BlockKind::Code) {
            for span in &block.spans {
                run(out, &span.text, "");
            }
        } else if matches!(block.kind, BlockKind::Math) {
            equations::display(out, &block.spans)?;
        } else {
            let spacing = block
                .tracking
                .and_then(|t| t.value)
                .map(|value| {
                    let size = match block.kind {
                        BlockKind::Heading(level) => settings.style().headings[level - 1].size,
                        _ => settings.body_metrics().0,
                    };
                    styles::letter_spacing(value, size)
                })
                .unwrap_or_default();
            self.spans(
                out,
                &block.spans,
                block.definition_term,
                None,
                &spacing,
                width,
            )?;
        }
        if matches!(block.kind, BlockKind::Heading(_)) {
            out.push_str(&format!(r#"<w:bookmarkEnd w:id="{heading}"/>"#));
            self.heading += 1;
        }
        out.push_str("</w:p>");
        if !caption.is_empty() {
            out.push_str(r#"<w:p><w:pPr><w:pStyle w:val="Caption"/></w:pPr>"#);
            run(out, caption, "");
            out.push_str("</w:p>");
        }
        Ok(())
    }

    pub fn body(
        &mut self,
        blocks: &[Block],
        language: Language,
        width: u32,
        shared_contents: bool,
    ) -> io::Result<Vec<structure::Section>> {
        use structure::Section;
        // Scope Word's native TOC field to the same headings as the preview.
        // Bookmark IDs above all block and note IDs cannot collide with them.
        let mut bookmarks = HashMap::<usize, (String, String)>::new();
        for (at, block) in blocks.iter().enumerate() {
            if !matches!(block.kind, BlockKind::Contents { local: true, .. }) {
                continue;
            }
            let mut headings = markdown::contents_scope(blocks, at, 0..blocks.len())
                .filter(|&i| matches!(blocks[i].kind, BlockKind::Heading(_)));
            if let Some(first) = headings.next() {
                let last = headings.next_back().unwrap_or(first);
                let id = blocks.len() * 2 + at + 1;
                bookmarks.entry(first).or_default().0.push_str(&format!(
                    r#"<w:bookmarkStart w:id="{id}" w:name="LinjeSection{at}"/>"#
                ));
                bookmarks
                    .entry(last)
                    .or_default()
                    .1
                    .push_str(&format!(r#"<w:bookmarkEnd w:id="{id}"/>"#));
            }
        }
        let mut sections = Vec::new();
        let mut out = String::new();
        let mut pending_break = false;
        let mut table: Option<Table> = None;
        let style = self.settings.style();
        let mut callout = None;
        for (index, block) in blocks.iter().enumerate() {
            if block.calculation_error.is_some() {
                return Err(Error::other(tr(
                    "Correct the table calculation errors before exporting to Word.",
                    "Rett regnefeil i tabellene før eksport til Word.",
                )));
            }
            if let Some(title) = block.alert {
                callout = Some((title, index + paper::alert_len(&blocks[index..])));
            }
            if let Some(current) = &table
                && !matches!(&block.kind,BlockKind::TableRow{header:false,cells,..} if cells.len()==current.columns)
            {
                out.push_str("</w:tbl>");
                table = None;
            }
            // Like preview, wait for actual content on both sides of a break.
            // Definitions live in separate parts and a chapter section already
            // starts a new page, even with several intervening break markers.
            if matches!(block.kind, BlockKind::PageBreak) {
                pending_break = !out.is_empty() || (shared_contents && sections.is_empty());
                continue;
            }
            if let BlockKind::Title(part) = &block.kind {
                self.notes.check_boundary(&blocks[index + 1..])?;
                if !out.is_empty() {
                    sections.push(Section::Body(std::mem::take(&mut out)));
                }
                let mut title = String::new();
                structure::title_page(&mut title, self.settings.title(*part));
                sections.push(Section::Title(title));
                pending_break = false;
                continue;
            }
            if let BlockKind::Contents { .. } = block.kind {
                let Some(toc) = structure::contents(blocks, self.settings, Some(index)) else {
                    continue;
                };
                self.placed_contents = true;
                let next = blocks[index + 1..]
                    .iter()
                    .find(|b| !matches!(b.kind, BlockKind::Footnote(_)));
                let separate = (pending_break
                    || (out.is_empty() && (!shared_contents || !sections.is_empty())))
                    && next.is_none_or(|b| {
                        matches!(b.kind, BlockKind::PageBreak | BlockKind::Title(_))
                    });
                if separate {
                    self.notes.check_boundary(&blocks[index + 1..])?;
                    if !out.is_empty() {
                        sections.push(Section::Body(std::mem::take(&mut out)));
                    }
                    sections.push(Section::Contents(toc));
                } else {
                    if pending_break {
                        out.push_str(&structure::separator(
                            20,
                            "",
                            r#"<w:r><w:br w:type="page"/></w:r>"#,
                        ));
                    }
                    out.push_str(&toc);
                }
                pending_break = false;
                continue;
            }
            // Make a required start travel with the editable heading in Word.
            // A chapter section already starts a page. Word paginates soft preferences.
            let mut page_break = false;
            if !matches!(block.kind, BlockKind::Footnote(_)) {
                if self.notes.split_before(block) && !out.is_empty() {
                    sections.push(Section::Body(std::mem::take(&mut out)));
                } else if block.is_chapter_heading()
                    && self.settings.layout.heading1_break == crate::document::Heading1Break::Always
                {
                    page_break = !out.is_empty() || (shared_contents && sections.is_empty());
                } else if pending_break {
                    out.push_str(&structure::separator(
                        20,
                        "",
                        r#"<w:r><w:br w:type="page"/></w:r>"#,
                    ));
                }
                pending_break = false;
            }
            if matches!(
                block.kind,
                BlockKind::TableRow { header: true, .. } | BlockKind::Rule
            ) && block.marker.is_some()
            {
                // A table has no paragraph properties to hold a list number.
                let instance = self.numbering.item(block);
                out.push_str("<w:p><w:pPr><w:keepNext/>");
                numbering::properties(&mut out, block, instance);
                out.push_str("</w:pPr>");
                numbering::marker(&mut out, block, instance, index + 1);
                out.push_str("</w:p>");
            }
            match &block.kind {
                BlockKind::TableRow {
                    header,
                    cells,
                    alignments,
                } => {
                    let table = table
                        .get_or_insert_with(|| Table::begin(&mut out, style, cells.len(), width));
                    self.row(&mut out, *header, cells, alignments, table)?;
                    table.index += 1;
                }
                BlockKind::Footnote(id) => {
                    let kind = self.notes.kind(*id);
                    let tag = kind.tag();
                    let note_style = match kind {
                        notes::Kind::Foot => "FootnoteText",
                        notes::Kind::End => "EndnoteText",
                    };
                    let mut note = format!(
                        r#"<w:{tag} w:id="{id}"><w:p><w:pPr><w:pStyle w:val="{note_style}"/></w:pPr><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:{tag}Ref/></w:r>"#
                    );
                    run(&mut note, " ", "");
                    self.spans(
                        &mut note,
                        &block.spans,
                        false,
                        Some(kind),
                        "",
                        width.saturating_sub(360),
                    )?;
                    note.push_str(&format!("</w:p></w:{tag}>"));
                    self.notes.part(kind).content.push_str(&note);
                }
                BlockKind::Rule => {
                    let rule = styles::border(
                        "bottom",
                        style.rule_weight,
                        0,
                        &styles::color(style, Ink::Accent),
                    );
                    out.push_str(&format!(
                        "<w:p><w:pPr><w:pBdr>{rule}</w:pBdr></w:pPr></w:p>"
                    ));
                }
                _ => {
                    let alert = callout
                        .filter(|(_, end)| index < *end)
                        .map(|(title, _)| title);
                    if let Some((start, _)) = bookmarks.get(&index) {
                        out.push_str(start);
                    }
                    self.paragraph(&mut out, blocks, index, alert, page_break, language, width)?;
                    if let Some((_, end)) = bookmarks.get(&index) {
                        out.push_str(end);
                    }
                }
            }
        }
        if table.is_some() {
            out.push_str("</w:tbl>");
        }
        if out.ends_with("</w:tbl>") {
            // Keep a final editable paragraph even when definitions follow.
            out.push_str(&structure::separator(20, "", ""));
        }
        if !out.is_empty() {
            sections.push(Section::Body(out));
        }
        Ok(sections)
    }
}

struct Table {
    index: usize,
    columns: usize,
    column_width: u32,
    pad: u32,
}

impl Table {
    fn begin(out: &mut String, style: &'static Style, columns: usize, width: u32) -> Self {
        // Adjacent tables of the same style can be treated as one in Word.
        if out.ends_with("</w:tbl>") {
            out.push_str(&structure::separator(100, "", ""));
        }
        let table = style.table;
        let column_width = width / columns.max(1) as u32;
        let pad = twips(table.x_pad).min(column_width / 7);
        let vertical = twips(table.y_pad);
        let rule = styles::color(style, Ink::Rule);
        out.push_str(r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders>"#);
        out.push_str(&styles::border(
            "top",
            table.top_rule,
            0,
            &styles::color(style, Ink::Accent),
        ));
        for edge in ["bottom", "insideH"] {
            out.push_str(&styles::border(edge, table.row_rule, 0, &rule));
        }
        out.push_str("</w:tblBorders><w:tblCellMar>");
        for (edge, amount) in [
            ("top", vertical),
            ("left", pad),
            ("bottom", vertical),
            ("right", pad),
        ] {
            out.push_str(&format!(r#"<w:{edge} w:w="{amount}" w:type="dxa"/>"#));
        }
        out.push_str("</w:tblCellMar></w:tblPr><w:tblGrid>");
        for _ in 0..columns {
            out.push_str(&format!(r#"<w:gridCol w:w="{column_width}"/>"#));
        }
        out.push_str("</w:tblGrid>");
        Self {
            index: 0,
            columns,
            column_width,
            pad,
        }
    }
}
