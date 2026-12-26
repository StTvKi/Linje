#[derive(Clone, Copy)]
pub enum AutomaticValue {
    Date,
    Page,
    Pages,
    Filename,
}

impl AutomaticValue {
    pub const ALL: [Self; 4] = [Self::Date, Self::Page, Self::Pages, Self::Filename];

    pub fn label(self) -> &'static str {
        match self {
            Self::Date => "Current Date",
            Self::Page => "Page Number",
            Self::Pages => "Total Pages",
            Self::Filename => "Filename",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Date => "{date}",
            Self::Page => "{page}",
            Self::Pages => "{pages}",
            Self::Filename => "{filename}",
        }
    }
}

pub fn evaluate_field(
    template: &str,
    date: &str,
    page: &str,
    pages: &str,
    filename: &str,
) -> String {
    evaluate_field_with(template, date, page, pages, filename, |_| None)
}

/// Substitute in a single pass. A value containing braces is always literal.
pub fn evaluate_field_with<'a>(
    template: &str,
    date: &str,
    page: &str,
    pages: &str,
    filename: &str,
    extra: impl Fn(&str) -> Option<&'a str>,
) -> String {
    let mut result = String::with_capacity(template.len());
    visit_fields(template, |literal, key| {
        let value = match key {
            Some("page") => page,
            Some("pages") => pages,
            Some("filename") => filename,
            Some("date") => date,
            Some(key) => extra(key).unwrap_or(literal),
            None => literal,
        };
        result.push_str(value);
    });
    result
}

/// Emit literal text and unescaped field tokens once. A reflowable format can
/// keep page counters live even though the final pagination is not known yet.
pub fn visit_fields(template: &str, mut emit: impl FnMut(&str, Option<&str>)) {
    let mut remaining = template;
    while let Some(brace) = remaining.find('{') {
        emit(&remaining[..brace], None);
        remaining = &remaining[brace..];
        if let Some(tail) = remaining.strip_prefix("{{") {
            emit("{", None);
            remaining = tail;
        } else if let Some((key, tail)) = remaining[1..].split_once(['{', '}'])
            && remaining.as_bytes()[key.len() + 1] == b'}'
        {
            emit(&remaining[..key.len() + 2], Some(key));
            remaining = tail;
        } else {
            emit("{", None);
            remaining = &remaining[1..];
        }
    }
    emit(remaining, None);
}
