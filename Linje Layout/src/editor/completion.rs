//! Complete only the layout fragment at the caret. The editor owns insertion and Undo.
use super::*;
use egui::{Id, Key, Modifiers};
use source::Kind;

impl Choice {
    fn text(&self) -> &str {
        self.named.as_deref().unwrap_or(self.label)
    }
}
struct Choice {
    named: Option<String>,
    label: &'static str,
    swatch: Option<source::Color>,
}

pub(super) struct Menu {
    from: usize,
    to: usize,
    pub(super) caret: usize,
    choices: Vec<Choice>,
    selected: usize,
    suffix: &'static str,
    prefix: &'static str,
    clicked: bool,
    scroll: bool,
}

use source::PROPERTIES;

#[derive(Default)]
pub(super) struct Scope {
    group: Option<Kind>,
    header: Option<Kind>,
    started: bool,
    story: bool,
    property: bool,
    used: Vec<String>,
}

impl Scope {
    fn at(before: &str) -> Option<Self> {
        let mut scope = Self::default();
        // Classify the current line even when the caret follows a newline or indent.
        let mut probe = String::from(before);
        probe.push_str("?:");
        let mut lines = source::lines(&probe).peekable();
        while let Some((kind, raw)) = lines.next() {
            if lines.peek().is_none() {
                scope.property = kind == Kind::Property;
                return (kind != Kind::Fenced).then_some(scope);
            }
            scope.started |= !raw.trim().trim_start_matches('\u{feff}').is_empty();
            scope.story |= matches!(
                kind,
                Kind::Row | Kind::Layers | Kind::Box | Kind::Legacy | Kind::Fenced
            ) || kind == Kind::Markdown && !raw.trim().is_empty();
            match kind {
                Kind::Row
                | Kind::Layers
                | Kind::Box
                | Kind::Legacy
                | Kind::Defaults
                | Kind::Style => {
                    if matches!(kind, Kind::Row | Kind::Layers) {
                        scope.group = Some(kind);
                    }
                    scope.header = Some(kind);
                    scope.used.clear();
                }
                Kind::EndBox => scope.header = Some(Kind::EndBox),
                Kind::EndRow | Kind::EndLayers => {
                    scope.group = None;
                    scope.header = None;
                }
                Kind::Property => {
                    if let Some((name, _)) = raw.split_once(':') {
                        scope.used.push(name.trim().to_ascii_lowercase());
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn valid_key(&self, key: &str) -> bool {
        let Some(header) = self.header else {
            return false;
        };
        if source::check_property(header, self.group, key).is_err() {
            return false;
        }
        !self.used.iter().any(|used| {
            (matches!(key, "image alt" | "image decorative")
                && matches!(used.as_str(), "image alt" | "image decorative"))
                || (key == "line style" && source::image_property(used))
                || (source::image_property(key) && used == "line style")
        })
    }

    fn include_following_keys(&mut self, text: &str, number: usize) {
        // An unfinished key can temporarily split a header. Exclude keys
        // below the caret as well as those already seen above it.
        for line in source::structure::scan_editing(text, Some(number))
            .skip(number)
            .take_while(|l| l.kind == Kind::Property)
        {
            if let Some((name, _)) = line.raw.split_once(':') {
                self.used.push(name.trim().to_ascii_lowercase());
            }
        }
    }

    // The Values panel may replace an existing property in place. Keep
    // the same header, divider and conflicting dimension rules as Tab.
    pub(super) fn for_header(editor: &Editor, line: usize) -> Self {
        let header = &editor.outline[line - 1];
        let mut scope = Self {
            header: Some(header.kind),
            group: header.group.map(|n| editor.outline[n - 1].kind),
            ..Default::default()
        };
        scope.include_following_keys(&editor.doc.text, line);
        scope
    }

    pub(super) fn can_set(&self, key: &str) -> bool {
        self.used.iter().any(|k| k == key) || self.allows(key)
    }

    fn allows(&self, key: &str) -> bool {
        if self.used.iter().any(|k| k == "line style")
            && !matches!(
                key,
                "fill"
                    | "opacity"
                    | "anchor"
                    | "offset"
                    | "width"
                    | "height"
                    | "size"
                    | "margin"
                    | "space"
                    | "at"
                    | "x"
                    | "y"
            )
        {
            return false;
        }
        self.valid_key(key)
            && !self.used.iter().any(|prev| {
                prev == key
                    || source::dimensions(prev)
                        .iter()
                        .any(|f| source::dimensions(key).contains(f))
            })
    }
}

// Keep a possible key out of the story only while this line is being
// edited. A blank line ends the property list, even inside a nested Box.
pub(super) fn pending_property(text: &str, number: usize) -> Option<usize> {
    let mut lines = text.split_inclusive('\n');
    let line = lines.nth(number.checked_sub(1)?)?;
    let key = line.trim().to_ascii_lowercase();
    if !line.starts_with(' ')
        || key.contains(':')
        || !PROPERTIES.iter().any(|k| k.starts_with(&key))
    {
        return None;
    }
    // Return in the middle of a header temporarily splits its properties.
    if key.is_empty()
        && !lines.next().is_some_and(|l| {
            l.trim_start().split_once(':').is_some_and(|(name, _)| {
                PROPERTIES.contains(&name.trim().to_ascii_lowercase().as_str())
            })
        })
    {
        return None;
    }
    let entry = source::structure::scan_editing(text, Some(number)).nth(number - 1)?;
    (entry.kind == Kind::Property
        && line.len() - line.trim_start_matches(' ').len() == entry.depth * 2)
        .then_some(number)
}

impl Menu {
    pub(super) fn suggest(text: &str, caret: usize, explicit: bool) -> Option<Self> {
        let byte = text
            .char_indices()
            .nth(caret)
            .map_or(text.len(), |(i, _)| i);
        let (before, after) = text.split_at(byte);
        let mut rest = after.split('\n').next()?;
        let line = before.rsplit('\n').next()?.trim_start_matches('\u{feff}');
        let size_field = line
            .split_once(':')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("size"));
        if !rest.trim().is_empty()
            && !explicit
            && !(size_field && rest.trim_start().starts_with(','))
        {
            return None;
        }
        if line.trim().is_empty() && !explicit {
            return None;
        }
        let mut scope = Scope::at(before)?;
        let mut suffix = "";
        let mut prefix = "";
        let part;
        let mut choices = Vec::new();
        let mut replace_value = false;
        let mut property_keys = false;
        let mut images = Vec::new();
        let mut shared = Vec::new();
        // The scanner recognizes known properties even when their indentation
        // is drawn by the editor. Only offer headers outside those fields.
        if (!scope.property && !line.starts_with(char::is_whitespace))
            || scope.group.is_some()
                && line.starts_with("  ")
                && (!line.starts_with("   ")
                    || line.trim_start().to_ascii_lowercase().starts_with("box "))
                && (line.trim_start().to_ascii_lowercase().starts_with("box ")
                    || ["box", "end box", "end row", "end layers"]
                        .iter()
                        .any(|s| s.starts_with(&line.trim().to_ascii_lowercase())))
        {
            part = line.trim_start();
            if !rest.trim().is_empty() {
                return None;
            }
            if !scope.started {
                choices.push("Defaults");
            }
            if !scope.story {
                choices.push("Style Notice");
            }
            choices.push("Box");
            if scope.group.is_none() {
                choices.extend(["Row", "Layers"]);
            } else if matches!(scope.header, Some(Kind::Box | Kind::EndBox)) {
                choices.push(if scope.group == Some(Kind::Layers) {
                    "End Layers"
                } else {
                    "End Row"
                });
            }
            if matches!(scope.header, Some(Kind::Box | Kind::Legacy)) {
                choices.push("End Box");
            }
            if scope.property && line.starts_with("  ") {
                property_keys = true;
            }
        } else if !scope.property {
            return None;
        } else if let Some((key, value)) = line.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            if matches!(key.as_str(), "height" | "size" | "line style")
                || source::image_property(&key)
            {
                scope.include_following_keys(text, 1 + before.matches('\n').count());
            }
            if !scope.valid_key(&key) {
                return None;
            }
            if source::values::supported(&key) && (explicit || value.trim_start().starts_with('$'))
            {
                let filter = value.trim_start().to_ascii_lowercase();
                let member = scope.header == Some(Kind::Box) && scope.group.is_some();
                for def in source::values::Values::read(text).iter() {
                    let name = def.name.to_ascii_lowercase();
                    if (explicit || name.starts_with(&filter) && name != filter)
                        && def.fits(&key, member)
                    {
                        shared.push(Choice {
                            label: "shared",
                            named: Some(def.name.clone()),
                            swatch: source::values::swatch(&def.value),
                        });
                    }
                }
            }
            // Complete just the active measurement. Use the parser's separator
            // so decimal commas in the other measurement remain intact.
            let mut size_pair = false;
            let mut size_height = false;
            let value = if size_field && (value.contains(',') || rest.contains(',')) {
                let pair = format!("{value}{rest}");
                let split = source::measurements(&pair).ok()?.0.len();
                size_pair = true;
                if split < value.len() {
                    size_height = true;
                    &value[split + 1..]
                } else {
                    rest = &rest[..split - value.len()];
                    value
                }
            } else if key == "widths" {
                rest = rest.split(',').next()?;
                value.rsplit(',').next()?
            } else {
                value
            };
            if value.is_empty() {
                prefix = " ";
            }
            part = value.trim_start();
            let divider = scope.used.iter().any(|k| k == "line style");
            match key.as_str() {
                _ if part.starts_with('$') => {}
                _ if key.starts_with('$') && scope.header == Some(Kind::Defaults) => {
                    choices.extend(source::COLORS.iter().map(|(n, _)| *n));
                }
                "image" => {
                    let here = before.matches('\n').count();
                    for (i, (kind, raw)) in source::lines(text).enumerate() {
                        if i != here
                            && kind == Kind::Property
                            && let Some((name, path)) = raw.split_once(':')
                            && name.trim().eq_ignore_ascii_case("image")
                            && !path.trim().is_empty()
                            && !images.contains(&path.trim())
                        {
                            images.push(path.trim());
                        }
                    }
                }
                "fill" | "ink" | "border" | "accent" => {
                    choices.extend(source::COLORS.iter().map(|(n, _)| *n));
                    choices.push(if key == "ink" { "auto" } else { "none" });
                }
                "body" | "headings" => {
                    let mut menu =
                        Self::fonts(part, rest, prefix, caret, explicit, key == "headings")?;
                    menu.choices.extend(shared);
                    return Some(menu);
                }
                key if source::TYPE_KEYS[1..].contains(&key) => choices.push("auto"),
                "path" => choices.extend([
                    "navy M 0 100 L 50 0 L 100 100 Z",
                    "teal M 0 50 C 30 0 70 100 100 50 L 100 100 L 0 100 Z",
                ]),
                "gradient" => choices.extend(["navy teal", "mist mint", "gold coral"]),
                "repeat" => choices.extend(["1, 1", "3, 1", "4, 4"]),
                "shape" => choices.extend(source::SHAPES.iter().map(|(name, _)| *name)),
                "rotation" | "text rotation" => {
                    if !explicit && part.replace(',', ".").parse::<f64>().is_ok() {
                        return None;
                    }
                    if key == "text rotation" {
                        choices.push("upright");
                    }
                    choices.extend_from_slice(actions::ROTATIONS);
                }
                "text direction" => choices.extend_from_slice(actions::DIRECTIONS),
                "border style" | "line style" => choices.extend_from_slice(actions::STROKES),
                "accent side" => choices.extend(["left", "right", "top", "bottom"]),
                "anchor" => choices.extend_from_slice(source::ANCHORS),
                "opacity" if explicit => choices.extend_from_slice(actions::OPACITIES),
                "offset" if explicit => choices.extend_from_slice(actions::OFFSETS),
                "image decorative" => choices.push("yes"),
                "fit" => choices.extend(["contain", "cover"]),
                "paper" => choices.extend(source::PAPERS.iter().map(|p| p.name)),
                "pdf language" => choices.extend_from_slice(&["en", "nb"]),
                "orientation" => choices.extend_from_slice(source::ORIENTATIONS),
                "mode" => choices.extend(["single", "flow"]),
                "align" => choices.extend(["left", "center", "right"]),
                "valign" => choices.extend(["top", "middle", "bottom"]),
                "columns" => choices.extend(["1", "2", "3", "4", "5", "6"]),
                "size" if !size_pair && explicit && divider => {
                    choices.extend(["auto, 0.5", "auto, 1", "80, auto"])
                }
                "size" if !size_pair && explicit => {
                    choices.extend(["auto, 50", "80, auto", "60, 30", "80, 40"])
                }
                "size" if !size_pair && !part.is_empty() => choices.push("auto, "),
                "size" | "width" | "height" | "pad" | "widths" | "image height"
                | "border width" | "accent width"
                    if explicit || !part.is_empty() =>
                {
                    choices.push("auto")
                }
                "weight" | "margin" | "space" | "gap" | "radius" | "font" | "x" | "y" | "at"
                    if explicit => {}
                _ => return None,
            }
            // Offer examples on demand. Never intercept Return after a number.
            if explicit && !part.starts_with('$') {
                choices.extend_from_slice(match key.as_str() {
                    "pad" => &actions::PADDING[1..],
                    "gap" | "space" | "radius" => &["0", "2", "4", "6", "8", "12"],
                    "margin" => &["10", "12", "16", "18", "20", "25"],
                    "weight" => &["1", "1.5", "2", "3"],
                    "widths" => &["1", "2", "3", "40mm", "25%", "50%"],
                    "width" if scope.group.is_some() && scope.header == Some(Kind::Box) => {
                        &["40mm", "25%", "50%"]
                    }
                    "height" if divider => actions::THICKNESSES,
                    "width" | "height" | "image height" => &["20", "40", "60", "80"],
                    "x" | "y" => &["0", "16", "18", "24"],
                    "at" => &["16, 16", "18, 18"],
                    "size" if size_height && divider => actions::THICKNESSES,
                    "size" if size_pair => &["20", "40", "60", "80"],
                    "border width" | "accent width" => &["0.5", "1", "2", "4"],
                    key if source::TYPE_KEYS.contains(&key) => {
                        &["10", "11", "12", "16", "20", "24", "30", "40"]
                    }
                    _ => &[],
                });
            }
            replace_value = explicit;
        } else {
            if let Some((tail, _)) = rest.split_once(':') {
                rest = tail;
                replace_value = true;
            } else if !rest.trim().is_empty() {
                return None;
            }
            part = line.trim_start();
            property_keys = true;
        }
        if property_keys {
            scope.include_following_keys(text, 1 + before.matches('\n').count());
            if !replace_value {
                suffix = ": ";
            }
            choices.extend(PROPERTIES.iter().copied().filter(|key| scope.allows(key)));
        }
        let filter = part.to_ascii_lowercase();
        let exact = choices.iter().any(|s| s.eq_ignore_ascii_case(&filter));
        if !explicit && exact && (!property_keys || filter == "box") {
            return None;
        }
        let mut choices: Vec<_> = choices
            .into_iter()
            .filter(|s| replace_value || s.to_ascii_lowercase().starts_with(&filter))
            .map(|label| Choice {
                named: None,
                label,
                swatch: source::COLORS
                    .iter()
                    .find(|(n, _)| *n == label)
                    .map(|(_, c)| *c),
            })
            .collect();
        choices.extend(shared);
        for path in images {
            if explicit
                || path.to_ascii_lowercase().starts_with(&filter)
                    && !path.eq_ignore_ascii_case(&filter)
            {
                choices.push(Choice {
                    label: "image",
                    named: Some(path.to_owned()),
                    swatch: None,
                });
            }
        }
        if filter.starts_with("box ") && !line.contains(':') {
            for (_, raw) in source::lines(before).filter(|(kind, _)| *kind == Kind::Style) {
                let name = format!("Box {}", raw.split_whitespace().nth(1)?);
                if name.to_ascii_lowercase().starts_with(&filter)
                    && (explicit || !name.eq_ignore_ascii_case(&filter))
                {
                    choices.push(Choice {
                        label: "Box",
                        named: Some(name),
                        swatch: None,
                    });
                }
            }
        }
        if choices.is_empty() {
            return None;
        }
        let selected = choices
            .iter()
            .position(|choice| choice.text().eq_ignore_ascii_case(&filter))
            .or_else(|| {
                // Tab reopens the whole palette. Focus the typed prefix
                // even when it is still an incomplete color name.
                choices
                    .iter()
                    .position(|choice| choice.swatch.is_some() && choice.label.starts_with(&filter))
            })
            .unwrap_or(0);
        Some(Self {
            from: caret - part.chars().count(),
            to: caret + rest.trim_end().chars().count(),
            caret,
            choices,
            selected,
            suffix,
            prefix,
            clicked: false,
            scroll: true,
        })
    }

    // Use the same palette, installed fonts, and measurements as Tab in a Style.
    pub(super) fn style_choices(key: &str) -> Vec<&'static str> {
        let line = format!("Style Sample\n  {key}: ");
        Self::suggest(&line, line.chars().count(), true)
            .into_iter()
            .flat_map(|menu| menu.choices)
            .map(|choice| choice.label)
            .collect()
    }

    fn fonts(
        part: &str,
        rest: &str,
        prefix: &'static str,
        caret: usize,
        explicit: bool,
        headings: bool,
    ) -> Option<Self> {
        let filter = part.to_lowercase();
        let auto = headings.then_some(("auto", "auto"));
        if !explicit && (headings && filter == "auto" || source::fonts::Family::parse(part).is_ok())
        {
            return None;
        }
        // Preserve familiar short prefixes, then show other prefixes and
        // matches inside names. Tab on an existing value opens the full list.
        let mut matches = Vec::new();
        for (key, name) in auto.into_iter().chain(source::fonts::entries()) {
            let rank = if key == filter || filter.is_empty() {
                0
            } else if key.starts_with(&filter) {
                if name == "auto" || source::fonts::LEGACY.iter().any(|f| f.name == name) {
                    1
                } else {
                    2
                }
            } else if key.contains(&filter) {
                3
            } else if explicit {
                4
            } else {
                continue;
            };
            matches.push((rank, name));
        }
        if !explicit {
            matches.sort_by_key(|&(rank, _)| rank);
        }
        let selected = matches
            .iter()
            .enumerate()
            .min_by_key(|(_, (rank, _))| rank)?
            .0;
        Some(Self {
            from: caret - part.chars().count(),
            to: caret + rest.trim_end().chars().count(),
            caret,
            choices: matches
                .into_iter()
                .map(|(_, label)| Choice {
                    label,
                    named: None,
                    swatch: None,
                })
                .collect(),
            selected,
            suffix: "",
            prefix,
            clicked: false,
            scroll: true,
        })
    }

    // Handle keys before TextEdit so arrows do not move the caret and Enter
    // cannot both select a suggestion and insert a newline.
    pub(super) fn input(slot: &mut Option<Self>, ctx: &Context, id: Id, text: &str) {
        let Some(mut state) = TextEditState::load(ctx, id) else {
            return;
        };
        let Some(range) = state.cursor.char_range() else {
            return;
        };
        let caret = range.primary.index.0;
        let focused = ctx.memory(|m| m.has_focus(id));
        if caret != range.secondary.index.0 || slot.as_ref().is_some_and(|m| m.caret != caret) {
            *slot = None;
            return;
        }
        let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if slot.is_none()
            && focused
            && ctx.input(|i| i.key_pressed(Key::Tab))
            && let Some(menu) = Self::suggest(text, caret, true)
            && key(Key::Tab)
        {
            *slot = Some(menu);
            return;
        }
        let Some(menu) = slot else { return };
        if menu.clicked || focused && (key(Key::Tab) || key(Key::Enter)) {
            let value = format!(
                "{}{}{}",
                menu.prefix,
                menu.choices[menu.selected].text(),
                if !PROPERTIES.contains(&menu.choices[menu.selected].label) {
                    ""
                } else {
                    menu.suffix
                }
            );
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(menu.from),
                CCursor::new(menu.to),
            )));
            state.store(ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.input_mut(|i| i.events.insert(0, egui::Event::Text(value)));
            *slot = None;
        } else if key(Key::Escape) {
            *slot = None;
            ctx.memory_mut(|m| m.request_focus(id));
        } else if focused {
            let n = menu.choices.len();
            if key(Key::ArrowDown) {
                menu.selected = (menu.selected + 1) % n;
                menu.scroll = true;
            } else if key(Key::ArrowUp) {
                menu.selected = (menu.selected + n - 1) % n;
                menu.scroll = true;
            }
        }
    }

    pub(super) fn show(&mut self, ctx: &Context, id: Id, cursor: egui::Rect) -> bool {
        ctx.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    tab: true,
                    vertical_arrows: true,
                    horizontal_arrows: true,
                    escape: true,
                },
            )
        });
        let height = (self.choices.len().min(7) * 25) as f32;
        let width = self
            .choices
            .iter()
            .map(Choice::text)
            .map(|s| s.chars().count() as f32 * 8. + 25.)
            .fold(182., f32::max)
            .min(390.);
        let below = cursor.bottom() + height + 45. < ctx.content_rect().bottom();
        let anchor = if below {
            cursor.left_bottom() + vec2(0., 3.)
        } else {
            cursor.left_top() - vec2(0., 3.)
        };
        let popup = egui::Area::new(id.with("completion"))
            .order(egui::Order::Foreground)
            .movable(false)
            .pivot(if below {
                egui::Align2::LEFT_TOP
            } else {
                egui::Align2::LEFT_BOTTOM
            })
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    egui::ScrollArea::vertical()
                        .max_height(height)
                        .show(ui, |ui| {
                            for (index, choice) in self.choices.iter().enumerate() {
                                let (r, response) =
                                    ui.allocate_exact_size(vec2(width, 25.), egui::Sense::click());
                                let active = index == self.selected;
                                if active && self.scroll {
                                    response.scroll_to_me(None);
                                }
                                if !ui.is_rect_visible(r) {
                                    continue;
                                }
                                let p = ui.painter();
                                let theme = chrome::theme(ui);
                                if active || response.hovered() {
                                    p.rect_filled(
                                        r,
                                        4,
                                        theme.color(if active { "selected" } else { "over" }),
                                    );
                                }
                                let left = r.left_center() + vec2(9., 0.);
                                if let Some([r, g, b]) = choice.swatch {
                                    p.rect(
                                        egui::Rect::from_center_size(
                                            left + vec2(7., 0.),
                                            vec2(15., 15.),
                                        ),
                                        4,
                                        Color32::from_rgb(r, g, b),
                                        Stroke::new(1_f32, theme.color("line")),
                                        StrokeKind::Inside,
                                    );
                                }
                                let indent = if choice.swatch.is_some() { 23. } else { 0. };
                                let text_rect = p.with_clip_rect(p.clip_rect().intersect(r)).text(
                                    left + vec2(indent, 0.),
                                    egui::Align2::LEFT_CENTER,
                                    choice.text(),
                                    FontId::monospace(13.),
                                    ui.visuals().text_color(),
                                );
                                if text_rect.right() > r.right() {
                                    response.clone().on_hover_text(choice.text());
                                }
                                if response.clicked() {
                                    self.selected = index;
                                    self.clicked = true;
                                    ctx.request_repaint();
                                }
                            }
                        });
                    if self.choices.len() > 7 {
                        ui.separator();
                        ui.label(chrome::status_text(
                            ui,
                            ark_desktop::tr_format!(
                                "{} of {}      Tab to apply",
                                "{} av {}      Tab for å bruke",
                                self.selected + 1,
                                self.choices.len()
                            ),
                        ));
                    }
                });
            });
        self.scroll = false;
        let inside = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .is_some_and(|p| popup.response.rect.contains(p))
        });
        self.clicked
            || inside
            || (ctx.memory(|m| m.has_focus(id)) && !ctx.input(|i| i.pointer.any_pressed()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(text: &str) -> Vec<&'static str> {
        Menu::suggest(text, text.chars().count(), text.ends_with(' '))
            .map(|m| m.choices.into_iter().map(|c| c.label).collect())
            .unwrap_or_default()
    }

    #[test]
    fn shared_values_are_filtered_by_key_and_scope() {
        let choices = |tail: &str| {
            let text = format!(
                "Defaults\n  $brand: blue\n  $large: 22\n  $type: Avenir Next\n  $half: 50%\n{tail}"
            );
            Menu::suggest(&text, text.chars().count(), false)
                .map(|m| {
                    m.choices
                        .into_iter()
                        .map(|c| c.text().to_owned())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        assert_eq!(choices("Box\n  fill: $b"), ["$brand"]);
        assert_eq!(choices("Style Card\n  h1: $"), ["$large"]);
        assert_eq!(choices("Box\n  headings: $"), ["$type"]);
        assert_eq!(choices("Row\n  Box\n    width: $"), ["$half", "$large"]);
        assert_eq!(choices("Box\n  width: $"), ["$large"]);
        assert!(choices("Box\n  fill: $brand").is_empty());
        assert!(choices("Box\n\n  fill: $").is_empty());
        assert!(choices("~~~\nBox\n  fill: $").is_empty());
    }

    #[test]
    fn property_suggestions_match_parser_header_rules() {
        for (header, end) in [
            ("Defaults", ""),
            ("Style Card", ""),
            ("Box", ""),
            ("Row", "\n  Box\nEnd Row"),
            ("Row\n  Box", "\nEnd Row"),
            ("Layers", "\n  Box\nEnd Layers"),
            ("Layers\n  Box", "\nEnd Layers"),
        ] {
            let indent = if header.contains('\n') { "    " } else { "  " };
            let start = format!("{header}\n{indent}");
            let choices = labels(&start);
            for (key, value) in [
                ("mode", "flow"),
                ("paper", "A4"),
                ("pdf title", "Book"),
                ("widths", "1"),
                ("weight", "2"),
                ("gap", "2"),
                ("anchor", "center"),
                ("offset", "1, 2"),
                ("at", "2, 3"),
                ("space", "1"),
                ("margin", "1"),
                ("columns", "2"),
                ("line style", "solid"),
                ("image", "photo.jpg"),
                ("fill", "blue"),
            ] {
                let src = format!("{start}{key}: {value}{end}");
                let (_, issues) = source::parse(&src);
                assert_eq!(
                    choices.contains(&key),
                    issues.is_empty(),
                    "{src} {issues:?}"
                );
            }
        }
    }

    #[test]
    fn dividers_and_images_are_mutually_exclusive_in_both_directions() {
        for key in [
            "image",
            "image height",
            "image alt",
            "image decorative",
            "fit",
        ] {
            assert!(!labels("Box\n  line style: solid\n  ").contains(&key));
            assert!(!labels(&format!("Box\n  {key}: value\n  ")).contains(&"line style"));
        }
        let start = "Box\n  line style: ";
        let full = format!("{start}\n  image: x.png");
        assert!(Menu::suggest(&full, start.len(), true).is_none());
    }

    #[test]
    fn every_property_is_reachable_and_replacements_stay_in_their_field() {
        let headers = [
            "Defaults",
            "Style Card",
            "Row",
            "Box",
            "Row\n  Box",
            "Layers",
            "Layers\n  Box",
        ];
        for &key in PROPERTIES {
            let mut found = false;
            for header in headers {
                let pad = if header.contains('\n') { "    " } else { "  " };
                let src = format!("{header}\n{pad}");
                if labels(&src).contains(&key) {
                    found = true;
                    let src = format!("{src}{key}: ");
                    if key.starts_with("pdf ") && key != "pdf language" {
                        assert_eq!(header, "Defaults");
                        assert!(
                            labels(&src).is_empty(),
                            "Free text must not suggest a value"
                        );
                    } else if key == "image alt" {
                        assert!(header.ends_with("Box"));
                        assert!(labels(&src).is_empty(), "Descriptions are free text");
                    } else if key != "image" {
                        assert!(!labels(&src).is_empty(), "{src}");
                    }
                }
            }
            assert!(found, "Missing {key}");
        }
        assert!(labels("Box\n  image decorative: ").contains(&"yes"));
        assert!(!labels("Box\n  image alt: Tree\n  ").contains(&"image decorative"));
        assert!(!labels("Box\n  image decorative: yes\n  ").contains(&"image alt"));
        assert!(labels("Row\n  ").contains(&"Box"));
        assert!(labels("Row\n  Box\n    width: ").contains(&"50%"));
        assert!(!labels("Box\n  width: ").contains(&"50%"));
        assert!(labels("Intro\nSt").is_empty());
        assert!(labels("Box\n  paper: ").is_empty());
        assert!(labels("Box\n  font: 1").is_empty());
        assert!(labels("Box\n  rotation: 1").is_empty());
        let before = "Row\n  Box\n    ";
        let src = format!("{before}\n    weight: 2\n    border: navy\n\n    Text");
        let m = Menu::suggest(&src, before.len(), true).unwrap();
        assert!(
            m.choices
                .iter()
                .all(|c| !matches!(c.label, "size" | "weight" | "width" | "border"))
        );
        let src = "Box\n  image: photos/Øya.jpg\n\nCaption\nBox\n  image: ph";
        let m = Menu::suggest(src, src.chars().count(), false).unwrap();
        assert_eq!(m.choices[0].text(), "photos/Øya.jpg");
        for (left, right, field) in [
            ("Row\n  widths: 2, a", "uto, 30mm", "auto"),
            ("Box\n  ro", "tation: -15", "rotation"),
        ] {
            let text = format!("{left}{right}");
            let m = Menu::suggest(&text, left.len(), true).unwrap();
            assert_eq!(&text[m.from..m.to], field);
            assert_eq!(m.suffix, "");
        }
    }

    #[test]
    fn layer_properties_and_boundaries_stay_in_scope() {
        assert!(labels("Lay").contains(&"Layers"));
        let keys = labels("Layers\n  Box\n    ");
        for k in [
            "anchor",
            "offset",
            "opacity",
            "width",
            "columns",
            "line style",
        ] {
            assert!(keys.contains(&k));
        }
        for k in ["weight", "widths", "at"] {
            assert!(!keys.contains(&k));
        }
        assert!(!labels("Layers\n  ").contains(&"gap"));
        assert_eq!(labels("Layers\n  Box\n    anchor: "), source::ANCHORS);
        assert_eq!(labels("Layers\n  Box\n\n    Label\nEnd L"), ["End Layers"]);
        assert!(!labels("Row\n  Box\n    ").contains(&"anchor"));
        assert!(labels("Box\n  opacity: ").contains(&"70%"));
        assert!(labels("~~~\nLay").is_empty());
    }

    #[test]
    fn page_options_are_global_and_shapes_follow_the_catalog() {
        assert!(labels("Defaults\n  paper: ").contains(&"Letter"));
        assert_eq!(
            labels("Defaults\n  orientation: "),
            ["portrait", "landscape"]
        );
        for header in ["Box", "Row", "Style Badge"] {
            let keys = labels(&format!("{header}\n  "));
            assert!(!keys.contains(&"paper") && !keys.contains(&"orientation"));
            for key in ["shape", "rotation", "text rotation", "text direction"] {
                assert!(keys.contains(&key));
            }
        }
        assert_eq!(labels("Box\n  shape: t"), ["triangle"]);
        assert_eq!(labels("Box\n  shape: a"), ["arrow"]);
        assert_eq!(labels("Box\n  shape: s"), ["star"]);
        assert_eq!(labels("Box\n  text direction: v"), ["vertical"]);
        assert_eq!(labels("Box\n  text rotation: u"), ["upright"]);
        assert!(labels("Box\n  rotation: ").contains(&"-90"));
    }
    #[test]
    fn styles_and_media_follow_their_source_scope() {
        let src = "Style Notice\n  ink: blue\nRow\n  Box N";
        let m = Menu::suggest(src, src.len(), false).unwrap();
        assert_eq!(m.choices[0].text(), "Box Notice");
        assert_eq!(labels("Defaults\n  mode: "), ["single", "flow"]);
        assert_eq!(labels("Row\n  Box\n    fit: "), ["contain", "cover"]);
        assert!(!labels("Style Notice\n  ").contains(&"height"));
        assert!(!labels("Defaults\n  ").contains(&"image"));
    }
    #[test]
    fn suggestions_follow_layout_scope_and_fences() {
        assert_eq!(labels("De"), ["Defaults"]);
        assert_eq!(labels("Row\nBox\nText\nE"), ["End Row", "End Box"]);
        assert_eq!(labels("Box\nText\nEn"), ["End Box"]);
        assert_eq!(labels("Row\nBox\nEnd Box\nE"), ["End Row"]);
        assert!(labels("Box\nEnd Box\nE").is_empty());
        assert!(labels("Row\nBox\nEnd Row\nE").is_empty());
        assert_eq!(labels("~~~\nBox\n  fi"), Vec::<&str>::new());
        assert!(labels("Box\n\n  fi").is_empty());
        assert!(labels("Plain text\nD").is_empty());
        assert!(!labels("Defaults\n  ").contains(&"at"));
        let row = labels("Row\n  ");
        assert!(row.contains(&"widths") && !row.contains(&"columns"));
        let cell = labels("Row\nBox\n  pad: 4\n  ");
        assert!(cell.contains(&"weight") && cell.contains(&"radius"));
        assert!(!cell.contains(&"at") && !cell.contains(&"pad") && !cell.contains(&"widths"));
        assert_eq!(labels("Row\n  widths: 3, a"), ["auto"]);
    }

    #[test]
    fn color_suggestions_follow_the_scanner_with_or_without_leading_spaces() {
        for header in [
            "Defaults",
            "Style Card",
            "Row",
            "Box",
            "Row\n  Box",
            "Layers",
            "Layers\n  Box",
        ] {
            for key in ["fill", "ink", "border", "accent"] {
                for pad in ["", "  ", "    "] {
                    let left = format!("{header}\n{pad}{key}: blac");
                    let text = format!("{left}\n\nText");
                    for explicit in [false, true] {
                        let m = Menu::suggest(&text, left.len(), explicit).unwrap();
                        assert_eq!(m.choices[m.selected].text(), "black");
                        assert_eq!(m.choices[m.selected].swatch, Some([0; 3]));
                        assert_eq!(&text[m.from..m.to], "blac");
                    }
                }
            }
        }
        for text in ["Box\n\nfill: blac", "~~~\nBox\nfill: blac", "fill: blac"] {
            assert!(Menu::suggest(text, text.len(), false).is_none());
        }
        assert_eq!(labels("Box\nbody: Georg").first(), Some(&"Georgia"));
        assert!(labels("Box\nfill: black").is_empty());
    }

    #[test]
    fn choices_come_from_the_parser_palette_and_typefaces() {
        let src = "Box\n  fill: ";
        let m = Menu::suggest(src, src.len(), false).unwrap();
        assert_eq!(m.choices.len(), source::COLORS.len() + 1);
        for (item, &(name, rgb)) in m.choices.iter().zip(source::COLORS) {
            assert_eq!((item.label, item.swatch), (name, Some(rgb)));
        }
        for key in ["border", "accent"] {
            assert_eq!(labels(&format!("Box\n  {key}: ")), labels("Box\n  fill: "));
            assert_eq!(labels(&format!("Box\n  {key} width: a")), ["auto"]);
        }
        assert_eq!(
            labels("Box\n  border style: "),
            ["solid", "dashed", "dotted"]
        );
        assert_eq!(
            labels("Box\n  accent side: "),
            ["left", "right", "top", "bottom"]
        );
        assert_eq!(labels("Row\n  accent w"), ["accent width"]);
        assert!(labels("Box\n  ink: ").contains(&"auto"));
        assert_eq!(labels("Box\n  body: ").len(), source::fonts::names().len());
        assert!(labels("Box\n  headings: ti").contains(&"Times New Roman"));
        for header in ["Defaults", "Style Lead", "Row", "Box"] {
            let choices = labels(&format!("{header}\n  h"));
            for key in &source::TYPE_KEYS[1..] {
                assert!(choices.contains(key));
                assert_eq!(labels(&format!("{header}\n  {key}: a")), ["auto"]);
            }
        }
        assert_eq!(labels("Box\n  align: c"), ["center"]);
        assert_eq!(labels("Box\n  valign: b"), ["bottom"]);
    }

    #[test]
    fn installed_font_completion_matches_a_family_or_part_of_a_face_name() {
        for header in ["Defaults", "Style Lead", "Row", "Layers", "Box"] {
            for key in ["body", "headings"] {
                let start = format!("{header}\n  {key}: aVeNir nExT d");
                assert_eq!(labels(&start).first(), Some(&"Avenir Next Demi Bold"));
                let src = format!("{start}emi Bold\n  pad: 3");
                let menu = Menu::suggest(&src, start.len(), true).unwrap();
                assert_eq!(menu.choices[menu.selected].text(), "Avenir Next Demi Bold");
                assert_eq!(&src[menu.from..menu.to], "aVeNir nExT demi Bold");
            }
        }
        assert!(labels("Box\n  body: demi bo").contains(&"Avenir Next Demi Bold"));
        assert!(labels("Box\n  headings: Avenir Next").is_empty());
        assert!(labels("Box\n  body: Helvetica").is_empty());
        assert!(labels("Box\n\nbody: aven").is_empty());
        assert!(labels("~~~\nBox\n  body: aven").is_empty());
    }

    #[test]
    fn size_completion_preserves_the_other_dimension() {
        for (left, right) in [
            ("a", ", 50"),
            ("80, a", ""),
            ("80,5, a", ""),
            ("a", ", 0,5"),
        ] {
            let start = format!("Box\n  size: {left}");
            let text = format!("{start}{right}\nEnd Box");
            let menu = Menu::suggest(&text, start.len(), false).unwrap();
            assert_eq!(menu.choices[0].text(), "auto");
            assert_eq!(&text[menu.from..menu.to], "a");
        }
        let text = "Box\n  line style: d";
        let menu = Menu::suggest(text, text.len(), false).unwrap();
        assert_eq!(
            menu.choices.iter().map(Choice::text).collect::<Vec<_>>(),
            ["dashed", "dotted"]
        );
    }
}
