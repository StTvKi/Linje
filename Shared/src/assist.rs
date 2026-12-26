//! Contextual source suggestions. Return remains an ordinary newline.
use crate::{locale::pick as tr, writing};
use eframe::egui::{self, Id, Ui, text_edit::TextEditState};

#[derive(Default)]
pub struct Suggestions {
    pub hint: String,
    pub options: Vec<(String, String)>,
    prefix: usize,
}
impl Suggestions {
    pub fn offer(&mut self, prefix: &str, value: &str, hint: &str) {
        if value.to_lowercase().starts_with(&prefix.to_lowercase())
            && value != prefix
            && !self.options.iter().any(|(v, _)| v == value)
        {
            self.prefix = prefix.len();
            self.options.push((value.into(), hint.into()));
        }
    }
}
pub fn word(s: &str) -> &str {
    s.rsplit(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or("")
}
pub fn function(s: &str) -> &str {
    let mut depth = 0;
    for (i, c) in s.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' if depth == 0 => return word(s[..i].trim_end()),
            '(' => depth -= 1,
            _ => (),
        }
    }
    word(s)
}

pub fn show(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    build: impl FnOnce(&str) -> Suggestions,
) -> bool {
    let ctx = ui.ctx().clone();
    let focused = ctx.memory(|m| m.has_focus(id));
    let range = TextEditState::load(&ctx, id)
        .and_then(|s| s.cursor.char_range())
        .filter(|r| r.is_empty());
    let caret = range.map_or(0, |r| r.primary.index.0);
    let end = text.char_indices().nth(caret).map_or(text.len(), |p| p.0);
    let mut s = if range.is_some() {
        build(&text[..end])
    } else {
        Suggestions::default()
    };
    if text[end..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '(') {
        s.options.clear();
    }
    let mut choose = None;
    if focused
        && !s.options.is_empty()
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
    {
        choose = Some(0);
    }
    crate::toolbar::editor_tool_bar(ui, |ui| {
        ui.horizontal(|ui| {
            for (index, (name, hint)) in s.options.iter().take(4).enumerate() {
                if index > 0 && ui.available_width() < 108. {
                    break;
                }
                if ui
                    .add(egui::Button::new(name).truncate())
                    .on_hover_text(hint)
                    .clicked()
                {
                    choose = Some(index);
                }
            }
            let hint = if !s.hint.is_empty() {
                s.hint.as_str()
            } else if let Some((_, h)) = s.options.first() {
                h
            } else {
                tr("No suggestions", "Ingen forslag")
            };
            if ui.available_width() > 34. {
                ui.add(egui::Label::new(egui::RichText::new(hint).small()).truncate())
                    .on_hover_text(hint);
            }
        });
    });
    let Some(index) = choose else { return false };
    let value = &s.options[index].0;
    let start = end - s.prefix;
    let pos = caret - text[start..end].chars().count() + value.chars().count()
        - usize::from(value.ends_with("()"));
    writing::edit_with_undo(&ctx, id, text, |text, _| {
        text.replace_range(start..end, value);
        writing::cursors(pos..pos)
    });
    ctx.memory_mut(|m| m.request_focus(id));
    true
}
pub fn formula(line: &str) -> Suggestions {
    let mut out = Suggestions::default();
    for (name, example) in [
        ("SUM", "SUM(A1:A3)"),
        ("AVERAGE", "AVERAGE(A1:A3)"),
        ("MIN", "MIN(A1:A3)"),
        ("MAX", "MAX(A1:A3)"),
        ("ROUND", "ROUND(A1/3,2)"),
    ] {
        if function(line).eq_ignore_ascii_case(name) {
            out.hint = example.into();
        }
        if !word(line).is_empty() {
            out.offer(word(line), &format!("{name}()"), example);
        }
    }
    out
}
#[test]
fn formula_suggestions_respect_nested_functions() {
    assert_eq!(function("=SUM(ROUND(A1,2),"), "SUM");
    assert_eq!(formula("=su").options[0].0, "SUM()");
}
