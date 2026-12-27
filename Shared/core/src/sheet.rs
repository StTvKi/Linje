// Plain Markdown cells. Row zero is the header, column zero is A.
pub type Cell = (usize, usize);
pub const LIMIT: usize = 20_000;
const MAX_PASTE_BYTES: usize = 2_000_000;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Auto,
    Left,
    Center,
    Right,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub rows: Vec<Vec<String>>,
    pub align: Vec<Align>,
}
pub fn letter(mut c: usize) -> String {
    let mut name = String::new();
    loop {
        name.insert(0, (b'A' + (c % 26) as u8) as char);
        if c < 26 {
            return name;
        }
        c = c / 26 - 1;
    }
}
pub fn address((r, c): Cell) -> String {
    if r == 0 {
        format!("{} Header", letter(c))
    } else {
        format!("{}{r}", letter(c))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Change {
    Insert(usize),
    Delete(usize),
    Move(usize, usize),
}
impl Change {
    fn apply<T>(&self, list: &mut Vec<T>, blank: impl FnOnce() -> T) {
        match *self {
            Self::Insert(i) => list.insert(i, blank()),
            Self::Delete(i) => {
                list.remove(i);
            }
            Self::Move(i, j) => {
                let v = list.remove(i);
                list.insert(j, v);
            }
        }
    }
}

pub fn fields(line: &str) -> Vec<String> {
    let mut result = Vec::new();
    visit_fields(line, |range| result.push(line[range].to_owned()));
    result
}

/// Byte ranges of the trimmed cells, so a caller can replace a value
/// without rewriting whitespace, escaped pipes or neighbouring Markdown.
pub fn visit_fields(line: &str, mut visit: impl FnMut(std::ops::Range<usize>)) {
    let end = line.trim_end().len();
    let line = &line[..end];
    let mut start = line.len() - line.trim_start().len();
    if line[start..].starts_with('|') {
        start += 1;
    }
    let first = start;
    let mut emit = |start, end| {
        let field: &str = &line[start..end];
        let offset = end - field.trim_start().len();
        visit(offset..offset + field.trim().len());
    };
    let mut escaped = false;
    for (index, ch) in line[first..].char_indices() {
        if ch == '|' && !escaped {
            let i = first + index;
            emit(start, i);
            start = i + 1;
        }
        escaped = ch == '\\' && !escaped;
    }
    if start < end || start == first {
        emit(start, end);
    }
}
fn escape(value: &str) -> String {
    let mut result = String::new();
    let mut escaped = false;
    for ch in value.trim().chars() {
        if ch == '|' && !escaped {
            result.push('\\')
        }
        result.push(ch);
        escaped = ch == '\\' && !escaped;
    }
    result
}

impl Sheet {
    pub fn blank() -> Self {
        Self {
            rows: vec![
                vec!["Column 1".into(), "Column 2".into()],
                vec![String::new(); 2],
                vec![String::new(); 2],
            ],
            align: vec![Align::Auto; 2],
        }
    }
    pub fn parse(source: &str) -> Result<Self, &'static str> {
        let mut lines = source.lines();
        let invalid =
            "This table has unsupported structure. Edit it in Markdown to keep all content.";
        let header = fields(lines.next().ok_or(invalid)?);
        let separators = fields(lines.next().ok_or(invalid)?);
        if header.len() != separators.len() || header.len() > LIMIT {
            return Err(invalid);
        }
        let mut align = Vec::new();
        for part in separators {
            let left = part.starts_with(':');
            let right = part.ends_with(':');
            let core = part.strip_prefix(':').unwrap_or(&part);
            let core = core.strip_suffix(':').unwrap_or(core);
            if core.is_empty() || !core.bytes().all(|b| b == b'-') {
                return Err(invalid);
            }
            align.push(match (left, right) {
                (true, true) => Align::Center,
                (false, true) => Align::Right,
                (true, false) => Align::Left,
                _ => Align::Auto,
            });
        }
        let mut rows = vec![header];
        for line in lines {
            if (rows.len() + 1) * align.len() > LIMIT {
                return Err("This table exceeds the 20,000-cell limit. Edit it in Markdown.");
            }
            let mut row = fields(line);
            if row.len() > align.len() || line.trim().is_empty() {
                return Err(invalid);
            }
            row.resize(align.len(), String::new());
            rows.push(row);
        }
        Ok(Self { rows, align })
    }
    pub fn markdown(&self) -> String {
        let mut out = Vec::new();
        for (r, row) in self.rows.iter().enumerate() {
            out.push(format!(
                "| {} |",
                row.iter()
                    .map(|s| escape(s))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
            if r == 0 {
                out.push(format!(
                    "| {} |",
                    self.align
                        .iter()
                        .map(|a| match a {
                            Align::Left => ":---",
                            Align::Auto => "---",
                            Align::Center => ":---:",
                            Align::Right => "---:",
                        })
                        .collect::<Vec<_>>()
                        .join(" | ")
                ));
            }
        }
        out.join("\n")
    }
    pub fn change(&mut self, column: bool, change: Change) {
        for cell in self.rows.iter_mut().skip(1).flatten() {
            if cell.trim_start().starts_with('=') {
                *cell = crate::calculation::rewrite(cell, column, change);
            }
        }
        let width = self.align.len();
        if column {
            change.apply(&mut self.align, || Align::Auto);
            for row in &mut self.rows {
                change.apply(row, String::new)
            }
        } else {
            change.apply(&mut self.rows, || vec![String::new(); width]);
        }
    }
    pub fn paste(&mut self, (r, c): Cell, source: &str) -> Result<(), &'static str> {
        let data = tsv(source)?;
        let width = self
            .align
            .len()
            .max(c + data.iter().map(Vec::len).max().unwrap_or(0));
        let height = self.rows.len().max(r + data.len());
        if width * height > LIMIT {
            return Err("Paste would exceed the 20,000-cell limit.");
        }
        self.align.resize(width, Align::Auto);
        self.rows.resize(height, Vec::new());
        for row in &mut self.rows {
            row.resize(width, String::new());
        }
        for (i, row) in data.into_iter().enumerate() {
            for (j, value) in row.into_iter().enumerate() {
                self.rows[r + i][c + j] = value;
            }
        }
        Ok(())
    }
}

// A Markdown table row must remain one physical line. Use the same escapes
// as a quoted spreadsheet cell, without interpreting quotes or splitting cells.
pub fn single_cell_paste(text: &str) -> Result<String, &'static str> {
    if text.len() > MAX_PASTE_BYTES {
        return Err("Paste is too large.");
    }
    Ok(text
        .replace("\r\n", "\n")
        .replace(['\r', '\n'], "<br>")
        .replace('\t', "&#9;"))
}

// Spreadsheet clipboards use tab-separated text and doubled quotes.
fn tsv(text: &str) -> Result<Vec<Vec<String>>, &'static str> {
    if text.len() > MAX_PASTE_BYTES {
        return Err("Paste is too large.");
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut it = text.strip_suffix('\n').unwrap_or(&text).chars().peekable();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut value = String::new();
    let mut quoted = false;
    let tabular = text.contains('\t');
    let mut cells = 1;
    let mut start = true;
    while let Some(ch) = it.next() {
        if quoted {
            match ch {
                '"' if it.peek() == Some(&'"') => {
                    it.next();
                    value.push('"');
                }
                '"' => quoted = false,
                '\n' => value.push_str("<br>"),
                '\t' => value.push_str("&#9;"),
                _ => value.push(ch),
            }
        } else if ch == '\t' || ch == '\n' {
            cells += 1;
            if cells > LIMIT {
                return Err("Paste would exceed the 20,000-cell limit.");
            }
            row.push(std::mem::take(&mut value));
            if ch == '\n' {
                rows.push(std::mem::take(&mut row));
            }
            start = true;
            continue;
        } else if ch == '"' && start && tabular {
            quoted = true;
        } else {
            value.push(ch)
        }
        start = false;
    }
    if quoted {
        return Err("Check the quoted cells in the pasted data.");
    }
    row.push(value);
    rows.push(row);
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escaped_markdown_round_trip() {
        let raw = r"Vare | 値 | Total
:--- | :---: | ---:
**Øl** | `a\|b` | [€](https://example.org)
a\|b | 1 | 2";
        let table = Sheet::parse(raw).unwrap();
        assert_eq!(Sheet::parse(&table.markdown()).unwrap(), table);
        assert!(Sheet::parse("|x|\n|--|\n|x|y|").is_err());
    }
    #[test]
    fn paste_expands_and_preserves_quoted_data() {
        let mut sheet = Sheet::blank();
        sheet
            .paste((2, 1), "Æ\t\"one\ntwo\"\r\n3\t4|5\r\n")
            .unwrap();
        assert_eq!(sheet.rows[2][2], "one<br>two");
        assert_eq!(Sheet::parse(&sheet.markdown()).unwrap().rows[3][2], "4\\|5");
        assert_eq!(letter(26), "AA");
    }
}
