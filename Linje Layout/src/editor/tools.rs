use super::*;

pub(super) fn hint_with_shortcut(
    menu: Option<&native::Menu>,
    action: Action,
    hint: &str,
) -> String {
    if let Some(menu) = menu {
        let keys = menu.shortcut(action);
        if !keys.is_empty() {
            return format!("{hint}  {keys}");
        }
    }
    hint.into()
}

impl Editor {
    pub(super) fn toolbar(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        use ark_desktop::toolbar::{self, Button};
        toolbar::top_panel(ctx, "toolbar").show(root, |ui| {
            ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                toolbar::tools_button(ui, &mut self.tools_open, &mut self.pdf_only);
                let shortcut = |editor: &Self, action| {
                    editor
                        .menu
                        .as_ref()
                        .map(|menu| menu.shortcut(action))
                        .filter(|key| !key.is_empty())
                };
                for (label, open, action) in [
                    (
                        tr("Navigator", "Navigator"),
                        self.outline_open,
                        Action::Outline,
                    ),
                    (tr("Styles", "Stiler"), self.values_open, Action::Values),
                ] {
                    let active = open && !self.pdf_only;
                    let button = if matches!(action, Action::Values) {
                        Button::Values(active)
                    } else {
                        Button::Outline(active)
                    };
                    if button
                        .show_caption(ui, label, shortcut(self, action), Some(active))
                        .clicked()
                    {
                        Self::report(self.perform(ctx, action));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ready = self.paper.issues.is_empty()
                        && self.paper.pending.is_none()
                        && (!self.paper.blocks.is_empty() || self.paper.pages > 1);
                    let cover = self.design.is_some();
                    let label = if cover {
                        tr("Export PDF Only", "Bare eksporter PDF")
                    } else {
                        tr("Export PDF", "Eksporter PDF")
                    };
                    let width = ui
                        .painter()
                        .layout_no_wrap(
                            label.into(),
                            egui::TextStyle::Button.resolve(ui.style()),
                            ui.visuals().text_color(),
                        )
                        .size()
                        .x
                        + 76.;
                    let (_, rect) = ui.allocate_space(vec2(width, toolbar::BUTTON_HEIGHT));
                    let menu = ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| {
                            if !ready {
                                ui.disable();
                            }
                            ark_desktop::page_layout::split_export(
                                ui,
                                rect,
                                label,
                                egui::RectAlign::BOTTOM_END,
                                &[
                                    (None, "PDF", "", Action::Export),
                                    (
                                        None,
                                        "PDF/A-2b",
                                        tr("Long-term archiving", "Langtidsarkivering"),
                                        Action::ExportArchive,
                                    ),
                                    (
                                        None,
                                        "PDF/X-4",
                                        tr("Professional printing", "Profesjonelt trykk"),
                                        Action::ExportPress,
                                    ),
                                    (
                                        Some(tr("One page", "Én side")),
                                        "PNG",
                                        tr("Text and graphics", "Tekst og grafikk"),
                                        Action::ExportPng,
                                    ),
                                    (
                                        None,
                                        "JPEG",
                                        tr("Photos", "Fotografier"),
                                        Action::ExportJpeg,
                                    ),
                                    (
                                        None,
                                        "WebP",
                                        tr("Lossless web image", "Tapsfritt nettbilde"),
                                        Action::ExportWebp,
                                    ),
                                    (
                                        None,
                                        "SVG",
                                        tr("Scalable graphics", "Skalerbar grafikk"),
                                        Action::ExportSvg,
                                    ),
                                ],
                            )
                        },
                    );
                    if !ready {
                        menu.response.on_hover_text(tr(
                            "Finish the property or fix any layout errors before exporting.",
                            "Fullfør egenskapen eller rett feil i oppsettet før du eksporterer.",
                        ));
                    }
                    if let Some(action) = menu.inner {
                        Self::report(self.perform(ctx, action));
                    }
                    ui.separator();
                    if Button::Find(self.find.open)
                        .show_caption(
                            ui,
                            tr("Find", "Finn"),
                            shortcut(self, Action::Find),
                            Some(self.find.open),
                        )
                        .clicked()
                    {
                        if self.find.open {
                            self.close_find(ctx);
                        } else {
                            Self::report(self.perform(ctx, Action::Find));
                        }
                    }
                    toolbar::views(ui, &mut self.split, &mut self.pdf_only);
                    if self.pdf_only {
                        self.find.open = false;
                    }
                });
            });
        });
    }

    pub(super) fn tools(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        let mut hint_now = None;
        let (owner, group) = self.selection();
        let kind = group.map(|i| self.outline[i - 1].kind);
        let row = group.filter(|_| kind == Some(source::Kind::Row));
        let layers = group.filter(|_| kind == Some(source::Kind::Layers));
        let divider = self
            .paper
            .blocks
            .iter()
            .any(|b| b.frame.line == owner && b.frame.line_style.is_some())
            .then_some(owner);
        let current_box = (self.explicit(owner) && divider.is_none()).then_some(owner);
        let defaults = owner
            .checked_sub(1)
            .and_then(|i| self.outline.get(i))
            .is_some_and(|l| l.kind == source::Kind::Defaults)
            .then_some(owner);
        // The pencil marks the object under the caret. Other tools are
        // shortcuts into that object, or its parent, not more selections.
        let primary = if divider.is_some() {
            Action::Divider
        } else if current_box.is_some() {
            Action::Add
        } else if row.is_some() {
            Action::Row
        } else if layers.is_some() {
            Action::Layers
        } else {
            Action::Defaults
        };
        let layout_target = current_box.or(divider).or(group);
        let mut command = None;
        let narrow = (self.values_open || self.outline_open) && root.available_width() < 970.;
        let (id, width, caption) = if narrow {
            ("compact-tools", 660., 970.)
        } else {
            ("tools", 275., 690.)
        };
        ark_desktop::sidebar::editor_tools(root, id, width, caption, |ui| {
            let tools = [
                (
                    Action::Defaults,
                    defaults,
                    tr("Defaults", "Standard"),
                    tr("Edit document settings", "Rediger dokumentinnstillinger"),
                ),
                (
                    Action::Add,
                    current_box,
                    if current_box.is_some() {
                        tr("Edit Box", "Endre boks")
                    } else {
                        tr("Box", "Boks")
                    },
                    if current_box.is_some() {
                        tr(
                            "Edit this box or add a neighbor",
                            "Rediger boksen eller legg til en ny",
                        )
                    } else {
                        tr("Insert a text box", "Sett inn en tekstboks")
                    },
                ),
                (
                    Action::Shape,
                    None,
                    tr("Shape", "Figur"),
                    tr(
                        "Insert a shape with an optional label",
                        "Sett inn en figur med valgfri tekst",
                    ),
                ),
                (
                    Action::Image,
                    None,
                    tr("Image", "Bilde"),
                    tr(
                        "Insert or replace an image, or repair an image link",
                        "Sett inn eller bytt bilde, eller reparer en bildekobling",
                    ),
                ),
                (
                    Action::Divider,
                    divider,
                    if divider.is_some() {
                        tr("Edit Line", "Endre linje")
                    } else {
                        tr("Line", "Linje")
                    },
                    if divider.is_some() {
                        tr(
                            "Change line color, thickness, style and position",
                            "Endre farge, tykkelse, stil og plassering av linjen",
                        )
                    } else if layers.is_some() {
                        tr(
                            "Add a line as the front layer",
                            "Legg til en linje i fremste lag",
                        )
                    } else {
                        tr(
                            "Insert a horizontal line between the margins",
                            "Sett inn en vannrett linje mellom margene",
                        )
                    },
                ),
                (
                    Action::Row,
                    row,
                    if row.is_some() {
                        tr("Edit Row", "Endre rad")
                    } else {
                        tr("Row", "Rad")
                    },
                    if row.is_some() {
                        tr(
                            "Edit the whole row, shared settings or a single box",
                            "Endre hele raden, fellesverdier eller en enkelt boks",
                        )
                    } else {
                        tr(
                            "Place independent boxes side by side",
                            "Plasser selvstendige bokser ved siden av hverandre",
                        )
                    },
                ),
                (
                    Action::Layers,
                    layers,
                    if layers.is_some() {
                        tr("Edit Layers", "Endre lag")
                    } else {
                        tr("Layers", "Lag")
                    },
                    if layers.is_some() {
                        tr(
                            "Edit the layer group, shared settings or a single layer",
                            "Endre laggruppen, fellesverdier eller ett lag",
                        )
                    } else {
                        tr(
                            "Stack boxes back to front",
                            "Plasser bokser oppå hverandre, bakerst først",
                        )
                    },
                ),
                (
                    Action::Columns,
                    current_box,
                    tr("Columns", "Spalter"),
                    tr(
                        "Flow one text through multiple columns",
                        "La én tekst flyte gjennom flere spalter",
                    ),
                ),
                (
                    Action::Geometry,
                    layout_target,
                    tr("Size & Position", "Mål og posisjon"),
                    tr(
                        "Set size, position and spacing",
                        "Velg størrelse, plassering og avstand",
                    ),
                ),
                (
                    Action::Appearance,
                    layout_target,
                    tr("Appearance", "Utseende"),
                    tr(
                        "Edit fill, shape, border and accent",
                        "Endre fyll, figur, kantlinje og aksent",
                    ),
                ),
                (
                    Action::Typography,
                    None,
                    tr("Type", "Skrift"),
                    tr(
                        "Fonts and sizes at the cursor. Right-click for document fonts",
                        "Skrift og størrelse ved markøren. Høyreklikk for skrift i hele dokumentet",
                    ),
                ),
            ];
            let size = ark_desktop::sidebar::rail_buttons(ui, tools.len());
            for (action, target, title, hint) in tools {
                if matches!(action, Action::Add | Action::Row | Action::Geometry) {
                    ark_desktop::sidebar::group(ui);
                }
                let button = egui::Button::new("").frame(false).min_size(size);
                let response = ui.add(button);
                if let Some(line) = target {
                    response.context_menu(|ui| {
                        let menu = if matches!(action, Action::Appearance | Action::Geometry)
                            && current_box.is_none()
                        {
                            primary
                        } else {
                            action
                        };
                        if let Some(cmd) = tool_menu(ui, menu, line, kind) {
                            command = Some(cmd);
                        }
                    });
                } else if action == Action::Typography {
                    response.context_menu(|ui| {
                        if ui
                            .button(tr("Document fonts…", "Skrift for dokumentet…"))
                            .clicked()
                        {
                            command = Some(Command::Edit(
                                self.defaults_line().unwrap_or(0),
                                actions::Edit::Typography,
                            ));
                            ui.close();
                        }
                    });
                }
                if response.clicked() {
                    if matches!(action, Action::Image | Action::Typography) {
                        command = Some(Command::Perform(action));
                    } else {
                        self.open_element(action, target);
                    }
                }
                let editing = target.is_some()
                    || (action == Action::Image
                        && self
                            .paper
                            .blocks
                            .iter()
                            .any(|b| b.frame.line == owner && b.frame.image.file.is_some()));
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{title}. {hint}"))
                });
                use ark_desktop::sidebar::{Icon, Mark};
                let icon = match action {
                    Action::Defaults => Icon::Defaults,
                    Action::Add => Icon::TextBox,
                    Action::Shape => Icon::Shapes,
                    Action::Geometry => Icon::Geometry,
                    Action::Appearance => Icon::Paint,
                    Action::Row => Icon::Row,
                    Action::Layers => Icon::Layers,
                    Action::Columns => Icon::Columns,
                    Action::Image => Icon::Image,
                    Action::Divider => Icon::Divider,
                    Action::Typography => Icon::Type,
                    _ => unreachable!(),
                };
                let mark = if editing && action == primary {
                    Mark::Edit
                } else if editing || matches!(action, Action::Defaults | Action::Typography) {
                    Mark::None
                } else {
                    Mark::Add
                };
                ark_desktop::sidebar::paint_button(ui, &response, icon, mark, title);
                // Insert shortcuts always insert, even over an Edit tool.
                let help = if target.is_some() {
                    format!(
                        "{} · {}",
                        hint,
                        tr("Right-click for quick actions", "Høyreklikk for hurtigvalg")
                    )
                } else {
                    hint_with_shortcut(self.menu.as_ref(), action, hint)
                };
                if response.hovered() {
                    hint_now = Some(help.clone());
                }
                response
                    .on_hover_text(help)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        });
        match command {
            Some(Command::Perform(Action::Add))
                if group.is_some() && group_insertion(&self.doc.text, self.line).is_none() =>
            {
                Self::report(Err(io::Error::other(tr(
                    "Close the current group before adding a box.",
                    "Avslutt gruppen før du legger til en boks.",
                ))));
            }
            Some(Command::Perform(a)) => Self::report(self.perform(ctx, a)),
            Some(Command::Edit(line, edit)) => Self::report(self.layout_edit(ctx, line, edit)),
            Some(Command::Jump(line)) => self.jump = Some(line),
            None => {}
        }
        if self.tool_hint != hint_now {
            self.tool_hint = hint_now;
            ctx.request_repaint();
        }
    }
}

enum Command {
    Perform(Action),
    Edit(usize, actions::Edit),
    Jump(usize),
}

fn tool_menu(
    ui: &mut Ui,
    action: Action,
    line: usize,
    group: Option<source::Kind>,
) -> Option<Command> {
    use actions::Edit;
    if matches!(
        action,
        Action::Add | Action::Divider | Action::Geometry | Action::Appearance
    ) {
        if action == Action::Add
            && ui
                .button(tr("Choose or replace image…", "Velg eller bytt bilde…"))
                .clicked()
        {
            ui.close();
            return Some(Command::Perform(Action::Image));
        }
        if action == Action::Divider
            && ui
                .button(tr("Insert new line", "Sett inn ny linje"))
                .clicked()
        {
            ui.close();
            return Some(Command::Perform(Action::Divider));
        }
        return actions::menu(ui, group, action == Action::Divider)
            .map(|edit| Command::Edit(line, edit));
    }
    let mut chosen = None;
    let mut property = |ui: &mut Ui, label: &str, key: &'static str, values: &[&'static str]| {
        ui.menu_button(label, |ui| {
            for &value in values {
                if ui.button(actions::choice(value)).clicked() {
                    chosen = Some(Command::Edit(line, Edit::Set(key, value)));
                }
            }
        });
    };
    let gaps = ["0", "2", "4", "5", "6", "8", "10", "12"];
    if matches!(action, Action::Defaults | Action::Row | Action::Layers) {
        property(ui, tr("Opacity", "Dekkevne"), "opacity", actions::OPACITIES);
    }
    match action {
        Action::Layers => {
            property(
                ui,
                tr("Box padding (mm)", "Innvendig marg (mm)"),
                "pad",
                actions::PADDING,
            );
            ui.separator();
            if ui.button(tr("Add layer", "Legg til lag")).clicked() {
                chosen = Some(Command::Perform(Action::Add));
            }
            if ui
                .button(tr("Add line layer", "Legg til linjelag"))
                .clicked()
            {
                chosen = Some(Command::Edit(line, Edit::LineLayer));
            }
            if ui.button(tr("Duplicate layers", "Dupliser lag")).clicked() {
                chosen = Some(Command::Edit(line, Edit::Duplicate));
            }
            if ui.button(tr("Go to layers", "Gå til lag")).clicked() {
                chosen = Some(Command::Jump(line));
            }
            ui.separator();
            if ui
                .button(tr("Insert new layers", "Sett inn nye lag"))
                .clicked()
            {
                chosen = Some(Command::Perform(Action::Layers));
            }
        }
        Action::Row => {
            property(
                ui,
                tr("Box gap (mm)", "Avstand mellom bokser (mm)"),
                "gap",
                &gaps,
            );
            property(
                ui,
                tr("Box padding (mm)", "Innvendig marg (mm)"),
                "pad",
                actions::PADDING,
            );
            property(
                ui,
                tr("Vertical align", "Loddrett justering"),
                "valign",
                &["top", "middle", "bottom"],
            );
            ui.separator();
            if ui
                .button(tr("Add box to row", "Legg til boks i raden"))
                .clicked()
            {
                chosen = Some(Command::Perform(Action::Add));
            }
            if ui.button(tr("Duplicate row", "Dupliser rad")).clicked() {
                chosen = Some(Command::Edit(line, Edit::Duplicate));
            }
            if ui.button(tr("Go to row", "Gå til rad")).clicked() {
                chosen = Some(Command::Jump(line));
            }
            ui.separator();
            if ui.button(tr("Insert new row", "Sett inn ny rad")).clicked() {
                chosen = Some(Command::Perform(Action::Row));
            }
        }
        Action::Columns => {
            property(
                ui,
                tr("Column gap (mm)", "Spalteavstand (mm)"),
                "gap",
                &gaps,
            );
            ui.separator();
            for n in ["1", "2", "3", "4", "5", "6"] {
                let label = if n == "1" {
                    tr("1 column", "1 spalte").to_owned()
                } else {
                    ark_desktop::tr_format!("{n} columns", "{n} spalter")
                };
                if ui.button(label).clicked() {
                    chosen = Some(Command::Edit(line, Edit::Set("columns", n)));
                }
            }
            ui.separator();
            if ui
                .button(tr("Insert two-column box", "Sett inn boks med to spalter"))
                .clicked()
            {
                chosen = Some(Command::Perform(Action::Columns));
            }
        }
        Action::Defaults => {
            let papers: Vec<_> = source::PAPERS.iter().map(|p| p.name).collect();
            property(ui, tr("Paper size", "Papirstørrelse"), "paper", &papers);
            property(
                ui,
                tr("Orientation", "Retning"),
                "orientation",
                source::ORIENTATIONS,
            );
            property(
                ui,
                tr("Page mode", "Sidemodus"),
                "mode",
                &["single", "flow"],
            );
            property(
                ui,
                tr("Margin (mm)", "Marg (mm)"),
                "margin",
                &["10", "12", "15", "16", "18", "20", "22", "25"],
            );
            property(
                ui,
                tr("Vertical space (mm)", "Loddrett avstand (mm)"),
                "space",
                &gaps,
            );
            if ui
                .button(tr("Shared values", "Stiler og verdier"))
                .clicked()
            {
                chosen = Some(Command::Perform(Action::Values));
            }
        }
        _ => unreachable!(),
    }
    if matches!(action, Action::Defaults | Action::Row | Action::Layers)
        && ui.button(tr("Typography…", "Typografi…")).clicked()
    {
        chosen = Some(Command::Edit(line, Edit::Typography));
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}
