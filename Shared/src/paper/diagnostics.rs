use super::*;
use crate::{document::DocumentStyle, markdown};
use eframe::egui;
use std::{env, fs, path::PathBuf, time::Instant};

const FONT_SAMPLE: &str = include_str!("../../tests/fixtures/font-audit.md");
const PROSE: &str = "En vanlig tekst med flere setninger, naturlig rytme og norske tegn. \
    Denne setningen gjør avsnittet langt nok til å brytes over flere linjer i forhåndsvisningen.";
const MIXED: &str = r#"
Under arbeid er både bilder, diagrammer og matematiske formler med i samme dokument.

![Linje Writer {width=144}](Writer.png)

```mermaid
flowchart LR
A[Start] --> B{Kontroll}
B --> C[Ferdig]
```

$$
\sum_{i=1}^n \frac{x_i}{\sqrt{2}}
$$

```rust
fn total(count: usize) -> usize { count + 1 }
```
"#;

fn document(style: DocumentStyle, text: String, structure: bool) -> Document {
    let settings = Settings {
        document_style: Some(style),
        title_page: crate::document::TitlePage {
            enabled: structure,
            ..Default::default()
        },
        contents: structure,
        ..Default::default()
    };
    Document::from_template(settings, text)
}

fn median(samples: &mut [f64]) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

#[cfg(target_os = "macos")]
fn resident_memory() -> (u64, u64) {
    // Layout and flavor from the macOS SDK's mach/task_info.h.
    #[repr(C, packed(4))]
    #[derive(Default)]
    struct TaskInfo {
        virtual_size: u64,
        resident_size: u64,
        resident_size_max: u64,
        user_time: [i32; 2],
        system_time: [i32; 2],
        policy: i32,
        suspend_count: i32,
    }
    const MACH_TASK_BASIC_INFO: i32 = 20;
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(task: u32, flavor: i32, info: *mut i32, count: *mut u32) -> i32;
    }
    let mut info = TaskInfo::default();
    let mut count = (size_of::<TaskInfo>() / size_of::<i32>()) as u32;
    // Query the current task using a writable C-layout buffer with its capacity in Mach words.
    let status = unsafe {
        task_info(
            mach_task_self_,
            MACH_TASK_BASIC_INFO,
            (&raw mut info).cast(),
            &mut count,
        )
    };
    assert_eq!(status, 0);
    (info.resident_size / 1024, info.resident_size_max / 1024)
}

fn edit_frame(ctx: &egui::Context, id: egui::Id, text: &mut String, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(500.0, 750.0),
        )),
        events,
        ..Default::default()
    };
    let _ = crate::desktop::test_frame(ctx, input, |root| {
        egui::CentralPanel::default().show(root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(text)
                        .id(id)
                        .font(egui::FontId::monospace(14.0)),
                );
            });
        });
    });
}

#[test]
#[ignore = "manual performance baseline in an optimized test binary"]
fn performance_baseline() {
    let table = "| Befaring | Identifikator | Måleverdi |\n| --- | --- | ---: |\n".to_owned()
        + &"| Ved inngangen til det eldste bygget | AB-23 | 1 250 |\n".repeat(18);
    let structured = (1..=84)
        .map(|n| format!("## Kapittel {n}\n\n{PROSE}\n\n"))
        .collect::<String>();
    let combined = (1..=12)
        .map(|n| format!("## Kontroll {n}\n\n{MIXED}\n{table}\n\n"))
        .collect::<String>();
    let cases = [
        (
            "short",
            document(DocumentStyle::Signature, PROSE.into(), false),
        ),
        (
            "long",
            document(
                DocumentStyle::Literary,
                format!("{PROSE}\n\n").repeat(450),
                false,
            ),
        ),
        (
            "structure",
            document(DocumentStyle::Corporate, structured, true),
        ),
        (
            "lists",
            document(
                DocumentStyle::Corporate,
                format!(
                    "Overview:\n\n{}\n",
                    "- Check the document before export.\n".repeat(64)
                )
                .repeat(16),
                false,
            ),
        ),
        (
            "tables",
            document(
                DocumentStyle::Technical,
                format!("{table}\n\n").repeat(28),
                false,
            ),
        ),
        (
            "editorial",
            document(
                DocumentStyle::Editorial,
                format!("# Dokumentasjon\n{combined}"),
                true,
            ),
        ),
    ];
    // Parsing needs a document location so the relative PNG resolves through the usual asset loader.
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/probe.md");
    let filter = env::var("ARK_PERF_CASE").ok();
    println!("case,chars,pages,edit_ms,parse_ms,pagination_ms,preview_ms,pdf_ms");
    for (name, doc) in &cases {
        if filter
            .as_deref()
            .is_some_and(|case| case != *name && case != "switch")
        {
            continue;
        }
        let ctx = egui::Context::default();
        let id = egui::Id::unique("benchmark-markdown");
        let mut timings = [[0.0; 7]; 5];
        let mut page_count = 0;
        for run in 0..=7 {
            let mut text = doc.text.clone();
            edit_frame(&ctx, id, &mut text, vec![]);
            ctx.memory_mut(|memory| memory.request_focus(id));
            let start = Instant::now();
            edit_frame(&ctx, id, &mut text, vec![egui::Event::Text(" ".into())]);
            let edit = start.elapsed();
            assert_eq!(text.len(), doc.text.len() + 1);
            let start = Instant::now();
            let blocks = crate::platform::pool(|| markdown::parse(&text, Some(&path)));
            let parse = start.elapsed();
            let start = Instant::now();
            let paper = Paper::compose(doc, &blocks, "9. des. 2026", None, None);
            let pagination = start.elapsed();
            page_count = paper.page_count();
            let start = Instant::now();
            let body = paper
                .position_for_source(0)
                .map_or(0, |position| position.page);
            std::hint::black_box(paper.preview(body, false, 1024));
            let preview = start.elapsed();
            let start = Instant::now();
            std::hint::black_box(paper.pdf().unwrap());
            let pdf = start.elapsed();
            if run > 0 {
                for (samples, elapsed) in timings
                    .iter_mut()
                    .zip([edit, parse, pagination, preview, pdf])
                {
                    samples[run - 1] = elapsed.as_secs_f64() * 1_000.0;
                }
            }
        }
        let [edit, parse, pagination, preview, pdf] =
            timings.each_mut().map(|samples| median(samples));
        println!(
            "{name},{},{page_count},{edit:.2},{parse:.2},{pagination:.2},{preview:.2},{pdf:.2}",
            doc.text.chars().count()
        );
    }
    #[cfg(target_os = "macos")]
    let (rss, peak) = resident_memory();
    #[cfg(target_os = "macos")]
    println!("before_switches rss_KiB={rss} peak_KiB={peak}");
    if filter.as_deref() == Some("switch") {
        for round in 1..=20 {
            for (_, doc) in &cases {
                let blocks = markdown::parse_shared(&doc.text, Some(&path));
                let paper = Paper::compose(doc, &blocks, "9. des. 2026", None, None);
                std::hint::black_box(paper.preview(0, false, 1024));
            }
            #[cfg(target_os = "macos")]
            if round % 5 == 0 {
                let (rss, peak) = resident_memory();
                println!(
                    "switches={} rss_KiB={rss} peak_KiB={peak}",
                    round * cases.len()
                );
            }
            #[cfg(windows)]
            println!("Finished round {round}");
        }
    }
}

#[test]
#[ignore = "manual inspection of fonts embedded by the local system fonts"]
fn export_font_samples() {
    let folder = PathBuf::from(
        env::var_os("ARK_FONT_SAMPLES").expect("Set ARK_FONT_SAMPLES to an output directory"),
    );
    fs::create_dir_all(&folder).unwrap();
    let blocks = markdown::parse_shared(FONT_SAMPLE, None);
    for style in DocumentStyle::ALL {
        let doc = document(style, FONT_SAMPLE.into(), false);
        let pdf = Paper::compose(&doc, &blocks, "", None, None).pdf().unwrap();
        fs::write(folder.join(format!("{}.pdf", style.label())), pdf).unwrap();
    }
    for (name, source) in [
        (
            "Signature-Math",
            "$$\n\\sum_{i=1}^{n} \\frac{x_i}{\\sqrt{2}} + \\int_0^1 x^2\n$$",
        ),
        ("Signature-Emoji", "🍎 🧑‍💻 ☺︎ ☺️"),
    ] {
        let blocks = markdown::parse_shared(source, None);
        let doc = document(DocumentStyle::Signature, source.into(), false);
        let pdf = Paper::compose(&doc, &blocks, "", None, None).pdf().unwrap();
        fs::write(folder.join(format!("{name}.pdf")), pdf).unwrap();
    }
}

#[test]
#[ignore = "manual comparison of document style output"]
fn export_style_samples() {
    let folder = PathBuf::from(env::var_os("ARK_STYLE_SAMPLES").expect("Set ARK_STYLE_SAMPLES"));
    fs::create_dir_all(&folder).unwrap();
    let mut doc = Document::pagination_sample();
    let blocks = markdown::parse_shared(&doc.text, None);
    for style in DocumentStyle::ALL {
        doc.settings.document_style = Some(style);
        let paper = Paper::compose(&doc, &blocks, "12 Dec 2026", None, Some("en"));
        let pdf = paper.pdf().unwrap();
        let mut pages = String::new();
        for page in 0..paper.page_count() {
            use std::fmt::Write;
            writeln!(
                pages,
                "=== PAGE {} ===\n{}",
                page + 1,
                crate::native::pdf_page_text(&pdf, page)
            )
            .unwrap();
        }
        fs::write(folder.join(format!("{}.txt", style.label())), pages).unwrap();
        fs::write(folder.join(format!("{}.pdf", style.label())), pdf).unwrap();
    }
}

#[test]
fn decision_with_return_arrow_survives_pdf_export_in_every_style() {
    let text = "```mermaid\nflowchart TD\nA[Start] --> B{Kontrollert?}\nB -->|Ja| C[Ferdig]\nB -->|Nei| D[Ny kontroll]\nD --> B\n```";
    let blocks = markdown::parse_shared(text, None);
    assert!(blocks.iter().any(|block| block.diagram().is_some()));
    for style in DocumentStyle::ALL {
        let doc = document(style, text.into(), false);
        let paper = Paper::compose(&doc, &blocks, "", None, None);
        assert_eq!(paper.page_count(), 1);
        let pdf = paper.pdf().unwrap();
        if let Some(folder) = env::var_os("ARK_FLOW_SAMPLES") {
            let folder = PathBuf::from(folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(format!("{}.pdf", style.label())), &pdf).unwrap();
        }
        let page = crate::native::pdf_page_text(&pdf, 0);
        for label in [
            "Start",
            "Kontrollert?",
            "Ja",
            "Nei",
            "Ny kontroll",
            "Ferdig",
        ] {
            assert!(page.contains(label), "{page}");
        }
    }
}
