//! Each visible character remembers its own source spelling. This lets an
//! edit next to a symbol keep e.g. \alpha, even among identical literal α's.
use eframe::egui::{TextBuffer, text::CharIndex};
use std::ops::Range;

#[derive(Clone, Debug, Default)]
pub(super) struct Input {
    pub value: String,
    original: Vec<Range<usize>>,
}

impl Input {
    pub fn push(&mut self, ch: char, bytes: Range<usize>) {
        self.value.push(ch);
        self.original.push(bytes);
    }

    pub fn literal(&mut self, source: &str, bytes: Range<usize>) {
        for (i, ch) in source[bytes.clone()].char_indices() {
            let start = bytes.start + i;
            self.push(
                match ch {
                    '\r' | '\n' | '\t' => ' ',
                    _ => ch,
                },
                start..start + ch.len_utf8(),
            );
        }
    }

    pub fn byte(&self, pos: usize, end: usize) -> usize {
        self.original.get(pos).map_or(end, |r| r.start)
    }

    pub fn index(&self, byte: usize) -> usize {
        self.original.partition_point(|r| r.end <= byte)
    }

    pub fn source(&self, body: &str, caret: usize) -> (String, usize) {
        let mut result = String::new();
        let mut offset = 0;
        let mut command = false;
        for (i, (ch, range)) in self.value.chars().zip(&self.original).enumerate() {
            let token = &body[range.clone()];
            // Keep a control word separate if an edit joins it to a letter.
            if command && ch.is_ascii_alphabetic() && !token.starts_with('\\') {
                result.push(' ');
            }
            if range.is_empty() {
                result.push(ch);
            } else {
                result.push_str(token);
            }
            command = token
                .strip_prefix('\\')
                .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_alphabetic()));
            if i < caret {
                offset = result.len();
            }
        }
        (result, offset)
    }
}

impl TextBuffer for Input {
    fn is_mutable(&self) -> bool {
        true
    }
    fn as_str(&self) -> &str {
        &self.value
    }
    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Self>()
    }

    fn insert_text(&mut self, text: &str, index: CharIndex) -> usize {
        let n = self.value.insert_text(text, index);
        let pos = index.0.min(self.original.len());
        self.original.splice(pos..pos, std::iter::repeat_n(0..0, n));
        n
    }

    fn delete_char_range(&mut self, range: Range<CharIndex>) {
        let len = self.original.len();
        self.original
            .drain(range.start.0.min(len)..range.end.0.min(len));
        self.value.delete_char_range(range);
    }
}
