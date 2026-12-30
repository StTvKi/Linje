use super::*;

fn row(ui: &mut egui::Ui, title: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    ui.add_space(4.);
    ui.label(egui::RichText::new(title).small().color(secondary_ink(ui)));
    ui.add(egui::Label::new(value).selectable(true).wrap());
}

pub(super) fn show(
    root: &mut egui::Ui,
    path: &Path,
    doc: &worker::Document,
    v: &mut View,
    info: &Deferred<Fields>,
    tech: &Deferred<Fields>,
) {
    let frame = egui::Frame::side_top_panel(&root.ctx().global_style()).inner_margin(12);
    let max = (root.available_width() * 0.58).clamp(220., 520.);
    chrome::Divider::Right.show(root, "pdf-info", frame, 320., 220. ..=max, |ui| {
        contents(ui, path, doc, v, info, tech);
    });
}

fn contents(
    ui: &mut egui::Ui,
    path: &Path,
    doc: &worker::Document,
    v: &mut View,
    info: &Deferred<Fields>,
    tech: &Deferred<Fields>,
) {
    ui.strong(tr("Document Info", "Dokumentinfo"));
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("pdf-properties")
        .show(ui, |ui| {
            properties(ui, path, doc, v, info, tech);
        });
}

fn properties(
    ui: &mut egui::Ui,
    path: &Path,
    doc: &worker::Document,
    v: &mut View,
    info: &Deferred<Fields>,
    tech: &Deferred<Fields>,
) {
    let data = info.value.as_ref().and_then(|r| r.as_ref().ok());
    let get = |key: &str| data.and_then(|m| m.get(key)).map_or("", String::as_str);
    ui.add_space(7.);
    if page_layout::disclosure_row(ui, tr("Document", "Dokument"), true, !v.file_closed).clicked() {
        v.file_closed = !v.file_closed
    }
    if !v.file_closed {
        row(ui, tr("File", "Fil"), &path.display().to_string());
        row(
            ui,
            tr("Size", "Størrelse"),
            &format!("{:.1} KiB", doc.bytes.len() as f64 / 1024.),
        );
        row(ui, tr("Pages", "Sider"), &doc.count.to_string());
        let s = v.sizes.get(&v.current).copied().unwrap_or(doc.first) * 25.4 / 72.;
        row(
            ui,
            tr("Current page", "Gjeldende side"),
            &format!("{:.1} × {:.1} mm", s.x, s.y),
        );
        row(ui, tr("PDF version", "PDF-versjon"), get("Version"));
        row(ui, tr("Created", "Opprettet"), &date(get("CreationDate")));
        row(ui, tr("Modified", "Endret"), &date(get("ModDate")));
    }
    ui.add_space(10.);
    if page_layout::disclosure_row(ui, "Metadata", true, !v.metadata_closed).clicked() {
        v.metadata_closed = !v.metadata_closed
    }
    if !v.metadata_closed {
        let mut empty = true;
        for (key, name) in [
            ("Title", tr("Title", "Tittel")),
            ("Author", tr("Author", "Forfatter")),
            ("Organization", tr("Organization", "Organisasjon")),
            ("Subject", tr("Subject", "Emne")),
            ("Keywords", tr("Keywords", "Nøkkelord")),
            ("Copyright", tr("Copyright", "Opphavsrett")),
            ("DocumentNumber", tr("Document number", "Dokumentnummer")),
            ("Revision", tr("Revision", "Revisjon")),
            ("Language", tr("Language", "Språk")),
            ("Creator", tr("Created with", "Opprettet med")),
            ("Producer", tr("PDF producer", "PDF-produsent")),
        ] {
            let val = get(key);
            row(ui, name, val);
            empty &= val.is_empty();
        }
        if empty {
            ui.label(match &info.value {
                None => tr("Loading…", "Laster…"),
                Some(Err(_)) => tr("Metadata unavailable.", "Metadata er utilgjengelige."),
                _ => tr("No metadata.", "Ingen metadata."),
            });
        }
    }
    ui.add_space(10.);
    if page_layout::disclosure_row(
        ui,
        tr("Technical Information", "Teknisk informasjon"),
        true,
        v.technical,
    )
    .clicked()
    {
        v.technical = !v.technical
    }
    if v.technical {
        match &tech.value {
            None => {
                ui.spinner();
            }
            Some(Err(_)) => {
                ui.label(tr(
                    "Could not read technical information.",
                    "Kunne ikke lese teknisk informasjon.",
                ));
            }
            Some(Ok(values)) => {
                for (key, title) in [
                    (
                        "Archive",
                        tr("Declared archive format", "Oppgitt arkivformat"),
                    ),
                    (
                        "GTS_PDFXVersion",
                        tr("Declared print format", "Oppgitt trykkformat"),
                    ),
                    ("Profile", tr("Output intent", "Utskriftsprofil")),
                    ("Bookmarks", tr("Bookmarks", "Bokmerker")),
                    ("Tagged", tr("Tagged PDF", "Tagget PDF")),
                    ("Embedded", tr("Embedded fonts", "Innebygde skrifttyper")),
                    (
                        "Missing",
                        tr("Fonts without embedding", "Skrifttyper uten innbygging"),
                    ),
                ] {
                    if let Some(v) = values.get(key) {
                        let text = match v.as_str() {
                            "true" => tr("Yes", "Ja"),
                            "false" => tr("No", "Nei"),
                            other => other,
                        };
                        row(ui, title, text)
                    }
                }
                ui.add_space(6.);
                ui.small(tr(
                    "Reported by the file. Conformance has not been validated.",
                    "Oppgitt i filen. Samsvar med standardene er ikke kontrollert.",
                ));
            }
        }
    }
}

fn date(value: &str) -> String {
    let raw = value.strip_prefix("D:").unwrap_or(value);
    if raw.len() >= 14 && raw.as_bytes()[..14].iter().all(u8::is_ascii_digit) {
        format!(
            "{}-{}-{} {}:{}:{}{}",
            &raw[..4],
            &raw[4..6],
            &raw[6..8],
            &raw[8..10],
            &raw[10..12],
            &raw[12..14],
            &raw[14..]
        )
    } else {
        value.to_owned()
    }
}
