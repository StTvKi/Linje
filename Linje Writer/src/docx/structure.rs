//! Generated front matter uses editable paragraphs and native Word fields.
//! Page numbers belong to the reader's layout engine, never the PDF preview.
use super::*;
use ark_desktop::{
    document::{Settings, TitlePage},
    markdown::Block,
};
use content::run;

pub(super) fn title_page(out: &mut String, title: &TitlePage) {
    for (style, value) in [
        ("Title", &title.title),
        ("Subtitle", &title.subtitle),
        ("TitleDetails", &title.details),
    ] {
        let value = value.trim();
        if !value.is_empty() {
            out.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>"#
            ));
            run(out, &value.replace("\r\n", "\n"), "");
            out.push_str("</w:p>");
        }
    }
}

pub(super) enum Section {
    Body(String),
    Title(String),
    Contents(String),
}

pub(super) fn contents(
    blocks: &[Block],
    settings: &Settings,
    marker: Option<usize>,
) -> Option<String> {
    let local = marker.filter(|&at| {
        matches!(
            blocks[at].kind,
            markdown::BlockKind::Contents { local: true, .. }
        )
    });
    let scope = local.map_or(0..blocks.len(), |at| {
        markdown::contents_scope(blocks, at, 0..blocks.len())
    });
    let (depth, label) = markdown::contents_options(marker.map(|at| &blocks[at]), settings);
    // Enumerate before filtering so the links match the body bookmarks even
    // for repeated headings and levels outside the selected range.
    let headings = blocks
        .iter()
        .enumerate()
        .filter_map(|(i, block)| match block.kind {
            markdown::BlockKind::Heading(level) => Some((level, block, i)),
            _ => None,
        })
        .enumerate()
        .filter(|(_, (level, block, i))| {
            !block.omit_from_contents && scope.contains(i) && depth.includes(*level)
        });
    let mut out = String::new();
    for (number, (level, block, _)) in headings {
        let first = out.is_empty();
        if first {
            out.push_str(r#"<w:p><w:pPr><w:pStyle w:val="TOCHeading"/></w:pPr>"#);
            run(&mut out, label, "");
            out.push_str("</w:p>");
        }
        out.push_str(&format!(
            r#"<w:p><w:pPr><w:pStyle w:val="TOC{level}"/></w:pPr>"#
        ));
        if first {
            let level_limit = depth.level();
            let bookmark = local
                .map(|at| format!(r"\b LinjeSection{at} "))
                .unwrap_or_default();
            out.push_str(&format!(r#"<w:r><w:fldChar w:fldCharType="begin" w:dirty="true"/></w:r><w:r><w:instrText xml:space="preserve"> TOC {bookmark}\o "1-{level_limit}" \h \z </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#));
        }
        out.push_str(&format!(r#"<w:hyperlink w:anchor="Heading{number}">"#));
        if settings.numbered_headings
            && let Some(n) = &block.heading_number
        {
            run(&mut out, &format!("{n} "), "");
        }
        for span in &block.spans {
            // The parser's temporary note ID is not part of the heading.
            // Only the body should carry the actual note reference.
            if span.footnote.is_some() {
                continue;
            }
            if let Some(expression) = &span.math {
                equations::inline(&mut out, expression);
            } else {
                run(&mut out, &span.text, "");
            }
        }
        out.push_str("</w:hyperlink></w:p>");
    }
    if out.is_empty() {
        return None;
    }
    // Pages applies the last field paragraph's indent to the entire TOC.
    // Close the field at the text margin, even when the last entry is nested.
    out.push_str(r#"<w:p><w:pPr><w:pStyle w:val="Normal"/></w:pPr><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#);
    Some(out)
}

#[derive(Default)]
pub(super) struct Sections {
    title: String,
    contents: String,
    body: String,
}

// Structural paragraphs shouldn't inherit the document's body spacing.
pub(super) fn separator(height: u32, properties: &str, content: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{height}" w:lineRule="exact"/>{properties}</w:pPr>{content}</w:p>"#
    )
}

impl Sections {
    /// Return whether this margin needs a blank part to cancel inheritance.
    pub fn add_margin(
        &mut self,
        name: &str,
        fields: &MarginFields,
        settings: &Settings,
        has_contents: bool,
        placed: bool,
    ) -> bool {
        let reference = format!(r#"<w:{name}Reference w:type="default" r:id="{name}"/>"#);
        self.body.push_str(&reference);
        if placed {
            // A title or a list can follow a body page. Explicit blank parts
            // cancel Word's inherited reference in either direction.
            let blank = format!(r#"<w:{name}Reference w:type="default" r:id="blank{name}"/>"#);
            self.title.push_str(if fields.show_on_title_page {
                &reference
            } else {
                &blank
            });
            self.contents.push_str(if fields.show_on_contents {
                &reference
            } else {
                &blank
            });
            if has_contents && !settings.contents_own_page {
                let id = if fields.show_on_contents {
                    name.into()
                } else {
                    format!("blank{name}")
                };
                self.body.push_str(&format!(
                    r#"<w:{name}Reference w:type="first" r:id="{id}"/>"#
                ));
            }
            return !fields.show_on_title_page || !fields.show_on_contents;
        }
        let on_title = settings.title_page.enabled && fields.show_on_title_page;
        if on_title {
            self.title.push_str(&reference);
        }
        if !has_contents {
            return false;
        }
        if !settings.contents_own_page {
            if fields.show_on_contents {
                self.body.push_str(&format!(
                    r#"<w:{name}Reference w:type="first" r:id="{name}"/>"#
                ));
            }
        } else if fields.show_on_contents {
            self.contents.push_str(&reference);
        } else if on_title {
            self.contents.push_str(&format!(
                r#"<w:{name}Reference w:type="default" r:id="blank{name}"/>"#
            ));
            return true;
        }
        false
    }

    pub fn compose(
        &self,
        settings: &Settings,
        area: &Geometry,
        contents: Option<String>,
        body: Vec<Section>,
    ) -> String {
        let orientation = if settings.layout.landscape {
            "landscape"
        } else {
            "portrait"
        };
        let geometry = format!(
            r#"<w:pgSz w:w="{}" w:h="{}" w:orient="{orientation}"/>
<w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="{}" w:footer="{}" w:gutter="0"/>"#,
            twips(area.width),
            twips(area.height),
            twips(area.top),
            twips(area.width - area.right),
            twips(area.height - area.bottom),
            twips(area.left),
            twips(area.top / 2.),
            twips((area.height - area.bottom) / 2.)
        );
        let section =
            |refs: &str, extra: &str| format!("<w:sectPr>{refs}{geometry}{extra}</w:sectPr>");
        // A non-final section ends inside a paragraph. Keep that paragraph
        // outside the TOC field so refreshing the field preserves the break.
        let boundary = |props: String| separator(20, &props, "");
        let mut out = String::new();
        if settings.title_page.enabled {
            title_page(&mut out, &settings.title_page);
            let title = section(&self.title, r#"<w:vAlign w:val="center"/>"#);
            if body.is_empty() {
                if out.is_empty() {
                    out.push_str("<w:p/>");
                }
                out.push_str(&title);
                return out;
            }
            out.push_str(&boundary(title));
        }
        if body.is_empty() {
            return format!("<w:p/>{}", section(&self.body, ""));
        }
        let mut first = "";
        if let Some(toc) = contents {
            out.push_str(&toc);
            if settings.contents_own_page {
                out.push_str(&boundary(section(&self.contents, "")));
            } else {
                first = "<w:titlePg/>";
            }
        }
        let mut chapters = body.into_iter().enumerate().peekable();
        let mut previous_body = false;
        while let Some((index, chapter)) = chapters.next() {
            let ordinary = matches!(chapter, Section::Body(_));
            let (text, props) = match chapter {
                Section::Title(text) => {
                    (text, section(&self.title, r#"<w:vAlign w:val="center"/>"#))
                }
                Section::Contents(text) => (text, section(&self.contents, "")),
                Section::Body(text) if previous_body => {
                    (text, section(r#"<w:type w:val="nextPage"/>"#, ""))
                }
                Section::Body(text) => (
                    text,
                    section(&self.body, if index == 0 { first } else { "" }),
                ),
            };
            previous_body = ordinary;
            out.push_str(&text);
            if chapters.peek().is_some() {
                out.push_str(&boundary(props));
            } else {
                out.push_str(&props);
            }
        }
        out
    }
}
