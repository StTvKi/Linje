//! Export a separate, reflowable Word document from Linje Writer's Markdown model.
//! Keep product-specific output here. PDF pages never enter the package.
mod content;
mod equations;
mod media;
mod notes;
mod numbering;
mod structure;
mod styles;
#[cfg(test)]
mod tests;

use ark_desktop::{
    document::{Document, MarginFields},
    locale::{Language, pick as tr},
    markdown,
    paper::{self, Geometry},
    pdf::Metadata,
    remote_images::ImageSet,
    zip_store::Store,
};
use std::io::{self, Error};
use std::path::PathBuf;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

fn xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' | '\r' | '\t' => out.push(ch),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            _ => out.push(ch),
        }
    }
    out
}

fn part(zip: &mut Store, types: &mut String, name: &str, kind: &str, data: &str) -> io::Result<()> {
    types.push_str(&format!(r#"<Override PartName="/word/{name}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml"/>"#));
    zip.add(&format!("word/{name}.xml"), data.as_bytes())
}

fn properties(meta: &Metadata) -> String {
    let mut out = String::from(
        r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
    );
    for (name, value) in [
        ("dc:title", &meta.title),
        ("dc:creator", &meta.author),
        ("dc:subject", &meta.subject),
        ("cp:keywords", &meta.keywords),
        ("dc:identifier", &meta.number),
    ] {
        if !value.is_empty() {
            out.push_str(&format!("<{name}>{}</{name}>", xml(value)));
        }
    }
    out.push_str("</cp:coreProperties>");
    out
}

fn twips(points: f64) -> u32 {
    (points * 20.).round() as u32
}

fn margin(
    tag: &str,
    fields: &MarginFields,
    metadata: &Metadata,
    filename: &str,
    date: &str,
    width: u32,
) -> String {
    let mid = width / 2;
    let mut out = format!(
        r#"<w:{tag} xmlns:w="{W}"><w:p><w:pPr><w:pStyle w:val="LinjeMargin"/><w:tabs><w:tab w:val="center" w:pos="{mid}"/><w:tab w:val="right" w:pos="{width}"/></w:tabs></w:pPr>"#
    );
    for (i, template) in [&fields.left, &fields.center, &fields.right]
        .into_iter()
        .enumerate()
    {
        if i > 0 {
            out.push_str("<w:r><w:tab/></w:r>");
        }
        ark_core::fields::visit_fields(template, |literal, key| {
            let value = match key {
                Some("page" | "pages") => {
                    let field = if key == Some("page") {
                        "PAGE"
                    } else {
                        "NUMPAGES"
                    };
                    out.push_str(&format!(r#"<w:fldSimple w:instr=" {field} " w:dirty="true"><w:r><w:t>1</w:t></w:r></w:fldSimple>"#));
                    return;
                }
                Some("filename") => filename,
                Some("date") => date,
                Some(key) => key
                    .strip_prefix("pdf.")
                    .and_then(|k| metadata.value(k))
                    .unwrap_or(literal),
                None => literal,
            };
            if !value.is_empty() {
                content::run(&mut out, value, "");
            }
        });
    }
    out.push_str(&format!("</w:p></w:{tag}>"));
    out
}

#[derive(Clone)]
pub struct Package {
    pub bytes: Vec<u8>,
    pub sources: Vec<PathBuf>,
}

pub fn export(
    doc: &Document,
    default_language: Option<&str>,
    remote: &ImageSet,
) -> io::Result<Package> {
    let mut settings = doc.output_settings();
    let blocks = markdown::parse_shared(&doc.text, doc.path.as_deref());
    if settings.title_page.imported().is_some()
        || blocks
            .iter()
            .filter_map(|b| b.title_number())
            .any(|n| settings.title(n).imported().is_some())
    {
        return Err(Error::other(tr(
            "Word export cannot include a linked PDF cover. Select its line and choose Title page → Use text. Export as PDF to keep the cover.",
            "Word-eksport støtter ikke en tilkoblet PDF-forside. Velg linjen og deretter Tittelside → Bruk tekst. Eksporter som PDF for å beholde forsiden.",
        )));
    }
    // Share the editor's diagnostics, including the line in the original
    // Markdown. Never substitute source code for an invalid diagram.
    if let Some(notice) = markdown::DiagramNotice::first(&blocks, &doc.text) {
        return Err(Error::other(notice.message));
    }
    let language = doc.callout_language(default_language);
    let area = Geometry::new(&settings);
    let width = twips(area.right - area.left);
    let notes = notes::Notes::new(&blocks, &settings.notes)?;
    let placed = blocks.iter().any(|b| {
        matches!(
            b.kind,
            markdown::BlockKind::Title(_) | markdown::BlockKind::Contents { .. }
        )
    });
    let placement = markdown::FrontPlacement::new(&blocks, &settings);
    let filename = doc.title();
    let metadata = settings.page_metadata(&filename);
    for n in blocks.iter().filter_map(|b| b.title_number()) {
        let title = settings.title(n);
        if title.title.trim().is_empty()
            && title.subtitle.trim().is_empty()
            && title.details.trim().is_empty()
        {
            settings.to_mut().title_mut(n).title.clone_from(&filename);
        }
    }
    if let Some(n) = placement.leading_title {
        let mut page = settings.title(n).clone();
        page.enabled = true;
        settings.to_mut().title_page = page;
    }
    let blocks = &blocks[usize::from(placement.leading_title.is_some())..];
    let contents = if placement.automatic_contents {
        structure::contents(blocks, &settings, None)
    } else {
        None
    };
    let mut writer = content::Writer::new(blocks, remote, area.bottom - area.top, notes, &settings);
    let body = writer.body(
        blocks,
        language,
        width,
        contents.is_some() && !settings.contents_own_page,
    )?;
    let mut types = String::from(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,
    );
    let (mut zip, mut sources) = writer.media.finish(&mut types);
    sources.extend(doc.path.iter().cloned());
    let root_rels = format!(
        r#"<Relationships xmlns="{PACKAGE}">
<Relationship Id="document" Type="{R}/officeDocument" Target="word/document.xml"/>
<Relationship Id="properties" Type="{PACKAGE}/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
    );
    zip.add("_rels/.rels", root_rels.as_bytes())?;
    zip.add("docProps/core.xml", properties(&metadata).as_bytes())?;
    part(
        &mut zip,
        &mut types,
        "styles",
        "styles",
        &styles::xml(&settings, language, width, blocks),
    )?;
    let mut rels = format!(
        r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="styles" Type="{R}/styles" Target="styles.xml"/>"#
    );
    rels.push_str(&writer.body_rels.xml);
    if let Some(numbering) = writer.numbering.xml() {
        rels.push_str(&format!(
            r#"<Relationship Id="numbering" Type="{R}/numbering" Target="numbering.xml"/>"#
        ));
        part(&mut zip, &mut types, "numbering", "numbering", &numbering)?;
    }
    let mut properties = String::new();
    if contents.is_some() || writer.placed_contents || writer.notes.has_repeats {
        properties.push_str(r#"<w:updateFields w:val="true"/>"#);
    }
    writer
        .notes
        .write(&mut zip, &mut types, &mut rels, &mut properties)?;
    if !properties.is_empty() {
        part(
            &mut zip,
            &mut types,
            "settings",
            "settings",
            &format!(r#"<w:settings xmlns:w="{W}">{properties}</w:settings>"#),
        )?;
        rels.push_str(&format!(
            r#"<Relationship Id="settings" Type="{R}/settings" Target="settings.xml"/>"#
        ));
    }
    let mut sections = structure::Sections::default();
    let date = paper::today();
    for (name, tag, fields) in [
        ("header", "hdr", &settings.header),
        ("footer", "ftr", &settings.footer),
    ] {
        if fields.left.is_empty() && fields.center.is_empty() && fields.right.is_empty() {
            continue;
        }
        let section = margin(tag, fields, &metadata, &filename, &date, width);
        part(&mut zip, &mut types, name, name, &section)?;
        rels.push_str(&format!(
            r#"<Relationship Id="{name}" Type="{R}/{name}" Target="{name}.xml"/>"#
        ));
        if sections.add_margin(name, fields, &settings, contents.is_some(), placed) {
            // Omitting a reference would inherit a visible title-page margin.
            let blank = format!("blank{name}");
            part(
                &mut zip,
                &mut types,
                &blank,
                name,
                &format!(r#"<w:{tag} xmlns:w="{W}"><w:p/></w:{tag}>"#),
            )?;
            rels.push_str(&format!(
                r#"<Relationship Id="{blank}" Type="{R}/{name}" Target="{blank}.xml"/>"#
            ));
        }
    }
    let body = sections.compose(&settings, &area, contents, body);
    let document = format!(
        r#"<w:document xmlns:w="{W}" xmlns:r="{R}" xmlns:m="{M}"><w:body>{body}</w:body></w:document>"#
    );
    part(&mut zip, &mut types, "document", "document.main", &document)?;
    types.push_str("</Types>");
    rels.push_str("</Relationships>");
    zip.add("word/_rels/document.xml.rels", rels.as_bytes())?;
    zip.add("[Content_Types].xml", types.as_bytes())?;
    Ok(Package {
        bytes: zip.finish(),
        sources,
    })
}
