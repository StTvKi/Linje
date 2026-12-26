//! Advisory checks on a finished print copy. Count placements, not image
//! resources. Keep the structural checks in check::verify unconditional.
use super::*;
use crate::tr_format;
use std::collections::BTreeSet;

const ADVISORY_PPI: u32 = 300;
const STREAM_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Default, Serialize)]
pub(super) struct Scan {
    image_placements: usize,
    minimum_ppi: Option<u32>,
    advisory_ppi: u32,
    low_ppi_pages: BTreeSet<u32>,
    incomplete_pages: BTreeSet<u32>,
    color_spaces: BTreeSet<&'static str>,
    transparency_pages: BTreeSet<u32>,
}

// Translation does not affect pixel density. The two columns give the
// physical lengths of the image's unit axes, including rotations and flips.
#[derive(Clone, Copy)]
struct Transform(f64, f64, f64, f64);

impl Transform {
    fn concat(self, matrix: &[Object]) -> Option<Self> {
        let [a, b, c, d, _, _] = matrix else {
            return None;
        };
        let (a, b, c, d) = (
            a.as_float_f64().ok()?,
            b.as_float_f64().ok()?,
            c.as_float_f64().ok()?,
            d.as_float_f64().ok()?,
        );
        let Self(x, y, u, v) = self;
        Some(Self(
            x * a + u * b,
            y * a + v * b,
            x * c + u * d,
            y * c + v * d,
        ))
    }
}

struct Reader<'a> {
    doc: &'a Document,
    report: Scan,
    page: u32,
    // Also bound repeated expansion of a small, deeply nested form.
    remaining: usize,
    forms: usize,
    profiles: std::collections::HashMap<lopdf::ObjectId, &'static str>,
}

pub(super) fn scan(doc: &Document) -> Scan {
    let mut reader = Reader {
        doc,
        report: Scan {
            advisory_ppi: ADVISORY_PPI,
            ..Default::default()
        },
        page: 0,
        remaining: 64 * 1024 * 1024,
        forms: 16384,
        profiles: Default::default(),
    };
    for (n, id) in doc.get_pages() {
        reader.page = n;
        if reader.page(id).is_none() {
            reader.report.incomplete_pages.insert(n);
        }
    }
    reader.report
}

impl Reader<'_> {
    fn page(&mut self, id: lopdf::ObjectId) -> Option<()> {
        let page = self.doc.get_dictionary(id).ok()?;
        let resources = check::inherited(self.doc, id, b"Resources")?
            .as_dict()
            .ok()?;
        let unit = if page.has(b"UserUnit") {
            page.get_deref(b"UserUnit", self.doc)
                .ok()?
                .as_float_f64()
                .ok()?
        } else {
            1.
        };
        let data = self
            .doc
            .get_page_content_with_limit(id, self.remaining.min(STREAM_LIMIT))
            .ok()?;
        self.content(resources, Transform(unit, 0., 0., unit), &data, 0)
    }

    fn content(
        &mut self,
        resources: &Dictionary,
        mut scale: Transform,
        data: &[u8],
        depth: usize,
    ) -> Option<()> {
        self.remaining = self.remaining.checked_sub(data.len())?;
        let mut stack = Vec::new();
        let doc = self.doc;
        let resource = |kind: &[u8], name: &[u8]| {
            resources
                .get_deref(kind, doc)
                .ok()?
                .as_dict()
                .ok()?
                .get_deref(name, doc)
                .ok()
        };
        for op in lopdf::content::Content::decode_strict(data)
            .ok()?
            .operations
        {
            let args = op.operands.as_slice();
            let name = || args.first()?.as_name().ok();
            match op.operator.as_str() {
                "q" => stack.push(scale),
                "Q" => scale = stack.pop()?,
                "cm" => scale = scale.concat(args)?,
                "Do" => {
                    let x = resource(b"XObject", name()?)?.as_stream().ok()?;
                    match x.dict.get_deref(b"Subtype", doc).ok()?.as_name().ok()? {
                        b"Image" => self.image(resources, &x.dict, scale)?,
                        b"Form" if depth < 16 => {
                            if x.dict
                                .get_deref(b"Group", doc)
                                .and_then(Object::as_dict)
                                .and_then(|group| group.get_deref(b"S", doc))
                                .and_then(Object::as_name)
                                .ok()
                                == Some(b"Transparency")
                            {
                                self.report.transparency_pages.insert(self.page);
                            }
                            self.forms = self.forms.checked_sub(1)?;
                            let matrix = if x.dict.has(b"Matrix") {
                                scale.concat(
                                    x.dict.get_deref(b"Matrix", doc).ok()?.as_array().ok()?,
                                )?
                            } else {
                                scale
                            };
                            let nested = if x.dict.has(b"Resources") {
                                x.dict.get_deref(b"Resources", doc).ok()?.as_dict().ok()?
                            } else {
                                resources
                            };
                            let bytes = x
                                .get_plain_content_with_limit(self.remaining.min(STREAM_LIMIT))
                                .ok()?;
                            self.content(nested, matrix, &bytes, depth + 1)?;
                        }
                        _ => return None,
                    }
                }
                "BI" => self.image(resources, &args.first()?.as_stream().ok()?.dict, scale)?,
                "gs" => {
                    let state = resource(b"ExtGState", name()?)?.as_dict().ok()?;
                    if [b"ca", b"CA"].iter().any(|k| {
                        state
                            .get_deref(*k, doc)
                            .and_then(Object::as_float_f64)
                            .is_ok_and(|v| v < 1.)
                    }) || (state.has(b"SMask")
                        && state
                            .get_deref(b"SMask", doc)
                            .and_then(Object::as_name)
                            .ok()
                            != Some(b"None"))
                    {
                        self.report.transparency_pages.insert(self.page);
                    }
                }
                "rg" | "RG" => {
                    self.report.color_spaces.insert("RGB");
                }
                "k" | "K" => {
                    self.report.color_spaces.insert("CMYK");
                }
                "g" | "G" => {
                    self.report.color_spaces.insert("Gray");
                }
                "cs" | "CS" => self.color(resources, args.first()?),
                "sh" => {
                    let shading = resource(b"Shading", name()?)?;
                    let dict = match shading {
                        Object::Stream(s) => &s.dict,
                        _ => shading.as_dict().ok()?,
                    };
                    self.color(resources, dict.get_deref(b"ColorSpace", doc).ok()?);
                }
                // Pattern tiles and glyph programs are outside this scan.
                "scn" | "SCN" if matches!(args.last(), Some(Object::Name(_))) => {
                    self.report.incomplete_pages.insert(self.page);
                }
                _ => {}
            }
        }
        stack.is_empty().then_some(())
    }

    // ICCBased with three components can describe RGB or Lab. Read the
    // profile signature once per stream rather than inferring it from /N.
    fn icc_space(&mut self, space: &Object) -> Option<&'static str> {
        let (id, object) = self.doc.dereference(space.as_array().ok()?.get(1)?).ok()?;
        let id = id?;
        if let Some(kind) = self.profiles.get(&id) {
            return Some(*kind);
        }
        if self.profiles.len() >= 64 {
            return None;
        }
        let stream = object.as_stream().ok()?;
        let bytes = stream.get_plain_content_with_limit(1024 * 1024).ok();
        let kind = match bytes.as_deref().and_then(|b| b.get(16..20)) {
            Some(b"RGB ") => "RGB",
            Some(b"CMYK") => "CMYK",
            Some(b"GRAY") => "Gray",
            Some(b"Lab ") => "Lab",
            _ => "ICCBased",
        };
        self.profiles.insert(id, kind);
        Some(kind)
    }

    fn color(&mut self, resources: &Dictionary, space: &Object) {
        let doc = self.doc;
        let space = space
            .as_name()
            .ok()
            .and_then(|name| {
                resources
                    .get_deref(b"ColorSpace", doc)
                    .ok()?
                    .as_dict()
                    .ok()?
                    .get_deref(name, doc)
                    .ok()
            })
            .unwrap_or(space);
        let kind = match space {
            Object::Name(name) => name.as_slice(),
            Object::Array(a) => a.first().and_then(|o| o.as_name().ok()).unwrap_or_default(),
            _ => b"",
        };
        let detected = match kind {
            b"RGB" | b"DeviceRGB" | b"CalRGB" => "RGB",
            b"CMYK" | b"DeviceCMYK" => "CMYK",
            b"G" | b"DeviceGray" | b"CalGray" => "Gray",
            b"ICCBased" => self.icc_space(space).unwrap_or("ICCBased"),
            b"Separation" => "Separation",
            b"DeviceN" => "DeviceN",
            b"Indexed" | b"I" => "Indexed",
            b"Lab" => "Lab",
            _ => "Other",
        };
        self.report.color_spaces.insert(detected);
    }

    fn image(&mut self, resources: &Dictionary, dict: &Dictionary, scale: Transform) -> Option<()> {
        let value = |key: &[u8], short: &[u8]| {
            dict.get_deref(key, self.doc)
                .or_else(|_| dict.get_deref(short, self.doc))
                .ok()
        };
        if value(b"ImageMask", b"IM").and_then(|v| v.as_bool().ok()) == Some(true) {
            return Some(());
        }
        let w = value(b"Width", b"W")?.as_i64().ok()?;
        let h = value(b"Height", b"H")?.as_i64().ok()?;
        let Transform(a, b, c, d) = scale;
        let (x, y) = (a.hypot(b), c.hypot(d));
        if w <= 0 || h <= 0 || !(x > 0. && y > 0. && x.is_finite() && y.is_finite()) {
            return None;
        }
        let ppi = ((w as f64 * 72. / x).min(h as f64 * 72. / y) + 1e-6).floor() as u32;
        let space = value(b"ColorSpace", b"CS");
        if let Some(space) = space {
            self.color(resources, space);
        }
        let report = &mut self.report;
        if dict.has(b"SMask") || dict.has(b"Mask") {
            report.transparency_pages.insert(self.page);
        }
        report.image_placements += 1;
        report.minimum_ppi = Some(report.minimum_ppi.unwrap_or(ppi).min(ppi));
        if ppi < ADVISORY_PPI {
            report.low_ppi_pages.insert(self.page);
        }
        Some(())
    }
}

fn list(items: impl Iterator<Item = impl ToString>) -> String {
    let mut names = Vec::new();
    for item in items {
        let item = clean(&item.to_string());
        if names.len() >= 5 || names.iter().map(String::len).sum::<usize>() + item.len() > 80 {
            names.push("…".to_owned());
            break;
        }
        names.push(item);
    }
    names.join(", ")
}

impl Scan {
    pub(super) fn message(
        &self,
        pages: usize,
        size: (f64, f64),
        profile: &str,
        fonts: &BTreeSet<String>,
    ) -> String {
        let (w, h) = (size.0 * 25.4 / 72., size.1 * 25.4 / 72.);
        let profile = if profile.chars().count() > 64 {
            format!("{}…", profile.chars().take(63).collect::<String>())
        } else {
            profile.to_owned()
        };
        let mut lines = vec![
            tr_format!(
                "Pages · {pages}   Trim · {w:.1} × {h:.1} mm",
                "Sider · {pages}   Ferdigformat · {w:.1} × {h:.1} mm"
            ),
            tr_format!(
                "CMYK output profile · {profile}",
                "CMYK-trykkprofil · {profile}"
            ),
        ];
        if !self.color_spaces.is_empty() {
            let colors = list(self.color_spaces.iter().map(|v| match *v {
                "Gray" => tr("Gray", "Gråtoner"),
                "Other" => tr("Other", "Annet"),
                s => s,
            }));
            lines.push(tr_format!(
                "Detected colour spaces · {colors}",
                "Registrerte fargerom · {colors}"
            ));
        }
        if !fonts.is_empty() {
            let names = fonts
                .iter()
                .map(|v| {
                    v.split_once('+')
                        .filter(|(prefix, _)| {
                            prefix.len() == 6 && prefix.bytes().all(|b| b.is_ascii_uppercase())
                        })
                        .map_or(v.as_str(), |(_, s)| s)
                })
                .collect::<BTreeSet<_>>();
            let font_list = list(names.iter());
            lines.push(tr_format!(
                "Embedded fonts · {font_list}",
                "Innebygde skrifttyper · {font_list}"
            ));
        } else {
            lines.push(tr("No font resources found.", "Fant ingen skriftressurser.").into());
        }
        if let Some(ppi) = self.minimum_ppi {
            let count = self.image_placements;
            lines.push(tr_format!(
                "Image placements · {count}   Lowest resolution · {ppi} ppi",
                "Bildeplasseringer · {count}   Laveste oppløsning · {ppi} ppi"
            ));
        } else if self.incomplete_pages.is_empty() {
            lines.push(tr("No raster images detected.", "Fant ingen rasterbilder.").into());
        }
        for (pages, note) in [
            (
                &self.low_ppi_pages,
                tr_format!(
                    "Below {ADVISORY_PPI} ppi. Check sharpness at print size.",
                    "Under {ADVISORY_PPI} ppi. Sjekk skarpheten i trykkstørrelse."
                ),
            ),
            (
                &self.incomplete_pages,
                tr(
                    "Partial scan. Check images and colours manually.",
                    "Ufullstendig kontroll. Sjekk bilder og farger manuelt.",
                )
                .into(),
            ),
            (
                &self.transparency_pages,
                tr("Check transparent areas.", "Sjekk gjennomsiktige områder.").into(),
            ),
        ] {
            if !pages.is_empty() {
                let label = if pages.len() == 1 {
                    tr("Page", "Side")
                } else {
                    tr("Pages", "Sider")
                };
                lines.push(format!("{label} {} · {note}", list(pages.iter())));
            }
        }
        lines.push(
            tr(
                "\nConfirm that the printer accepts colour-managed RGB and pages without bleed.",
                "\nAvklar med trykkeriet om de godtar fargestyrt RGB og sider uten utfall.",
            )
            .into(),
        );
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(content: &[u8]) -> Document {
        let mut doc = Document::new();
        let image = doc.add_object(Stream::new(
            dictionary! {
                "Subtype"=>"Image","Width"=>600, "Height"=>300, "ColorSpace"=>"DeviceRGB"
            },
            vec![],
        ));
        let form = doc.add_object(Stream::new(dictionary!{
            "Subtype"=>"Form", "Matrix"=>vec![2.into(),0.into(),0.into(),1.into(),0.into(),0.into()],
            "Resources"=>dictionary!{"XObject"=>dictionary!{"Pic"=>image}}
        },b"/Pic Do".to_vec()));
        let icc = doc.add_object(Stream::new(dictionary! {"N"=>3}, archive::SRGB.to_vec()));
        let stream = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
        let page = doc.add_object(dictionary! {
            "Type"=>"Page","Contents"=>stream,"Resources"=>dictionary!{
                "XObject"=>dictionary!{"Img"=>image,"Tile"=>form},
                "ColorSpace"=>dictionary!{"Profile"=>vec![Object::from("ICCBased"), icc.into()]},
                "ExtGState"=>dictionary!{"Alpha"=>dictionary!{"ca"=>0.5}}
            }
        });
        let pages =
            doc.add_object(dictionary! {"Type"=>"Pages","Kids"=>vec![page.into()],"Count"=>1});
        let catalog = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        doc.trailer.set("Root", catalog);
        doc
    }

    #[test]
    fn placements_use_the_printed_axes_and_restore_graphics_state() {
        let exact = scan(&fixture(b"q 0 144 -72 0 20 10 cm /Img Do Q"));
        assert_eq!(exact.minimum_ppi, Some(300));
        assert!(exact.low_ppi_pages.is_empty());
        let report = scan(&fixture(
            b"q 0 144 -72 0 20 10 cm /Img Do Q 144 0 0 -72 0 0 cm /Alpha gs /Tile Do",
        ));
        assert!(report.incomplete_pages.is_empty());
        assert_eq!(report.image_placements, 2);
        assert_eq!(report.minimum_ppi, Some(150));
        assert_eq!(report.low_ppi_pages, BTreeSet::from([1]));
        assert_eq!(report.transparency_pages, BTreeSet::from([1]));
        assert_eq!(report.color_spaces, BTreeSet::from(["RGB"]));
        let message = report.message(
            1,
            (210., 297.),
            "Trykk blå",
            &BTreeSet::from(["ABCDEF+Font".into()]),
        );
        assert!(
            message.contains("150 ppi")
                && message.contains("300 ppi")
                && message.contains("Font")
                && !message.contains("ABCDEF"),
            "{message}"
        );
    }

    #[test]
    fn unused_resources_and_unreadable_images_are_distinct() {
        assert_eq!(
            scan(&fixture(b"/Profile cs /Profile CS")).color_spaces,
            BTreeSet::from(["RGB"])
        );
        let report = scan(&fixture(b"0 1 0 1 k"));
        assert_eq!(report.minimum_ppi, None);
        assert_eq!(report.image_placements, 0);
        assert_eq!(report.color_spaces, BTreeSet::from(["CMYK"]));
        assert!(report.incomplete_pages.is_empty());
        for content in [b"/Missing Do".as_slice(), b"0 0 0 0 0 0 cm /Img Do", b"Q"] {
            assert_eq!(
                scan(&fixture(content)).incomplete_pages,
                BTreeSet::from([1])
            );
        }
    }

    #[test]
    fn inline_images_and_cyclic_forms_are_bounded() {
        let data = b"1 0 0 1 0 0 cm BI /W 1 /H 1 /BPC 8 /CS /RGB ID abc EI\n";
        assert_eq!(scan(&fixture(data)).minimum_ppi, Some(72));
        let mut doc = fixture(b"/Tile Do");
        let page = doc.get_pages()[&1];
        let resources = doc
            .get_dictionary(page)
            .unwrap()
            .get(b"Resources")
            .unwrap()
            .clone();
        let tile = resources
            .as_dict()
            .unwrap()
            .get(b"XObject")
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"Tile")
            .unwrap()
            .as_reference()
            .unwrap();
        let form = doc.get_object_mut(tile).unwrap().as_stream_mut().unwrap();
        form.dict.remove(b"Resources");
        form.set_plain_content(b"/Tile Do".to_vec());
        assert_eq!(scan(&doc).incomplete_pages, BTreeSet::from([1]));
    }
}
