//! Map the current source selection to complete, editable Markdown blocks.
use super::*;
use page_layout::{LocalSpacing, SpacingEdit};

#[derive(Clone, Copy)]
struct Target {
    start: usize,
    content: usize,
    value: Option<i16>,
    heading: bool,
}

fn targets(
    blocks: &[markdown::Block],
    selection: CCursorRange,
) -> impl Iterator<Item = Target> + '_ {
    let [a, b] = selection.sorted_cursors();
    let (a, b) = (a.index.0, b.index.0);
    blocks.iter().filter_map(move |block| {
        let tracking = block.tracking?;
        if tracking.end < a || (tracking.start >= b && !(a == b && tracking.start == a)) {
            return None;
        }
        Some(Target {
            start: tracking.start,
            content: block.source_start?,
            value: tracking.value,
            heading: matches!(block.kind, markdown::BlockKind::Heading(_)),
        })
    })
}

impl Target {
    fn effective(self, layout: &document::PageLayout) -> i16 {
        self.value.unwrap_or_else(|| {
            if self.heading {
                layout.heading_spacing()
            } else {
                layout.body_spacing()
            }
        })
    }
}

fn summary(
    blocks: &[markdown::Block],
    selection: CCursorRange,
    layout: &document::PageLayout,
) -> Option<LocalSpacing> {
    let mut items = targets(blocks, selection).peekable();
    let first = *items.peek()?;
    let mut local = LocalSpacing {
        first: first.content,
        count: 0,
        headings: 0,
        overrides: 0,
        value: Some(first.effective(layout)),
    };
    for item in items {
        local.count += 1;
        local.headings += usize::from(item.heading);
        local.overrides += usize::from(item.value.is_some());
        if local.value != Some(item.effective(layout)) {
            local.value = None;
        }
    }
    Some(local)
}

fn edit_markers(
    text: &mut String,
    mut selection: CCursorRange,
    blocks: &[markdown::Block],
    layout: &document::PageLayout,
    edit: SpacingEdit,
) -> CCursorRange {
    let edits: Vec<_> = targets(blocks, selection)
        .filter_map(|item| {
            let new = match edit {
                SpacingEdit::Inherit => None,
                SpacingEdit::Enable => Some(item.effective(layout)),
                SpacingEdit::Override(v) => Some(v),
            };
            if new == item.value {
                return None;
            }
            let marker = new
                .map(|v| format!("<!-- linje:tracking {:.1}% -->\n\n", f64::from(v) / 10.))
                .unwrap_or_default();
            Some((item, marker))
        })
        .collect();
    if edits.is_empty() {
        return selection;
    }
    // Rebuild once for a large selection. Preserve the authored text byte for byte.
    let bytes = markdown::character_offsets(text);
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (item, marker) in &edits {
        out.push_str(&text[from..bytes[item.start]]);
        out.push_str(marker);
        from = bytes[item.content];
    }
    out.push_str(&text[from..]);
    *text = out;
    // Work backwards so every offset still refers to the original source.
    for (item, marker) in edits.iter().rev() {
        for cursor in [&mut selection.primary, &mut selection.secondary] {
            let at = cursor.index.0;
            if at >= item.start {
                cursor.index.0 = item.start + marker.len() + at.saturating_sub(item.content);
            }
        }
    }
    selection
}

impl Editor {
    fn spacing_selection(&self, ctx: &egui::Context) -> Option<CCursorRange> {
        if self.tab.parsed_revision != self.tab.source_revision
            || self.tab.pdf_only
            || self.tab.jump_to.is_some()
        {
            return None;
        }
        Some(
            TextEditState::load(ctx, Self::text_id())
                .and_then(|s| s.cursor.char_range())
                .unwrap_or_else(|| CCursorRange::one(CCursor::new(0))),
        )
    }

    pub(super) fn local_spacing(&self, ctx: &egui::Context) -> Option<LocalSpacing> {
        let selection = self.spacing_selection(ctx)?;
        summary(
            &self.tab.blocks,
            selection,
            &self.tab.document.settings.layout,
        )
    }

    pub(super) fn apply_spacing(&mut self, ctx: &egui::Context, edit: SpacingEdit) {
        if self.spacing_selection(ctx).is_none() {
            return;
        }
        let tab = &mut self.tab;
        let blocks = &tab.blocks;
        writing::edit_with_undo(
            ctx,
            Self::text_id(),
            &mut tab.document.text,
            |text, selection| {
                edit_markers(text, selection, blocks, &tab.document.settings.layout, edit)
            },
        );
        self.tab.selected_heading = None;
        self.document_changed(true);
        self.parse_document();
        self.tab.history.selection(ctx, Self::text_id(), true);
    }

    pub(super) fn spacing_menu(
        &mut self,
        ctx: &egui::Context,
        output: &egui::text_edit::TextEditOutput,
        before_menu: Option<CCursorRange>,
    ) {
        if self.tool_editor.is_some() || self.batch.is_some() {
            return;
        }
        if let Some(range) = before_menu
            && output.response.hovered()
            && let Some(pointer) = output.response.interact_pointer_pos()
        {
            let cursor = output.galley.cursor_from_pos(pointer - output.galley_pos);
            if range.as_sorted_char_range().contains(&cursor.index) {
                let mut state = output.state.clone();
                state.cursor.set_char_range(Some(range));
                state.store(ctx, Self::text_id());
            }
        }
        output.response.context_menu(|ui| {
            ui.set_min_width(166.);
            ui.add_enabled_ui(self.local_spacing(ctx).is_some(), |ui| {
                if chrome::menu_row(ui, tr("Letter spacing…", "Bokstavavstand…")).clicked() {
                    ui.close();
                    self.show_page_layout(ctx, true);
                    self.tab.layout_panel.open_local_spacing();
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multi_tracking_edit_preserves_unicode_selection_and_other_blocks() {
        let original =
            "Øy 😀\n\n## Overskrift\n\nEt **avsnitt**.\n\n- Punkt\n\n~~~\nTekst\n~~~\n\nSiste";
        let mut text = original.to_owned();
        let blocks = markdown::parse_shared(&text, None);
        let start = original.split("Overskrift").next().unwrap().chars().count();
        let end = original.split("Siste").next().unwrap().chars().count();
        let mut selection = CCursorRange::two(CCursor::new(end), CCursor::new(start));
        for value in [-5, 0, 12] {
            let current = markdown::parse_shared(&text, None);
            selection = edit_markers(
                &mut text,
                selection,
                &current,
                &Default::default(),
                SpacingEdit::Override(value),
            );
            let parsed = markdown::parse_shared(&text, None);
            assert_eq!(parsed.len(), blocks.len());
            assert_eq!(text.matches("linje:tracking").count(), 2);
            assert_eq!(
                summary(&parsed, selection, &Default::default())
                    .unwrap()
                    .value,
                Some(value)
            );
            assert_eq!(text.chars().nth(selection.primary.index.0), Some('O'));
            assert_eq!(text.chars().nth(selection.secondary.index.0), Some('S'));
        }
        let current = markdown::parse_shared(&text, None);
        selection = edit_markers(
            &mut text,
            selection,
            &current,
            &Default::default(),
            SpacingEdit::Inherit,
        );
        assert_eq!(text, original);
        assert_eq!(
            (selection.primary.index.0, selection.secondary.index.0),
            (start, end)
        );
    }
}
