use super::*;
use page_layout::panel_section;

pub(super) fn show(
    root: &mut egui::Ui,
    path: &Path,
    doc: &worker::Document,
    v: &mut View,
    info: &Deferred<Fields>,
    tech: &Deferred<Fields>,
    serial: u64,
) {
    let frame = egui::Frame::side_top_panel(&root.ctx().global_style()).inner_margin(12);
    let max = (root.available_width() * 0.58).clamp(220., 520.);
    chrome::Divider::Right.show(root, "pdf-info", frame, 320., 220. ..=max, |ui| {
        chrome::section(ui, tr("Document Info", "Dokumentinfo"));
        ui.separator();
        ui.add_space(4.);
        page_layout::panel_style(ui);
        egui::ScrollArea::vertical()
            .id_salt(("pdf-properties", serial))
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            })
            .show(ui, |ui| {
                properties(ui, path, doc, v, info, tech);
            });
    });
}

fn copy_menu(response: egui::Response, title: &str, value: &str) {
    response.context_menu(|ui| {
        if ui.button(title).clicked() {
            ui.ctx().copy_text(value.to_owned());
            ui.close();
        }
    });
}

// Align short properties, but give long labels and narrow panels the full width.
// The original PDF value stays available even when its display is abbreviated.
fn field(ui: &mut egui::Ui, title: &str, value: &str, original: &str) {
    if value.is_empty() {
        return;
    }
    let label = RichText::new(title).color(chrome::color("muted", ui.visuals().dark_mode));
    let text = egui::Label::new(value).selectable(true).wrap();
    let width = ui.available_width();
    let column = (width * 0.36).min(132.);
    let label_width = ui
        .painter()
        .layout_no_wrap(
            title.to_owned(),
            FontId::proportional(13.),
            secondary_ink(ui),
        )
        .size()
        .x;
    let r = if width >= 217. && label_width <= column {
        ui.horizontal_top(|ui| {
            let key = ui
                .vertical(|ui| {
                    ui.set_width(column);
                    ui.add(egui::Label::new(label).selectable(false))
                })
                .inner;
            ui.vertical(|ui| ui.add(text).labelled_by(key.id)).inner
        })
        .inner
    } else {
        let key = ui.add(egui::Label::new(label).selectable(false));
        ui.add_space(-4.);
        ui.add(text).labelled_by(key.id)
    };
    let r = if value == original {
        r
    } else {
        r.on_hover_text(original)
    };
    copy_menu(r, tr("Copy value", "Kopier verdi"), original);
}

fn row(ui: &mut egui::Ui, title: &str, value: &str) {
    field(ui, title, value, value)
}

fn file(ui: &mut egui::Ui, path: &Path) {
    let full = path.display().to_string();
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    let r = ui.add(
        egui::Label::new(RichText::new(name.as_ref()).heading())
            .selectable(true)
            .wrap(),
    );
    let copy = tr("Copy file path", "Kopier filbane");
    copy_menu(r.on_hover_text(&full), copy, &full);
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        ui.add_space(-4.);
        let directory = folder.display().to_string();
        let r = ui.add(
            egui::Label::new(RichText::new(directory).size(12.).color(secondary_ink(ui)))
                .truncate()
                .selectable(true),
        );
        copy_menu(r.on_hover_text(&full), copy, &full);
    }
    ui.separator();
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
    v.file_closed = !panel_section(ui, tr("Document", "Dokument"), !v.file_closed, |ui| {
        file(ui, path);
        let bytes = doc.bytes.len();
        field(
            ui,
            tr("File size", "Filstørrelse"),
            &file_size(bytes),
            &tr_format!("{bytes} bytes", "{bytes} byte"),
        );
        row(ui, tr("Pages", "Sider"), &doc.count.to_string());
        let s = v.sizes.get(&v.current).copied().unwrap_or(doc.first) * 25.4 / 72.;
        row(ui, tr("Page size", "Sideformat"), &page_size(s));
        row(ui, tr("PDF version", "PDF-versjon"), get("Version"));
        if !get("CreationDate").is_empty() || !get("ModDate").is_empty() {
            ui.separator();
            for (key, name) in [
                ("CreationDate", tr("Created", "Opprettet")),
                ("ModDate", tr("Modified", "Endret")),
            ] {
                field(ui, name, &date(get(key)), get(key));
            }
        }
    });
    v.metadata_closed = !panel_section(ui, "Metadata", !v.metadata_closed, |ui| {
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
            let display = match (key, val) {
                ("Language", "nb") => "Norsk bokmål",
                ("Language", "en") => "English",
                _ => val,
            };
            field(ui, name, display, val);
            empty &= val.is_empty();
        }
        if empty {
            page_layout::help(
                ui,
                match &info.value {
                    None => tr("Loading…", "Laster…"),
                    Some(Err(_)) => tr("Metadata unavailable.", "Metadata er utilgjengelige."),
                    _ => tr("No metadata.", "Ingen metadata."),
                },
            );
        }
    });
    v.technical = panel_section(
        ui,
        tr("Technical Information", "Teknisk informasjon"),
        v.technical,
        |ui| match &tech.value {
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
                    ("Bookmarks", tr("Bookmarks", "Bokmerker")),
                    ("Tagged", tr("Tagged PDF", "Tagget PDF")),
                    (
                        "Archive",
                        tr("Declared archive format", "Oppgitt arkivformat"),
                    ),
                    (
                        "GTS_PDFXVersion",
                        tr("Declared print format", "Oppgitt trykkformat"),
                    ),
                    ("Profile", tr("Output intent", "Utskriftsprofil")),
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
                for (key, title) in [
                    ("Embedded", tr("Embedded fonts", "Innebygde skrifttyper")),
                    (
                        "Missing",
                        tr("Fonts without embedding", "Skrifttyper uten innbygging"),
                    ),
                ] {
                    if let Some(names) = values.get(key).filter(|s| !s.is_empty()) {
                        ui.separator();
                        field(ui, title, &font_names(names), names);
                    }
                }
                ui.add_space(3.);
                page_layout::help(
                    ui,
                    tr(
                        "Reported by the file. Conformance has not been validated.",
                        "Oppgitt i filen. Samsvar med standardene er ikke kontrollert.",
                    ),
                );
            }
        },
    );
}

fn font_names(raw: &str) -> String {
    // A subset prefix is six uppercase ASCII letters followed by a plus.
    let names = raw
        .lines()
        .map(|s| match s.split_once('+') {
            Some((tag, name))
                if tag.len() == 6
                    && tag.bytes().all(|b| b.is_ascii_uppercase())
                    && !name.is_empty() =>
            {
                name
            }
            _ => s,
        })
        .collect::<std::collections::BTreeSet<_>>();
    names.into_iter().collect::<Vec<_>>().join("\n")
}

fn number(value: f64) -> String {
    let n = format!("{value:.1}");
    let n = n.trim_end_matches(".0");
    if locale::bokmal() {
        n.replace('.', ",")
    } else {
        n.to_owned()
    }
}

fn file_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KiB", number(bytes as f64 / 1024.))
    } else {
        format!("{} MiB", number(bytes as f64 / 1048576.))
    }
}

fn page_size(s: Vec2) -> String {
    let a4 = (s.round() == vec2(210., 297.)) || (s.round() == vec2(297., 210.));
    format!(
        "{}{} × {} mm",
        if a4 { "A4  ·  " } else { "" },
        number(s.x.into()),
        number(s.y.into())
    )
}

fn date(value: &str) -> String {
    let raw = value.strip_prefix("D:").unwrap_or(value);
    // PDF Info and XMP carry the same timestamp in different formats.
    let (iso, time, suffix) =
        if raw.len() >= 14 && raw.as_bytes()[..14].iter().all(u8::is_ascii_digit) {
            (
                format!("{}-{}-{}", &raw[..4], &raw[4..6], &raw[6..8]),
                format!("{}:{}", &raw[8..10], &raw[10..12]),
                &raw[14..],
            )
        } else if raw.len() >= 19
            && raw
                .bytes()
                .zip(b"####-##-##T##:##:##")
                .all(|(c, &expected)| {
                    if expected == b'#' {
                        c.is_ascii_digit()
                    } else {
                        c == expected
                    }
                })
        {
            (raw[..10].to_owned(), raw[11..16].to_owned(), &raw[19..])
        } else {
            return value.to_owned();
        };
    let zone = match suffix {
        "" => String::new(),
        "Z" => " UTC".to_owned(),
        z if z.starts_with(['+', '-']) => {
            format!(" {}", z.trim_end_matches('\'').replace('\'', ":"))
        }
        _ => return value.to_owned(),
    };
    format!("{}  {time}{zone}", locale::dates().display(&iso))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdf_reader_labels_preserve_distinct_fonts_and_unknown_dates() {
        assert_eq!(
            font_names(
                "AAAAAB+Baskerville\nAAAAAD+Baskerville\nAAAAAC+Baskerville-Italic\nOther+Name"
            ),
            "Baskerville\nBaskerville-Italic\nOther+Name"
        );
        assert_eq!(date("D:2026"), "D:2026");
        assert_eq!(date("2026-??-30T23:48:01Z"), "2026-??-30T23:48:01Z");
        assert_eq!(date("2026-12-30T23:48:01Z"), date("D:20261230234801Z"));
        assert!(date("D:20261230234801+01'00'").ends_with("23:48 +01:00"));
        assert!(date("D:20261230234801Z").ends_with("23:48 UTC"));
        assert_eq!(page_size(vec2(210., 297.)), "A4  ·  210 × 297 mm");
        assert_eq!(file_size(1024 * 1024 * 5), "5 MiB");
    }
}
