//! Store each image once, with separate drawing properties for each occurrence.
use super::*;
use crate::{
    assets,
    document::Settings,
    markdown::{ImageSource, Span},
    mermaid::{Kind, Scene, Shape},
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Relationships {
    pub xml: String,
    images: HashSet<usize>,
    links: usize,
}

impl Relationships {
    pub fn link(&mut self, target: &str) -> usize {
        self.links += 1;
        self.xml.push_str(&format!(
            r#"<Relationship Id="link{}" Type="{R}/hyperlink" Target="{}" TargetMode="External"/>"#,
            self.links,
            xml(target)
        ));
        self.links
    }

    fn image(&mut self, id: usize) {
        if self.images.insert(id) {
            self.xml.push_str(&format!(
                r#"<Relationship Id="image{id}" Type="{R}/image" Target="media/image{id}.png"/>"#
            ));
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Picture {
    id: usize,
    width: f64,
    height: f64,
}

// Describe the visible labels only. The source can contain private comments,
// internal task IDs and values that a pie chart deliberately doesn't print.
pub(super) fn diagram_description(scene: &Scene, language: Language, chart: bool) -> String {
    let (en, nb) = match scene.kind {
        _ if chart => ("Chart", "Diagram"),
        Kind::Flow => ("Flowchart", "Flytskjema"),
        Kind::Sequence => ("Sequence diagram", "Sekvensdiagram"),
        Kind::Pie => ("Pie chart", "Sektordiagram"),
        Kind::Gantt => ("Gantt chart", "Gantt-diagram"),
        Kind::XY => ("XY chart", "XY-diagram"),
    };
    let mut description = if language == Language::Bokmal { nb } else { en }.to_owned();
    for shape in &scene.shapes {
        let Shape::Text { label, on_fill, .. } = shape else {
            continue;
        };
        // The pie legend already includes the number printed on each slice.
        if label.trim().is_empty() || (scene.kind == Kind::Pie && *on_fill) {
            continue;
        }
        description.push_str(" · ");
        description.push_str(label.trim());
    }
    if let Some((end, _)) = description.char_indices().nth(512) {
        description.truncate(end);
        description.push('…');
    }
    description
}

pub(super) struct Media<'a> {
    images: HashMap<ImageSource, Picture>,
    diagrams: HashMap<String, Picture>,
    remote: Option<&'a dyn RemoteImages>,
    page_height: f64,
    stored: usize,
    drawing: usize,
    zip: Store,
}

impl<'a> Media<'a> {
    pub fn new(remote: Option<&'a dyn RemoteImages>, page_height: f64) -> Self {
        Self {
            images: HashMap::new(),
            diagrams: HashMap::new(),
            remote,
            page_height,
            stored: 0,
            drawing: 0,
            zip: Store::default(),
        }
    }

    pub fn finish(self, types: &mut String) -> (Store, Vec<PathBuf>) {
        if self.stored > 0 {
            types.push_str(r#"<Default Extension="png" ContentType="image/png"/>"#);
        }
        let sources = self
            .images
            .into_keys()
            .filter_map(|source| match source {
                ImageSource::Local(path) => Some(path),
                _ => None,
            })
            .collect();
        (self.zip, sources)
    }

    fn store(&mut self, png: &[u8], width: f64, height: f64) -> io::Result<Picture> {
        self.stored += 1;
        let id = self.stored;
        self.zip.add(&format!("word/media/image{id}.png"), png)?;
        Ok(Picture { id, width, height })
    }

    pub fn diagram(
        &mut self,
        settings: &Settings,
        scene: &std::sync::Arc<Scene>,
        spans: &[Span],
    ) -> io::Result<Picture> {
        let source: String = spans.iter().map(|s| s.text.as_str()).collect();
        if !spans.is_empty()
            && let Some(&picture) = self.diagrams.get(&source)
        {
            return Ok(picture);
        }
        // Render on light paper independently of the desktop theme. The
        // bitmap is oversampled and padded, so use its aspect ratio but
        // constrain the natural size to the scene's dimensions in points.
        let raster = paper::diagram_preview(settings, scene.clone()).map_err(Error::other)?;
        let [w, h] = raster.resolution().map(|pixels| pixels as f64);
        let scale = (scene.width / w).min(scene.height / h);
        let png = crate::mcp::png(&raster)?;
        let picture = self.store(&png, w * scale, h * scale)?;
        if !spans.is_empty() {
            self.diagrams.insert(source, picture);
        }
        Ok(picture)
    }

    pub fn image(&mut self, source: &ImageSource) -> io::Result<Picture> {
        if let Some(&picture) = self.images.get(source) {
            return Ok(picture);
        }
        let bitmap = match source {
            ImageSource::Local(path) => assets::load_local_image(path).map_err(|reason| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                Error::other(format!("{reason} · {name}"))
            })?.bitmap,
            // An immutable snapshot has no method for starting a download.
            ImageSource::Remote(url) => self.remote.and_then(|images| images.image(url)).ok_or_else(|| Error::other(tr(
                "Load external images in Preview and wait for them to appear before exporting to Word.",
                "Last inn eksterne bilder i forhåndsvisningen og vent til de vises før du eksporterer til Word.",
            )))?,
            ImageSource::Unavailable => return Err(Error::other(tr(
                "Check the image path and save the Markdown document before exporting to Word.",
                "Kontroller bildestien og lagre Markdown-dokumentet før du eksporterer til Word.",
            ))),
        };
        let picture = self.store(
            &assets::bitmap_png(&bitmap)?,
            bitmap.width() as f64,
            bitmap.height() as f64,
        )?;
        self.images.insert(source.clone(), picture);
        Ok(picture)
    }

    pub fn draw(
        &mut self,
        out: &mut String,
        rels: &mut Relationships,
        image: Picture,
        span: &Span,
        width: u32,
    ) {
        let (w, h) = span.image_size(
            image.width,
            image.height,
            width.max(1) as f64 / 20.,
            self.page_height,
        );
        let emu = |points: f64| (points * 12700.).round().max(1.) as u64;
        let (cx, cy) = (emu(w), emu(h));
        let id = image.id;
        rels.image(id);
        self.drawing += 1;
        let n = self.drawing;
        let alt = xml(span.text.trim());
        let decoration = if alt.is_empty() {
            r#"<a:extLst><a:ext uri="{C183D7F6-B498-43B3-948B-1728B52AA6E4}"><adec:decorative xmlns:adec="http://schemas.microsoft.com/office/drawing/2017/decorative" val="1"/></a:ext></a:extLst>"#
        } else {
            ""
        };
        out.push_str(&format!(r#"<w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">
<wp:extent cx="{cx}" cy="{cy}"/>
<wp:docPr id="{n}" name="Picture {n}" descr="{alt}">{decoration}</wp:docPr>
<wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr>
<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
<pic:pic><pic:nvPicPr><pic:cNvPr id="{n}" name="Picture {n}"/><pic:cNvPicPr/></pic:nvPicPr>
<pic:blipFill><a:blip r:embed="image{id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>
<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>
<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>
</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#));
    }
}
