//! One egui undo timeline for source edits, document formatting and commands.
//! Cursor motion ends a typing run but is never itself an undo point.
use eframe::egui::{
    Context, Event, Id, Key, text::CCursorRange, text_edit::TextEditState, util::undoer::Undoer,
};
use std::sync::Arc;

#[derive(Clone)]
struct Snapshot<F> {
    text: Arc<str>,
    format: F,
    cursor: Option<CCursorRange>,
}
impl<F: PartialEq> PartialEq for Snapshot<F> {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text && self.format == other.format
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Run {
    Type,
    Backspace,
    Delete,
}
pub struct History<F> {
    current: Snapshot<F>,
    undo: Undoer<Snapshot<F>>,
    run: Option<(Run, f64)>,
    deferred: Vec<Event>,
}
impl<F: PartialEq + Clone> History<F> {
    pub fn new(text: &str, format: F) -> Self {
        Self {
            current: Snapshot {
                text: text.into(),
                format,
                cursor: None,
            },
            undo: Undoer::default(),
            run: None,
            deferred: Vec::new(),
        }
    }
    pub fn boundary(&mut self) {
        self.run = None;
    }
    pub fn command(&mut self, text: &str, format: F) {
        if self.current.text.as_ref() != text || self.current.format != format {
            self.boundary();
            self.record(text, format, None);
        }
    }
    fn record(&mut self, text: &str, format: F, run: Option<(Run, f64)>) {
        if !matches!((self.run,run),(Some((a,then)),Some((b,now))) if a==b && now-then<1.0) {
            self.undo.add_undo(&self.current);
        }
        self.run = run;
        if self.current.text.as_ref() != text {
            self.current.text = text.into();
        }
        self.current.format = format;
        // Let egui invalidate redo on a new branch, including while typing.
        self.undo.feed_state(0., &self.current);
    }
    pub fn input(&mut self, ctx: &Context, id: Id, text: &mut String) -> Option<F> {
        if ctx.memory(|m| m.focused().is_some_and(|f| f != id)) {
            self.boundary();
            return None;
        }
        let mut state = TextEditState::load(ctx, id).unwrap_or_default();
        self.cursor(state.cursor.char_range());
        let mut changed = false;
        ctx.input_mut(|input| {
            // TextEdit processes mutations later in the pass. Keep an undo
            // arriving after such a mutation in order with the rest of the input.
            if !self.deferred.is_empty() {
                self.deferred.append(&mut input.events);
                input.events = std::mem::take(&mut self.deferred);
            }
            let mut edited = false;
            if let Some(at) = input.events.iter().position(|event| {
                match event {
                    Event::Paste(_)
                    | Event::Text(_)
                    | Event::Cut
                    | Event::Ime(_)
                    | Event::Key {
                        key: Key::Backspace | Key::Delete | Key::Enter | Key::Tab,
                        pressed: true,
                        ..
                    } => edited = true,
                    Event::Key {
                        key: Key::Z | Key::Y,
                        modifiers,
                        pressed: true,
                        ..
                    } if modifiers.command && !modifiers.alt => return edited,
                    _ => {}
                }
                false
            }) {
                self.deferred = input.events.split_off(at);
            }
            input.events.retain(|event| {
                let Event::Key {
                    key: key @ (Key::Z | Key::Y),
                    modifiers,
                    pressed: true,
                    ..
                } = event
                else {
                    return true;
                };
                if !modifiers.command || modifiers.alt {
                    return true;
                }
                self.boundary();
                let next = if modifiers.shift || *key == Key::Y {
                    self.undo.redo(&self.current)
                } else {
                    self.undo.undo(&self.current)
                };
                if let Some(next) = next {
                    self.current = next.clone();
                    changed = true;
                }
                false
            })
        });
        if !self.deferred.is_empty() {
            ctx.request_repaint();
        }
        if !changed {
            return None;
        }
        text.clear();
        text.push_str(&self.current.text);
        state.cursor.set_char_range(self.current.cursor);
        state.clear_undoer();
        state.store(ctx, id);
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.request_repaint();
        Some(self.current.format.clone())
    }
    fn cursor(&mut self, cursor: Option<CCursorRange>) {
        if self.current.cursor != cursor {
            self.boundary();
        }
        self.current.cursor = cursor;
    }
    // TextEdit calls its layouter after each mutation, even for two independent
    // pastes delivered in one frame. Initial layout and reflow do nothing.
    pub fn source(&mut self, ctx: &Context, text: &str) {
        if self.current.text.as_ref() == text {
            return;
        }
        self.source_with_format(ctx, text, self.current.format.clone());
    }

    /// Keep a structured draft (including incomplete fields) in the same
    /// typing run as its serialized source.
    pub fn source_with_format(&mut self, ctx: &Context, text: &str, format: F) {
        if self.current.text.as_ref() == text && self.current.format == format {
            return;
        }
        let run = ctx.input(|i| {
            let mut run = None;
            for event in &i.events {
                match event {
                    Event::Paste(_) | Event::Cut | Event::Ime(_) => return None,
                    Event::Text(t) if !t.contains(['\r', '\n']) => run = Some(Run::Type),
                    Event::Key {
                        key: Key::Backspace,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.is_none() => run = Some(Run::Backspace),
                    Event::Key {
                        key: Key::Delete,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.is_none() => run = Some(Run::Delete),
                    Event::Key {
                        key:
                            Key::Enter
                            | Key::Tab
                            | Key::ArrowUp
                            | Key::ArrowDown
                            | Key::ArrowLeft
                            | Key::ArrowRight
                            | Key::Home
                            | Key::End,
                        pressed: true,
                        ..
                    } => return None,
                    _ => {}
                }
            }
            run.map(|run| (run, i.time))
        });
        let selection = self
            .current
            .cursor
            .is_some_and(|r| r.primary.index != r.secondary.index);
        // TextEdit publishes its final cursor only after the last mutation.
        // For consecutive pastes, retain the caret between blocks as well.
        let paste_cursor = ctx
            .input(|i| i.events.iter().any(|e| matches!(e, Event::Paste(_))))
            .then(|| {
                let end = self
                    .current
                    .cursor
                    .map_or(0, |r| r.primary.index.max(r.secondary.index).0);
                let trailing = self.current.text.chars().count().saturating_sub(end);
                let index = text.chars().count().saturating_sub(trailing);
                CCursorRange::one(eframe::egui::text::CCursor::new(index))
            });
        self.record(text, format, if selection { None } else { run });
        if let Some(cursor) = paste_cursor {
            self.current.cursor = Some(cursor);
        }
    }
    /// Finish an automatic source transformation in the same undo step as
    /// the TextEdit mutation that triggered it, preserving typing grouping.
    pub fn finish_source_edit(&mut self, text: &str) {
        self.current.text = text.into();
        self.undo.feed_state(0., &self.current);
    }
    pub fn selection(&mut self, ctx: &Context, id: Id, changed: bool) {
        if let Some(mut state) = TextEditState::load(ctx, id) {
            if changed {
                self.current.cursor = state.cursor.char_range();
                // Source undo uses the document timeline. Leave other controls'
                // own text histories alone.
                state.clear_undoer();
                state.store(ctx, id);
            } else {
                self.cursor(state.cursor.char_range());
            }
        }
    }
}
