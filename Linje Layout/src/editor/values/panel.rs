use super::*;
use egui::{Button, Id, Key, Label, TextEdit};

pub(in crate::editor) enum Command {
    Select(usize),
    Color(usize, &'static str),
    Use(usize, &'static str, String),
    Apply(usize, String, Vec<String>),
    Open(Form),
    Save,
    Cancel,
}

enum Content {
    Value(String),
    Style {
        fields: Fields,
        target: Option<usize>,
        apply: bool,
    },
}

pub(in crate::editor) struct Form {
    definition: Option<usize>,
    uses: Vec<usize>,
    name: String,
    content: Content,
    error: Option<String>,
    pub(in crate::editor) id: u64,
    focus: bool,
    inputs: Vec<Id>,
}

fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.add(Label::new(chrome::status_text(ui, text)).wrap());
}

fn accent(ui: &Ui, text: &str) -> RichText {
    RichText::new(text).color(chrome::color("reference", ui.visuals().dark_mode))
}

fn color_button(ui: &mut Ui, value: &str) -> Option<&'static str> {
    let [r, g, b] = swatch(value)?;
    let button = Button::new("")
        .min_size(vec2(26., 24.))
        .fill(Color32::from_rgb(r, g, b))
        .stroke((1., chrome::secondary_ink(ui)));
    let menu = ark_desktop::toolbar::menu_button(ui, button, |ui| {
        let color = actions::palette(ui);
        if color.is_some() {
            ui.close();
        }
        color
    });
    let hint = ark_desktop::tr_format!("Change color · {value}", "Endre farge · {value}");
    menu.response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &hint));
    menu.response.on_hover_text(hint);
    menu.inner.flatten()
}

impl Form {
    fn open(definition: Option<usize>, uses: &[usize], name: &str, content: Content) -> Command {
        Command::Open(Self {
            definition,
            uses: uses.into(),
            name: name.trim_start_matches('$').into(),
            content,
            error: None,
            id: 0,
            focus: true,
            inputs: Vec::new(),
        })
    }

    pub(in crate::editor) fn focused(&self, ctx: &Context) -> bool {
        ctx.memory(|m| m.focused().is_some_and(|id| self.inputs.contains(&id)))
    }

    fn save(&self, text: &str) -> Result<String, String> {
        match &self.content {
            Content::Value(value) => {
                save_value(text, &self.name, value, self.definition, &self.uses)
            }
            Content::Style {
                fields,
                target,
                apply,
            } => {
                if let (true, Some(line)) = (*apply, *target) {
                    let keys = matching_keys(text, line, fields);
                    let linked = apply_style(text, line, self.name.trim(), &keys);
                    save_style(&linked, &self.name, fields, None, &[])
                } else {
                    save_style(text, &self.name, fields, self.definition, &self.uses)
                }
            }
        }
    }

    fn show(&mut self, ui: &mut Ui, catalog: &Catalog) -> Option<Command> {
        let new = self.definition.is_none();
        let style = matches!(self.content, Content::Style { .. });
        let link = new && !style && !self.uses.is_empty();
        let title = match (new, style) {
            (true, false) if link => {
                tr("Share existing settings", "Del eksisterende innstillinger")
            }
            (true, false) => tr("New value", "Ny verdi"),
            (false, false) => tr("Edit value", "Rediger verdi"),
            (true, true) => tr("New box style", "Ny boksstil"),
            (false, true) => tr("Edit box style", "Rediger boksstil"),
        };
        ui.strong(title);
        if link {
            note(
                ui,
                ark_desktop::tr_format!(
                    "Replace {} settings with this name on lines {}.",
                    "Erstatt {} innstillinger med dette navnet på linjene {}.",
                    self.uses.len(),
                    numbers(&self.uses)
                ),
            );
        } else if !new && !self.uses.is_empty() {
            note(
                ui,
                ark_desktop::tr_format!(
                    "Changes update {}.",
                    "Endringene påvirker {}.",
                    count(self.uses.len())
                ),
            );
        }
        let focused = self.focused(ui.ctx());
        let mut submit = focused && ui.input(|i| i.key_pressed(Key::Enter));
        let mut changed = false;
        self.inputs.clear();
        let mut field = |ui: &mut Ui, value: &mut String, hint: &str, focus: bool| {
            let mut out = TextEdit::singleline(value)
                .desired_width(f32::INFINITY)
                .hint_text(hint)
                .show(ui);
            let id = out.response.id;
            self.inputs.push(id);
            if self.focus && focus {
                out.response.request_focus();
                out.state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(0),
                    CCursor::new(value.chars().count()),
                )));
                out.state.store(ui.ctx(), id);
            }
            changed |= out.response.changed();
        };
        if style && new {
            note(
                ui,
                tr(
                    "Start the name with a capital letter, like Note or Page-Title.",
                    "Start navnet med stor bokstav, som Notat eller Side-Tittel.",
                ),
            );
        }
        ui.label(tr("Name", "Navn"));
        field(
            ui,
            &mut self.name,
            if style { "Note" } else { "brand" },
            new || style,
        );
        match &mut self.content {
            Content::Value(value) => {
                ui.label(tr("Value", "Verdi"));
                field(ui, value, "teal, 12, Avenir Next…", !new);
                ui.horizontal(|ui| {
                    ui.menu_button(tr("Pick a color", "Velg farge"), |ui| {
                        if let Some(color) = actions::palette(ui) {
                            *value = color.into();
                            ui.close();
                        }
                    });
                    ui.menu_button(tr("Font", "Skrift"), |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(280.)
                            .show(ui, |ui| {
                                for name in source::fonts::names() {
                                    if ui.button(name).clicked() {
                                        *value = name.into();
                                        ui.close();
                                    }
                                }
                            });
                    });
                });
            }
            Content::Style {
                fields,
                target,
                apply,
            } => {
                if let Some(line) = target {
                    ui.add(egui::Checkbox::new(
                        apply,
                        ark_desktop::tr_format!("Apply to Box · {line}", "Bruk på boks · {line}"),
                    ));
                    if *apply {
                        note(
                            ui,
                            tr(
                                "The style will replace matching settings on this box.",
                                "Stilen erstatter tilsvarende innstillinger i boksen.",
                            ),
                        );
                    }
                }
                let mut remove = None;
                for (i, (key, value)) in fields.iter_mut().enumerate() {
                    ui.push_id(key.as_str(), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(property_label(key));
                            if ui
                                .small_button("−")
                                .on_hover_text(tr("Remove property", "Fjern egenskap"))
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.menu_button("⏷", |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(280.)
                                    .show(ui, |ui| {
                                        for def in
                                            catalog.values.iter().filter(|def| def.fits(key, false))
                                        {
                                            if ui
                                                .button(format!("{} · {}", def.name, def.value))
                                                .clicked()
                                            {
                                                value.clone_from(&def.name);
                                                ui.close();
                                            }
                                        }
                                        for option in completion::Menu::style_choices(key) {
                                            if ui.button(actions::choice(option)).clicked() {
                                                *value = option.into();
                                                ui.close();
                                            }
                                        }
                                    });
                            })
                            .response
                            .on_hover_text(tr("Choose a value", "Velg en verdi"));
                            field(ui, value, tr("Value", "Verdi"), false);
                        });
                    });
                }
                if let Some(i) = remove {
                    fields.remove(i);
                }
                ui.menu_button(tr("+ Add property", "+ Legg til egenskap"), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(280.)
                        .show(ui, |ui| {
                            for &key in source::PROPERTIES {
                                if source::style_key(key)
                                    && !fields.iter().any(|(k, _)| k == key)
                                    && ui.button(property_label(key)).clicked()
                                {
                                    fields.push((key.into(), String::new()));
                                    ui.close();
                                }
                            }
                        });
                });
            }
        }
        self.focus = false;
        if changed {
            self.error = None;
        }
        if let Some(message) = &self.error {
            ui.add(
                Label::new(
                    RichText::new(message).color(chrome::color("error", ui.visuals().dark_mode)),
                )
                .wrap(),
            );
        }
        ui.add_space(4.);
        let cancel = ui
            .horizontal(|ui| {
                submit |= ui
                    .button(accent(
                        ui,
                        if link {
                            tr("Share", "Del")
                        } else if new {
                            tr("Create", "Opprett")
                        } else {
                            tr("Update", "Oppdater")
                        },
                    ))
                    .clicked();
                ui.button(tr("Cancel", "Avbryt")).clicked()
            })
            .inner;
        if cancel || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            return Some(Command::Cancel);
        }
        if submit && focused {
            // A transaction returns focus to the source in the same frame.
            // Do not deliver the field's keystrokes or paste a second time.
            use egui::Event;
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        Event::Key { .. }
                            | Event::Text(_)
                            | Event::Paste(_)
                            | Event::Cut
                            | Event::Ime(_)
                    )
                })
            });
        }
        submit.then_some(Command::Save)
    }
}

fn count(n: usize) -> String {
    match n {
        0 => tr("No uses", "Ikke i bruk").into(),
        1 => tr("1 use", "1 forekomst").into(),
        _ => ark_desktop::tr_format!("{n} uses", "{n} forekomster"),
    }
}

fn numbers(lines: &[usize]) -> String {
    lines
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn property_label(key: &str) -> String {
    match key {
        "ink" => tr("Text color", "Tekstfarge").into(),
        "pad" => tr("Padding", "Innvendig marg").into(),
        "font" => tr("Font size", "Skriftstørrelse").into(),
        "body" => tr("Body font", "Brødtekstskrift").into(),
        "headings" => tr("Heading font", "Overskriftsskrift").into(),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            ark_desktop::tr_format!("Heading {} size", "Størrelse på overskrift {}", &key[1..])
        }
        "anchor" => tr("Anchor", "Forankring").into(),
        "offset" => tr("Offset", "Forskyvning").into(),
        "opacity" => tr("Opacity", "Dekkevne").into(),
        "image alt" => tr("Alternative text", "Alternativ tekst").into(),
        "image decorative" => tr("Decorative image", "Dekorativt bilde").into(),
        "image height" => tr("Image height", "Bildehøyde").into(),
        "fill" => tr("Fill", "Fyll").into(),
        "line style" => tr("Line style", "Linjestil").into(),
        "fit" => tr("Fit", "Tilpasning").into(),
        "path" => tr("Path", "Bane").into(),
        "gradient" => tr("Gradient", "Fargeovergang").into(),
        "repeat" => tr("Repeat", "Gjentakelser").into(),
        "shape" => tr("Shape", "Figur").into(),
        "rotation" => tr("Rotation", "Rotasjon").into(),
        "text rotation" => tr("Text rotation", "Tekstrotasjon").into(),
        "text direction" => tr("Text direction", "Tekstretning").into(),
        "radius" => tr("Corner radius (mm)", "Hjørneradius (mm)").into(),
        "align" => tr("Align", "Justering").into(),
        "valign" => tr("Vertical alignment", "Loddrett justering").into(),
        "width" => tr("Width", "Bredde").into(),
        "height" => tr("Height", "Høyde").into(),
        "margin" => tr("Margin", "Marg").into(),
        "space" => tr("Space", "Loddrett avstand").into(),
        "columns" => tr("Columns", "Spalter").into(),
        "gap" => tr("Gap", "Mellomrom").into(),
        "weight" => tr("Weight", "Vekt").into(),
        "border" => tr("Border", "Ramme").into(),
        "border width" => tr("Border width", "Rammebredde").into(),
        "border style" => tr("Border style", "Rammestil").into(),
        "accent" => tr("Accent", "Utheving").into(),
        "accent width" => tr("Accent width", "Bredde på utheving").into(),
        "accent side" => tr("Accent side", "Side for utheving").into(),
        _ => format!("{}{}", key[..1].to_ascii_uppercase(), &key[1..]),
    }
}

fn entry(ui: &mut Ui, name: &str, line: usize, uses: &[usize], text: &str) -> Option<Command> {
    let mut action = None;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 75.).max(40.);
        ui.allocate_ui(vec2(width, 21.), |ui| {
            ui.set_min_width(width);
            ui.add(Label::new(RichText::new(name).strong()).truncate())
                .on_hover_text(name);
        });
        let button = Button::new(accent(ui, &count(uses.len())).size(12.)).frame(false);
        ark_desktop::toolbar::menu_button(ui, button, |ui| {
            if ui
                .button(ark_desktop::tr_format!(
                    "Definition · line {line}",
                    "Definisjon · linje {line}"
                ))
                .clicked()
            {
                action = Some(Command::Select(line));
            }
            if !uses.is_empty() {
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(260.)
                    .show(ui, |ui| {
                        for (i, raw) in text.lines().enumerate() {
                            if uses.binary_search(&(i + 1)).is_ok()
                                && ui.button(format!("{}   {}", i + 1, raw.trim())).clicked()
                            {
                                action = Some(Command::Select(i + 1));
                            }
                        }
                    });
            }
            if action.is_some() {
                ui.close();
            }
        })
        .response
        .on_hover_text(tr(
            "Show definition and uses in source",
            "Vis definisjon og bruk i kilden",
        ));
    });
    action
}

impl Editor {
    fn style_target(&self, owner: usize) -> String {
        let name = match self.outline.get(owner.wrapping_sub(1)).map(|e| e.kind) {
            Some(Kind::Box) => tr("Box", "Boks"),
            Some(Kind::Row) => tr("Row", "Rad"),
            Some(Kind::Layers) => tr("Layers", "Lag"),
            Some(Kind::Style) => tr("Style", "Stil"),
            _ => return tr("Document defaults", "Standardinnstillinger").to_owned(),
        };
        ark_desktop::tr_format!("{name} · line {owner}", "{name} · linje {owner}")
    }

    fn use_menu(
        &self,
        ui: &mut Ui,
        def: &source::values::Definition,
        is_box: bool,
    ) -> Option<Command> {
        // A document with shared values always has Defaults, including when
        // the current story is plain Markdown without a Box header.
        let mut action = None;
        ui.menu_button(tr("Use ⏷", "Bruk ⏷"), |ui| {
            let owner = self.owner();
            let owner = if owner > 0
                && matches!(
                    self.outline[owner - 1].kind,
                    Kind::Box | Kind::Row | Kind::Layers | Kind::Style | Kind::Defaults
                ) {
                owner
            } else {
                let Some(i) = self.outline.iter().position(|e| e.kind == Kind::Defaults) else {
                    return;
                };
                i + 1
            };
            let target = &self.outline[owner - 1];
            ui.strong(self.style_target(owner));
            let scope = completion::Scope::for_header(self, owner);
            let member = target.kind == Kind::Box && target.group.is_some();
            let mut any = false;
            egui::ScrollArea::vertical()
                .max_height(300.)
                .show(ui, |ui| {
                    for &key in source::PROPERTIES {
                        if scope.can_set(key)
                            && def.fits(key, member)
                            && (key != "line style" || !is_box)
                        {
                            any = true;
                            if ui.button(property_label(key)).clicked() {
                                action = Some(Command::Use(owner, key, def.name.clone()));
                                ui.close();
                            }
                        }
                    }
                    if !any {
                        ui.label(tr("No matching properties", "Ingen passende egenskaper"));
                    }
                });
        })
        .response
        .on_hover_text(tr(
            "Choose a property for this value",
            "Velg en egenskap for denne verdien",
        ));
        action
    }

    pub(in crate::editor) fn values_panel(&mut self, ui: &mut Ui) -> Option<Command> {
        let text = &self.doc.text;
        let catalog = self.value_catalog.get_or_init(|| Catalog::read(text));
        ui.spacing_mut().item_spacing = vec2(5., 5.);
        if let Some(form) = &mut self.value_form {
            return ui.push_id(form.id, |ui| form.show(ui, catalog)).inner;
        }
        let mut command = None;
        let ready = self.paper.pending.is_none() && self.paper.issues.is_empty();
        let owner = self.owner();
        let is_box = self.explicit(owner)
            && !self
                .paper
                .blocks
                .iter()
                .any(|b| b.frame.line == owner && b.frame.line_style.is_some());
        if !ready {
            note(
                ui,
                tr(
                    "Finish the layout or fix errors before making changes.",
                    "Fullfør oppsettet eller rett feil før du gjør endringer.",
                ),
            );
        }
        ui.weak(self.style_target(owner));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    ready,
                    Button::new(accent(ui, tr("+ New style", "+ Ny stil"))),
                )
                .clicked()
            {
                let fields = if is_box {
                    style_fields(text, owner)
                } else {
                    vec![]
                };
                let apply = is_box
                    && !catalog
                        .styles
                        .iter()
                        .any(|(_, name, _)| catalog.uses(name).contains(&owner));
                command = Some(Form::open(
                    None,
                    &[],
                    "",
                    Content::Style {
                        fields,
                        target: is_box.then_some(owner),
                        apply,
                    },
                ));
            }
            if ui
                .add_enabled(
                    ready,
                    Button::new(accent(ui, tr("+ New value", "+ Ny verdi"))),
                )
                .clicked()
            {
                command = Some(Form::open(None, &[], "", Content::Value(String::new())));
            }
        });
        if !catalog.styles.is_empty() {
            ui.separator();
            ui.strong(tr("Box styles", "Boksstiler"));
        }
        for (line, name, fields) in &catalog.styles {
            ui.push_id(*line, |ui| {
                let uses = catalog.uses(name);
                if let Some(action) = entry(ui, name, *line, uses, text) {
                    command = Some(action);
                }
                let summary = fields
                    .iter()
                    .map(|(k, v)| format!("{} {}", property_label(k), actions::choice(v)))
                    .collect::<Vec<_>>()
                    .join(" · ");
                ui.horizontal(|ui| {
                    for (key, value) in fields
                        .iter()
                        .filter(|(k, _)| matches!(k.as_str(), "fill" | "ink" | "accent" | "border"))
                    {
                        if let Ok(value) = catalog.values.resolve(value)
                            && let Some([r, g, b]) = swatch(value)
                        {
                            let (rect, response) =
                                ui.allocate_exact_size(vec2(14., 14.), egui::Sense::hover());
                            ui.painter().rect(
                                rect,
                                3,
                                Color32::from_rgb(r, g, b),
                                (1., chrome::secondary_ink(ui)),
                                StrokeKind::Inside,
                            );
                            response.on_hover_text(format!(
                                "{} · {}",
                                property_label(key),
                                actions::choice(value)
                            ));
                        }
                    }
                    ui.add(Label::new(chrome::status_text(ui, &summary)).truncate())
                        .on_hover_text(summary);
                });
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(ready, Button::new(tr("Edit", "Rediger")))
                        .clicked()
                    {
                        command = Some(Form::open(
                            Some(*line),
                            uses,
                            name,
                            Content::Style {
                                fields: fields.clone(),
                                target: None,
                                apply: false,
                            },
                        ));
                    }
                    ui.add_enabled_ui(ready && is_box, |ui| {
                        ui.menu_button(tr("Apply ⏷", "Bruk ⏷"), |ui| {
                            ui.strong(ark_desktop::tr_format!(
                                "Box · line {owner}",
                                "Boks · linje {owner}"
                            ));
                            let conflicts = matching_keys(text, owner, fields);
                            if conflicts.is_empty() {
                                if ui
                                    .button(ark_desktop::tr_format!("Apply {name}", "Bruk {name}"))
                                    .clicked()
                                {
                                    command = Some(Command::Apply(owner, name.clone(), vec![]));
                                }
                            } else {
                                ui.label(ark_desktop::tr_format!(
                                    "Local settings: {}",
                                    "Lokale innstillinger: {}",
                                    conflicts.join(", ")
                                ));
                                if ui
                                    .button(tr("Replace with style", "Erstatt med stil"))
                                    .clicked()
                                {
                                    command = Some(Command::Apply(owner, name.clone(), conflicts));
                                } else if ui
                                    .button(tr(
                                        "Keep local settings",
                                        "Behold lokale innstillinger",
                                    ))
                                    .clicked()
                                {
                                    command = Some(Command::Apply(owner, name.clone(), vec![]));
                                }
                            }
                            if command.is_some() {
                                ui.close();
                            }
                        });
                    });
                });
            });
        }
        if catalog.values.iter().next().is_some() {
            ui.separator();
            ui.strong(tr("Shared values", "Delte verdier"));
        }
        for def in catalog.values.iter() {
            ui.push_id(def.line, |ui| {
                let uses = catalog.uses(&def.name);
                if let Some(action) = entry(ui, &def.name, def.line, uses, text) {
                    command = Some(action);
                }
                ui.add_enabled_ui(ready, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(color) = color_button(ui, &def.value) {
                            command = Some(Command::Color(def.line, color));
                        }
                        let width = (ui.available_width() - 58.).max(36.);
                        if ui
                            .add_sized([width, 24.], Button::new(&def.value).truncate())
                            .on_hover_text(ark_desktop::tr_format!(
                                "Edit {} · {}",
                                "Rediger {} · {}",
                                def.name,
                                def.value
                            ))
                            .clicked()
                        {
                            command = Some(Form::open(
                                Some(def.line),
                                uses,
                                &def.name,
                                Content::Value(def.value.clone()),
                            ));
                        }
                        if let Some(action) = self.use_menu(ui, def, is_box) {
                            command = Some(action);
                        }
                    });
                });
            });
        }

        if !catalog.repeats.is_empty() {
            ui.add_space(7.);
            ui.separator();
            ui.strong(tr("Repeated Settings", "Gjentatte innstillinger"));
            for ((key, value), lines) in &catalog.repeats {
                ui.horizontal(|ui| {
                    let label = format!("{} · {value} × {}", property_label(key), lines.len());
                    let width = (ui.available_width() - 78.).max(40.);
                    ui.allocate_ui(vec2(width, 24.), |ui| {
                        ui.set_min_width(width);
                        ui.add(Label::new(&label).truncate()).on_hover_text(&label);
                    });
                    if ui
                        .add_enabled(ready, Button::new(tr("Share…", "Del…")))
                        .on_hover_text(ark_desktop::tr_format!(
                            "{label}\nLines {}",
                            "{label}\nLinjer {}",
                            numbers(lines)
                        ))
                        .clicked()
                    {
                        let base = key.replace(' ', "-");
                        let mut name = base.clone();
                        let mut n = 1;
                        while catalog.values.get(&format!("${name}")).is_some() {
                            n += 1;
                            name = format!("{base}-{n}");
                        }
                        command = Some(Form::open(
                            None,
                            lines,
                            &name,
                            Content::Value(value.clone()),
                        ));
                    }
                });
            }
        }
        command
    }

    pub(in crate::editor) fn edit_value(
        &mut self,
        ctx: &Context,
        command: Command,
    ) -> io::Result<()> {
        let text = &self.doc.text;
        let next = match command {
            Command::Select(line) => {
                self.jump = Some(line);
                if self.outline[line - 1].kind == Kind::Property {
                    self.select_inserted = Some(line);
                }
                return Ok(());
            }
            Command::Open(mut form) => {
                form.id = ctx.cumulative_pass_nr();
                self.completion = None;
                self.value_form = Some(form);
                return Ok(());
            }
            Command::Cancel => {
                self.value_form = None;
                return Ok(());
            }
            Command::Save => {
                let form = self.value_form.as_mut().unwrap();
                match form.save(text) {
                    Ok(next) => next,
                    Err(message) => {
                        form.error = Some(message);
                        return Ok(());
                    }
                }
            }
            Command::Color(line, color) => replace_values(text, &[line], color),
            Command::Use(line, key, name) => set_property(text, line, key, &name),
            Command::Apply(line, name, replace) => apply_style(text, line, &name, &replace),
        };
        let page = self.layout(&next);
        if let Some(issue) = page.issues.first() {
            if let Some(form) = &mut self.value_form {
                form.error = Some(issue.to_string());
                return Ok(());
            }
            return Err(io::Error::other(ark_desktop::tr_format!(
                "Layout unchanged. {issue}",
                "Oppsettet er uendret. {issue}"
            )));
        }
        self.value_form = None;
        self.transaction(ctx, next, page, None);
        Ok(())
    }
}
