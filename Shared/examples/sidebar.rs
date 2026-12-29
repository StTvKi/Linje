//! Render the production icons without labels or other UI. Shared actions
//! occur twice so the sheet includes one entry per product and state.
use ark_desktop::sidebar::{
    Icon,
    Icon::*,
    Mark,
    Mark::{Add, Edit, None as Plain},
};
use ark_desktop::{capture_window, chrome, fonts};
use eframe::egui;

const COLUMNS: usize = 8;
const CELL: f32 = 64.;
const GRID: [(Icon, Mark); 43] = [
    (TextBox, Add),
    (Shapes, Add),
    (Geometry, Plain),
    (Paint, Plain),
    (Sum, Plain),
    (Search, Plain),
    (Diagram, Edit),
    (Unit, Plain),
    (PageBreak, Plain),
    (Layers, Add),
    (Task, Add),
    (Convert, Plain),
    (Columns, Add),
    (Type, Plain),
    (Table, Add),
    (Defaults, Edit),
    (Function, Plain),
    (Category, Add),
    (ColumnNames, Plain),
    (Footnote, Add),
    (Row, Edit),
    (Name, Plain),
    (Callout, Add),
    (Filter, Plain),
    (Math, Plain),
    (Divider, Edit),
    (Currency, Plain),
    (Sort, Plain),
    (TextBox, Edit),
    (Power, Plain),
    (Diagram, Add),
    (Code, Plain),
    (Layers, Edit),
    (Total, Plain),
    (Image, Add),
    (Row, Add),
    (Math, Edit),
    (Divider, Add),
    (Type, Plain),
    (Table, Edit),
    (Columns, Edit),
    (Link, Add),
    (Defaults, Plain),
];
struct Sheet {
    path: std::path::PathBuf,
    frame: u32,
}
impl eframe::App for Sheet {
    fn ui(&mut self, root: &mut eframe::egui::Ui, _: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        let ink = ctx.global_style().visuals.widgets.inactive.text_color();
        let paper = ctx.global_style().visuals.panel_fill;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(paper))
            .show(root, |ui| {
                for (i, (icon, mark)) in GRID.into_iter().enumerate() {
                    let pos = egui::pos2(
                        CELL * (0.5 + (i % COLUMNS) as f32),
                        CELL * (0.5 + (i / COLUMNS) as f32),
                    );
                    icon.paint(ui.painter(), pos, ink, mark, paper);
                }
            });
        if capture_window(ctx, &self.path, &mut self.frame) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().expect("expected output PNG path").into();
    let dark = args.next().is_some_and(|arg| arg == "--dark");
    let size = [
        CELL * COLUMNS as f32,
        CELL * GRID.len().div_ceil(COLUMNS) as f32,
    ];
    let mut options =
        ark_desktop::desktop::native_options(include_bytes!("../assets/Writer.png"), true).unwrap();
    options.viewport = options
        .viewport
        .with_min_inner_size(size)
        .with_inner_size(size);
    eframe::run_native(
        "Linje sidebar icons",
        options,
        Box::new(move |cc| {
            chrome::install(&cc.egui_ctx, dark);
            fonts::install_fonts(&cc.egui_ctx);
            Ok(Box::new(Sheet { path, frame: 0 }))
        }),
    )
    .unwrap()
}
