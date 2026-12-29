//! The navigator indexes authored blocks. Page labels always come from the
//! current layout, never from a saved character offset or an earlier revision.
use super::*;
use markdown::{Block, BlockKind};
use std::ops::Range;

pub(super) const COMPACT_WIDTH: f32 = 830.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Mode {
    #[default]
    Headings,
    Spacing,
    Breaks,
    Notes,
}

impl Mode {
    const ALL: [Self; 4] = [Self::Headings, Self::Spacing, Self::Breaks, Self::Notes];

    fn title(self) -> &'static str {
        match self {
            Self::Headings => tr("Headings", "Overskrifter"),
            Self::Spacing => tr("Letter spacing", "Bokstavavstand"),
            Self::Breaks => tr("Page breaks", "Sideskift"),
            Self::Notes => tr("Notes", "Noter"),
        }
    }

    fn empty(self) -> &'static str {
        match self {
            Self::Headings => tr("No headings yet", "Ingen overskrifter ennå"),
            Self::Spacing => tr(
                "No local letter spacing adjustments.",
                "Ingen lokale justeringer av bokstavavstand.",
            ),
            Self::Breaks => tr("No manual page breaks.", "Ingen manuelle sideskift."),
            Self::Notes => tr("No note references.", "Ingen notehenvisninger."),
        }
    }
}

#[derive(Default)]
pub(super) struct Navigator {
    pub(super) mode: Mode,
    pub(super) highlight: Option<Range<usize>>,
    pub(super) preview: Option<usize>,
    reveal: bool,
}

impl Navigator {
    fn detailed(&self) -> bool {
        self.mode != Mode::Headings
    }

    // A visual cue only. Selecting the whole paragraph would replace it
    // with the next keystroke and interfere with the user's clipboard.
    pub(super) fn mark(&mut self, ui: &egui::Ui, output: &egui::text_edit::TextEditOutput) {
        let Some(range) = &self.highlight else { return };
        if output.response.clicked()
            || output
                .cursor_range
                .is_none_or(|r| !r.is_empty() || r.primary.index.0 != range.start)
        {
            self.highlight = None;
            return;
        }
        let at = |i| {
            output
                .galley
                .pos_from_cursor(CCursor::new(i))
                .translate(output.galley_pos.to_vec2())
        };
        let mut rect = output.response.rect;
        rect.min.y = at(range.start).top();
        rect.max.y = at(range.end.saturating_sub(1).max(range.start)).bottom();
        let ink = chrome::color("accent", ui.visuals().dark_mode);
        ui.painter().rect_filled(rect, 3., ink.gamma_multiply(0.12));
        ui.painter().vline(rect.left(), rect.y_range(), (2., ink));
    }
}

#[derive(Default)]
pub(super) struct Index {
    pub(super) spacing: Vec<usize>,
    breaks: Vec<(usize, Option<usize>)>,
    notes: Vec<usize>,
    top: usize,
}

impl Index {
    pub(super) fn new(blocks: &[Block], content: &markdown::EditorContent) -> Self {
        let mut result = Self {
            top: content.headings.iter().map(|h| h.level).min().unwrap_or(1),
            notes: (0..content.notes.len()).collect(),
            ..Default::default()
        };
        result
            .notes
            .sort_unstable_by_key(|&i| content.notes[i].references[0].start);
        let mut next = None;
        for (i, b) in blocks.iter().enumerate().rev() {
            if b.tracking.is_some_and(|t| t.value.is_some()) && b.source_start.is_some() {
                result.spacing.push(i);
            }
            match b.kind {
                BlockKind::PageBreak => {
                    if let Some(at) = b.source_start {
                        result.breaks.push((at, next));
                    }
                }
                BlockKind::Footnote(_) => (),
                _ => next = Some(i),
            }
        }
        result.spacing.reverse();
        result.breaks.reverse();
        result
    }
}

fn excerpt(b: &Block) -> String {
    let spans = match &b.kind {
        BlockKind::TableRow { cells, .. } => cells.first().unwrap_or(&b.spans),
        _ => &b.spans,
    };
    let text = spans
        .iter()
        .flat_map(|s| s.text.chars())
        .take(160)
        .collect::<String>();
    let title = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !title.is_empty() {
        return title;
    }
    match b.kind {
        BlockKind::Title(_) => tr("Title page", "Tittelside"),
        BlockKind::Contents { .. } => tr("Contents", "Innholdsfortegnelse"),
        BlockKind::TableRow { .. } => tr("Table", "Tabell"),
        BlockKind::Rule => tr("Divider", "Skillelinje"),
        _ => tr("Next block", "Neste tekstdel"),
    }
    .into()
}

// The editor jumps to Markdown while the page view follows the first
// rendered character, beyond any syntax or comments at the start.
fn rendered_start(block: &Block) -> Option<usize> {
    block
        .spans
        .iter()
        .find_map(|s| s.source.as_ref().map(|r| r.start))
        .or(block.source_start)
}

struct Row {
    title: String,
    detail: String,
    target: Range<usize>,
    page_anchor: Option<usize>,
    selected: bool,
    action: Option<Follow>,
}

enum Follow {
    Edit,
    Note(bool, Range<usize>),
}

impl Tab {
    pub(super) fn navigator_needs_pages(&self) -> bool {
        self.navigator.detailed() && self.nav_count(self.navigator.mode) > 0
    }

    fn nav_count(&self, mode: Mode) -> usize {
        match mode {
            Mode::Headings => self.editor_content.headings.len(),
            Mode::Spacing => self.index.spacing.len(),
            Mode::Breaks => self.index.breaks.len(),
            Mode::Notes => self.index.notes.len(),
        }
    }

    fn nav_row(&self, i: usize, caret: usize, narrow: bool) -> Row {
        let mut page = None;
        let mut row = match self.navigator.mode {
            Mode::Spacing => {
                let b = &self.blocks[self.index.spacing[i]];
                let tracking = b.tracking.unwrap();
                let start = b.source_start.unwrap();
                let v = tracking.value.unwrap();
                let percent = if v == 0 {
                    "0".into()
                } else {
                    format!("{:+.1}", f64::from(v) / 10.)
                        .replace('-', "−")
                        .replace('.', tr(".", ","))
                };
                let kind = if matches!(b.kind, BlockKind::Heading(_)) {
                    tr("Heading", "Overskrift")
                } else {
                    tr("Paragraph", "Avsnitt")
                };
                let selected = (tracking.start..=tracking.end).contains(&caret);
                Row {
                    title: excerpt(b),
                    detail: if narrow {
                        format!("{percent} %")
                    } else {
                        format!("{percent} % · {kind}")
                    },
                    target: start..tracking.end,
                    page_anchor: rendered_start(b),
                    selected,
                    action: selected.then_some(Follow::Edit),
                }
            }
            Mode::Breaks => {
                let (start, next) = self.index.breaks[i];
                let following = next.map(|n| &self.blocks[n]);
                let title = following.map_or_else(
                    || tr("End of document", "Slutten av dokumentet").into(),
                    |b| {
                        let text = excerpt(b);
                        tr_format!("Before “{text}”", "Før «{text}»")
                    },
                );
                let end = start + "<!-- linje:pagebreak -->".len();
                Row {
                    title,
                    detail: tr("Manual", "Manuelt").into(),
                    target: start..end,
                    page_anchor: following.and_then(rendered_start),
                    selected: (start..=end).contains(&caret),
                    action: None,
                }
            }
            Mode::Notes => {
                let n = &self.editor_content.notes[self.index.notes[i]];
                let reference = &n.references[0];
                let at_definition = n.definition.contains(&caret);
                let selected = at_definition
                    || n.references
                        .iter()
                        .any(|r| (r.start..=r.end).contains(&caret));
                let placement = self.document.settings.notes.placement_for(&n.id);
                let kind = match placement {
                    document::NotePlacement::Page => tr("Footnote", "Fotnote"),
                    document::NotePlacement::Chapter => tr("Chapter note", "Kapittelnote"),
                    document::NotePlacement::Document => tr("Endnote", "Sluttnote"),
                };
                let mut detail = kind.to_owned();
                if self.next_layout.is_none()
                    && let Some((number, p)) = self.paper.note_position(n.definition.start)
                {
                    detail.push(' ');
                    detail.push_str(number);
                    page = Some(p);
                }
                Row {
                    title: if n.preview.trim().is_empty() {
                        n.id.clone()
                    } else {
                        n.preview.split_whitespace().collect::<Vec<_>>().join(" ")
                    },
                    detail,
                    target: reference.clone(),
                    page_anchor: Some(reference.start),
                    selected,
                    action: selected.then(|| {
                        Follow::Note(
                            at_definition,
                            if at_definition {
                                reference.clone()
                            } else {
                                n.definition.clone()
                            },
                        )
                    }),
                }
            }
            Mode::Headings => unreachable!(),
        };
        if self.next_layout.is_none()
            && let Some(number) = page.or_else(|| {
                row.page_anchor
                    .and_then(|at| self.paper.position_for_source(at))
                    .map(|p| p.page)
            })
        {
            row.detail
                .push_str(&format!(" · {} {}", tr("p.", "s."), number + 1));
        }
        row
    }
}

impl Editor {
    pub(super) fn navigator_visible(&self, compact: bool) -> bool {
        self.preferences.outline
            && !(compact && self.page_layout_open && self.tab.navigator.detailed())
    }

    fn select_list(&mut self, ctx: &egui::Context, mode: Mode) {
        if mode != self.tab.navigator.mode {
            self.tab.navigator.highlight = None;
        }
        self.tab.navigator.mode = mode;
        self.tab.navigator.reveal = true;
        if ctx.content_rect().width() < COMPACT_WIDTH && self.tab.navigator.detailed() {
            self.show_page_layout(ctx, false);
        }
        ctx.request_repaint();
    }

    pub(super) fn show_adjustments(&mut self, root: &egui::Ui) {
        self.select_list(root.ctx(), Mode::Spacing);
        self.tab.pdf_only = false;
        if !self.preferences.outline {
            self.preferences.outline = true;
            self.save_preferences();
        }
    }

    pub(super) fn navigator(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let available = root.available_width();
        let width = if self.page_layout_open && available < 460. {
            (available * 0.24).max(90.)
        } else {
            (available * 0.30).clamp(162., 218.)
        };
        let min = (available * 0.24).clamp(90., 136.);
        let max = (available * 0.44).min(420.).min(available - 252.).max(min);
        chrome::Divider::Left.show(
            root,
            "heading-outline",
            egui::Frame::side_top_panel(&ctx.global_style())
                .inner_margin(egui::Margin::symmetric(8, 12)),
            width,
            min..=max,
            |ui| self.navigator_list(ui),
        );
    }

    fn navigator_list(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut mode = self.tab.navigator.mode;
        let label = |m: Mode| format!("{} ({})", m.title(), self.tab.nav_count(m));
        egui::ComboBox::from_id_salt("navigator-mode")
            .width(ui.available_width())
            .truncate()
            .selected_text(label(mode))
            .show_ui(ui, |ui| {
                for item in Mode::ALL {
                    ui.selectable_value(&mut mode, item, label(item));
                }
            })
            .response
            .on_hover_text(tr("Show in Navigator", "Vis i Oversikt"));
        if mode != self.tab.navigator.mode {
            self.select_list(&ctx, mode);
        }
        ui.add_space(6.);
        let count = self.tab.nav_count(mode);
        if count == 0 {
            ui.label(RichText::new(mode.empty()).weak());
            return;
        }
        let current = self.tab.parsed_revision == self.tab.source_revision;
        ui.add_enabled_ui(current, |ui| {
            let caret = Self::caret(&ctx);
            let height = match mode {
                Mode::Headings => 24.,
                Mode::Notes => 67.,
                _ => 59.,
            };
            let mut scroll =
                egui::ScrollArea::vertical().id_salt(("navigator", self.tab.serial, mode));
            if std::mem::take(&mut self.tab.navigator.reveal) && mode == Mode::Spacing {
                let at = self
                    .tab
                    .index
                    .spacing
                    .partition_point(|&i| self.tab.blocks[i].tracking.unwrap().end < caret);
                let y = at.min(count - 1) as f32 * (height + ui.spacing().item_spacing.y);
                scroll = scroll.vertical_scroll_offset((y - ui.available_height() * 0.35).max(0.));
            }
            scroll.show_rows(ui, height, count, |ui, rows| {
                for i in rows {
                    ui.push_id(i, |ui| {
                        if mode == Mode::Headings {
                            let h = &self.tab.editor_content.headings[i];
                            let start = h.start;
                            let label = match &h.number {
                                Some(num) if self.tab.document.settings.numbered_headings => {
                                    format!("{num}  {}", h.title)
                                }
                                _ => h.title.clone(),
                            };
                            let mut title = RichText::new(&label);
                            if h.level == self.tab.index.top {
                                title = title.strong();
                            }
                            let indent = (h.level - self.tab.index.top) as f32 * 10.;
                            ui.horizontal(|ui| {
                                ui.add_space(indent.min(ui.available_width() * 0.4));
                                let response = ui
                                    .add(
                                        egui::Button::new(title)
                                            .frame(false)
                                            .selected(self.tab.selected_heading == Some(start))
                                            .truncate()
                                            .min_size(egui::vec2(0., height)),
                                    )
                                    .on_hover_text(label);
                                if response.clicked() {
                                    self.tab.selected_heading = Some(start);
                                    self.select_in_document(&ctx, start..start, true);
                                }
                            });
                            return;
                        }
                        let row = self.tab.nav_row(i, caret, ui.available_width() < 172.);
                        let (clicked, follow) = row.show(ui, height);
                        let mut range = row.target;
                        let mut anchor = row.page_anchor;
                        if follow {
                            match row.action {
                                Some(Follow::Edit) => {
                                    self.show_page_layout(&ctx, true);
                                    self.tab.layout_panel.open_local_adjustment();
                                }
                                Some(Follow::Note(_, target)) => {
                                    range = target;
                                    anchor = Some(range.start);
                                }
                                None => return,
                            }
                        } else if !clicked {
                            return;
                        }
                        self.tab.selected_heading = None;
                        self.select_in_document(&ctx, range.start..range.start, true);
                        self.tab.navigator.preview = anchor;
                        self.tab.navigator.highlight = Some(range);
                    });
                }
            });
        });
    }
}

impl Row {
    fn show(&self, ui: &mut egui::Ui, height: f32) -> (bool, bool) {
        let (area, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        let mut body = area;
        let note_action = matches!(self.action, Some(Follow::Note(..)));
        if note_action {
            body.max.y -= 23.;
        } else if self.action.is_some() {
            body.max.x -= 26.;
        }
        let r = ui.interact(body, ui.scope_id().with("row"), egui::Sense::click());
        let label = format!("{} · {}", self.title, self.detail);
        r.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), self.selected, &label)
        });
        let visuals = ui.style().interact_selectable(&r, self.selected);
        if self.selected || r.hovered() || r.has_focus() {
            ui.painter().rect_filled(area, 4., visuals.weak_bg_fill);
        }
        let width = body.width() - 12.;
        let mut job = egui::text::LayoutJob::simple(
            self.title.clone(),
            egui::TextStyle::Button.resolve(ui.style()),
            visuals.text_color(),
            width,
        );
        job.wrap.max_rows = if note_action { 1 } else { 2 };
        let galley = ui.painter().layout_job(job);
        let mut meta = egui::text::LayoutJob::simple(
            self.detail.clone(),
            FontId::proportional(12.),
            ui.visuals().weak_text_color(),
            area.width() - 12.,
        );
        meta.wrap.max_rows = 1;
        meta.wrap.break_anywhere = true;
        let info = ui.painter().layout_job(meta);
        let top = body.center().y - (galley.size().y + info.size().y + 3.) / 2.;
        let left = body.left() + 6.;
        let pen = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        pen.galley(
            egui::pos2(left, top + galley.size().y + 3.),
            info,
            visuals.text_color(),
        );
        pen.galley(egui::pos2(left, top), galley, visuals.text_color());
        let mut follow = false;
        if let Some(action) = &self.action {
            let rect = if note_action {
                egui::Rect::from_min_max(egui::pos2(left, body.bottom()), area.right_bottom())
            } else {
                egui::Rect::from_center_size(
                    egui::pos2(area.right() - 14., area.top() + 19.),
                    egui::vec2(23., 25.),
                )
            };
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt("follow"));
            follow = match action {
                Follow::Edit => {
                    sidebar::edit_mark(ui, tr("Edit letter spacing", "Rediger bokstavavstand"))
                        .clicked()
                }
                Follow::Note(back, _) => {
                    let hint = if *back {
                        tr("Go to reference", "Gå til henvisning")
                    } else {
                        tr("Go to note text", "Gå til notetekst")
                    };
                    ui.add(
                        egui::Button::new(RichText::new(hint).size(12.))
                            .frame(false)
                            .truncate(),
                    )
                    .on_hover_text(hint)
                    .clicked()
                }
            };
        }
        (r.on_hover_text(label).clicked(), follow)
    }
}
