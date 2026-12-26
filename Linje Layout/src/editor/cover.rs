use super::*;
use ark_desktop::{
    companion,
    document::DocumentStyle,
    native::{Dialog, SaveTarget},
};

pub(crate) struct Design {
    target: String,
    style: DocumentStyle,
    sheet: source::Page,
    directory: Option<PathBuf>,
    pending: Option<Dialog<io::Result<Option<SaveTarget>>>>,
}

impl Design {
    pub(crate) fn parse(mut args: impl Iterator<Item = std::ffi::OsString>) -> io::Result<Self> {
        let mut value = |choices: &[&str]| {
            args.next()
                .and_then(|s| s.into_string().ok())
                .filter(|s| choices.contains(&s.as_str()))
                .ok_or_else(|| {
                    io::Error::other(tr(
                        "Invalid cover request.",
                        "Ugyldig forespørsel om forside.",
                    ))
                })
        };
        let target = value(&["Linje Writer", "Linje Binder"])?;
        let paper = value(&["A4", "A5", "Letter"])?;
        let landscape = value(&["portrait", "landscape"])? == "landscape";
        let sheet = source::PAPERS
            .iter()
            .find(|p| p.name == paper)
            .ok_or_else(|| {
                io::Error::other(tr(
                    "Unknown cover paper.",
                    "Ukjent papirformat for forsiden.",
                ))
            })?
            .oriented(Some(landscape));
        let directory = args.next().filter(|p| !p.is_empty()).map(PathBuf::from);
        let style = match args.next() {
            None => DocumentStyle::Signature,
            Some(name) => DocumentStyle::ALL
                .into_iter()
                .find(|style| name == style.label())
                .ok_or_else(|| {
                    io::Error::other(tr("Unknown cover style.", "Ukjent forsidestil."))
                })?,
        };
        Ok(Self {
            target,
            style,
            sheet,
            directory,
            pending: None,
        })
    }
    fn direction(&self) -> &'static str {
        if self.sheet.width > self.sheet.height {
            "landscape"
        } else {
            "portrait"
        }
    }

    fn source(&self) -> String {
        use DocumentStyle::*;
        let template = match self.style {
            Contemporary => include_str!("../../templates/covers/Contemporary.layout"),
            Corporate => include_str!("../../templates/covers/Corporate.layout"),
            Editorial => include_str!("../../templates/covers/Editorial.layout"),
            Literary => include_str!("../../templates/covers/Literary.layout"),
            Technical => include_str!("../../templates/covers/Technical.layout"),
            Journal => include_str!("../../templates/covers/Journal.layout"),
            Signature | Classic | Modern | Hybrid | LegacyEditorial => {
                include_str!("../../templates/covers/Signature.layout")
            }
        };
        let text = values::set_property(template, 1, "paper", self.sheet.name);
        let text = values::set_property(&text, 1, "orientation", self.direction());
        // Each template is an editable A4 design. Scale its single starting
        // offset with the sheet. The remaining boxes flow after the title.
        let scale = self.sheet.height / source::Page::default().height;
        let start = source::structure::scan(&text).find_map(|line| {
            if line.kind != source::Kind::Property {
                return None;
            }
            let top = line
                .raw
                .trim()
                .strip_prefix("y:")?
                .trim()
                .parse::<f64>()
                .ok()?;
            Some((line.owner, top))
        });
        if let Some((header, top)) = start {
            values::set_property(&text, header, "y", &format!("{:.0}", top * scale))
        } else {
            text
        }
    }
    fn save(&self, doc: &Document, target: &SaveTarget) -> io::Result<file_io::Revision> {
        let paper = Paper::layout_at(
            &doc.text,
            doc.path.as_deref().or(doc.original.as_deref()),
            None,
        );
        if !self.fits(&paper) {
            return Err(io::Error::other(tr(
                "Use one page matching the requested paper and orientation.",
                "Bruk én side med riktig papirformat og retning.",
            )));
        }
        doc.write_pdf(target, || paper.pdf(&doc.name()))
    }
    fn fits(&self, paper: &Paper) -> bool {
        paper.pages == 1 && paper.sheet == self.sheet
    }
}
impl Editor {
    pub(crate) fn design(&mut self, ctx: &Context, design: Design) {
        let text = design.source();
        self.replace(
            ctx,
            Document {
                text: text.clone(),
                saved: text,
                ..Default::default()
            },
        );
        self.design = Some(design);
    }
    pub(super) fn cover_bar(&mut self, root: &mut eframe::egui::Ui) -> io::Result<()> {
        let ctx = &root.ctx().clone();
        let Some(design) = &mut self.design else {
            return Ok(());
        };
        if let Some(pending) = &design.pending {
            let Some(choice) = pending.take_result() else {
                return Ok(());
            };
            design.pending = None;
            if let Some(target) = choice? {
                if self.paper.pending.is_some() {
                    return Err(io::Error::other(tr(
                        "Finish the property before sending the cover.",
                        "Fullfør egenskapen før du sender forsiden.",
                    )));
                }
                let revision = design.save(&self.doc, &target)?;
                self.design = None;
                companion::send_cover(io::stdout().lock(), &target.path, &revision).map_err(|_| {
                    io::Error::other(ark_desktop::tr_format!("The cover was saved, but the connection closed. Choose Use PDF cover… and select {}.", "Forsiden ble lagret, men forbindelsen ble brutt. Velg Bruk PDF-forside… og velg {}.",target.path.display()))
                })?;
            }
            return Ok(());
        }
        let ready = design.fits(&self.paper)
            && self.paper.issues.is_empty()
            && self.paper.pending.is_none();
        egui::Panel::top("send-cover")
            .frame(chrome::bar_frame(ctx, 6))
            .show(root, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(ark_desktop::tr_format!("{} cover  ·  One {} {} page", "Forside i stilen {}  ·  Én side i {} {}",
                        design.style.label(),
                        design.sheet.name,
                        if design.sheet.width > design.sheet.height { tr("landscape", "liggende") } else { tr("portrait", "stående") }
                    ));
                    if ui
                        .add_enabled(
                            ready,
                            ark_desktop::chrome::primary(&ark_desktop::tr_format!("Save & Insert in {}…", "Lagre og sett inn i {}…",
                                design.target
                            )),
                        )
                        .clicked()
                    {
                        let dir = design
                            .directory
                            .clone()
                            .or_else(|| self.doc.path.as_deref()?.parent().map(Path::to_owned));
                        design.pending = Some(Dialog::show(ctx, move || {
                            native::save_panel_in(
                                "Cover.pdf",
                                native::SaveKind::Cover,
                                dir.as_deref(),
                            )
                            .map(SaveTarget::inspect)
                            .transpose()
                        }));
                    }
                    ui.label(chrome::status_text(
                        ui,
                        if design.target == "Linje Writer" {
                            tr("Choose a PDF location. Linje Writer will show the cover on page one.", "Velg hvor PDF-filen skal lagres. Linje Writer viser forsiden på første side.")
                        } else {
                            tr("Choose a PDF location. Review the cover in Binder before applying.", "Velg hvor PDF-filen skal lagres. Se gjennom forsiden i Binder før du bruker den.")
                        },
                    ));
                });
            });
        Ok(())
    }
}

#[test]
fn cover_templates_fit_all_requested_sheets() {
    use ark_desktop::{
        document::{PageLayout, PaperSize},
        native::Product,
    };
    let folder = std::env::temp_dir().join("Åpen mappe");
    let owner = folder.join("Kapittel 1.md");
    let mut templates = std::collections::HashSet::new();
    for style in DocumentStyle::ALL {
        for paper in PaperSize::ALL {
            for landscape in [false, true] {
                let layout = PageLayout {
                    paper,
                    landscape,
                    ..Default::default()
                };
                let args = companion::cover_arguments(Product::Linje, &layout, Some(&owner), style);
                let design = Design::parse(args.into_iter()).unwrap();
                assert_eq!(design.directory.as_ref(), Some(&folder));
                assert_eq!(design.style, style);
                let source = design.source();
                let layout = Paper::layout(&source);
                assert!(
                    layout.issues.is_empty(),
                    "{style:?} {paper:?} {landscape} {:?}",
                    layout.issues
                );
                assert!(design.fits(&layout));
                assert_eq!(layout.sheet.width > layout.sheet.height, landscape);
                assert_eq!(
                    layout.sheet.name,
                    if paper == PaperSize::Letter {
                        "Letter"
                    } else {
                        paper.label()
                    }
                );
                let title = &layout
                    .blocks
                    .iter()
                    .find(|b| b.frame.text.contains("Document title"))
                    .unwrap()
                    .frame;
                let (family, points, centered) = match style {
                    DocumentStyle::Contemporary => ("Georgia", 28., false),
                    DocumentStyle::Signature => ("Baskerville", 39., true),
                    DocumentStyle::Corporate => ("Helvetica Neue", 31., false),
                    DocumentStyle::Editorial => ("Baskerville", 47., false),
                    DocumentStyle::Literary => ("Palatino", 34., true),
                    DocumentStyle::Technical => ("Helvetica Neue", 31., false),
                    DocumentStyle::Journal => ("Times New Roman", 33., true),
                    _ => unreachable!(),
                };
                assert_eq!(title.body.name, family);
                assert_eq!(title.sizes.headings[0].unwrap_or(title.sizes.body), points);
                assert_eq!(title.align, if centered { 0.5 } else { 0. });
                assert!(layout.pdf("Cover").unwrap().starts_with(b"%PDF"));
                if paper == PaperSize::A4 && !landscape {
                    assert!(templates.insert(source));
                }
            }
        }
    }
    assert_eq!(templates.len(), DocumentStyle::ALL.len());
}

#[test]
fn cover_requests_keep_untitled_and_older_documents_usable() {
    use ark_desktop::{document::DocumentStyle::*, native::Product};
    for (style, template) in [
        (Classic, Signature),
        (Modern, Corporate),
        (LegacyEditorial, Editorial),
        (Hybrid, Signature),
        (Journal, Journal),
    ] {
        let args = companion::cover_arguments(Product::Studio, &Default::default(), None, style);
        let design = Design::parse(args.into_iter()).unwrap();
        assert_eq!(design.style, template);
        assert_eq!(design.target, "Linje Binder");
        assert!(design.directory.is_none());
    }
    let old = Design::parse(
        ["Linje Writer", "A4", "portrait", "Folder"]
            .into_iter()
            .map(Into::into),
    )
    .unwrap();
    assert_eq!(old.style, Signature);
    assert_eq!(old.directory.as_deref(), Some(Path::new("Folder")));
}

#[test]
fn confirmed_cover_replacement_uses_the_version_selected_in_the_save_panel() {
    use std::fs;
    let folder =
        std::env::temp_dir().join(format!("Linje Layout forside ø {}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let path = folder.join("Årets bok.pdf");
    let design = Design::parse(
        ["Linje Writer", "A4", "portrait"]
            .into_iter()
            .map(Into::into),
    )
    .unwrap();
    let mut doc = Document {
        text: design.source(),
        ..Default::default()
    };
    let select = || SaveTarget::inspect(path.clone()).unwrap();
    let new = select();
    fs::write(&path, b"existing").unwrap();
    assert!(design.save(&doc, &new).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"existing");
    let confirmed = select();
    let revision = design.save(&doc, &confirmed).unwrap();
    assert_eq!(file_io::revision(&path).unwrap(), revision);
    assert!(fs::read(&path).unwrap().starts_with(b"%PDF"));
    let stale = select();
    fs::write(&path, b"other app").unwrap();
    assert!(design.save(&doc, &stale).is_err());
    doc.text = doc.text.replace("portrait", "landscape");
    assert!(design.save(&doc, &select()).is_err());
    doc.text = design.source();
    let alias = folder.join("Original.layout");
    fs::hard_link(&path, &alias).unwrap();
    doc.original = Some(alias);
    assert!(design.save(&doc, &select()).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"other app");
    fs::remove_dir_all(folder).unwrap();
}
