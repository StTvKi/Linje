use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Token {
    #[default]
    Plain,
    Keyword,
    String,
    Comment,
    Number,
}

pub fn tokens(code: &str, language: &str) -> Vec<(Range<usize>, Token)> {
    let language = language.to_ascii_lowercase();
    let slash = matches!(
        language.as_str(),
        "rust"
            | "rs"
            | "swift"
            | "c"
            | "cpp"
            | "c++"
            | "java"
            | "js"
            | "javascript"
            | "ts"
            | "typescript"
            | "go"
    );
    let hash = matches!(
        language.as_str(),
        "python" | "py" | "sh" | "bash" | "zsh" | "ruby" | "yaml" | "yml" | "toml"
    );
    let sql = language == "sql";
    if !(slash || hash || sql || language == "json") {
        return Vec::new();
    }

    const KEYWORDS: &[&str] = &[
        "as",
        "async",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "def",
        "do",
        "else",
        "enum",
        "export",
        "false",
        "finally",
        "fn",
        "for",
        "from",
        "func",
        "function",
        "if",
        "impl",
        "import",
        "in",
        "interface",
        "let",
        "loop",
        "match",
        "mod",
        "mut",
        "new",
        "nil",
        "none",
        "null",
        "package",
        "pass",
        "pub",
        "raise",
        "return",
        "self",
        "static",
        "struct",
        "switch",
        "throw",
        "trait",
        "true",
        "try",
        "type",
        "use",
        "var",
        "where",
        "while",
        "with",
        "yield",
    ];
    const SQL: &[&str] = &[
        "select", "from", "where", "join", "on", "as", "group", "order", "by", "and", "or", "not",
        "null", "insert", "into", "update", "delete", "create", "table", "values", "set", "having",
        "limit", "distinct", "union", "with",
    ];
    let mut result = Vec::new();
    let mut cursor = 0;
    while cursor < code.len() {
        let remaining = &code[cursor..];
        let ch = remaining.chars().next().unwrap();
        let (length, token) = if (slash && remaining.starts_with("//"))
            || (hash && ch == '#')
            || (sql && remaining.starts_with("--"))
        {
            (
                remaining.find('\n').unwrap_or(remaining.len()),
                Token::Comment,
            )
        } else if (slash || sql) && remaining.starts_with("/*") {
            (
                remaining[2..]
                    .find("*/")
                    .map_or(remaining.len(), |end| end + 4),
                Token::Comment,
            )
        } else if matches!(ch, '"' | '\'' | '`') {
            let mut length = ch.len_utf8();
            let mut escaped = false;
            for tail in remaining[ch.len_utf8()..].chars() {
                if tail == '\n' && ch != '`' {
                    break;
                }
                length += tail.len_utf8();
                if tail == ch && !escaped {
                    break;
                }
                escaped = tail == '\\' && !escaped;
            }
            (length, Token::String)
        } else if ch.is_alphanumeric() || ch == '_' {
            let length: usize = remaining
                .chars()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                .map(char::len_utf8)
                .sum();
            let word = &remaining[..length];
            let token =
                if ch.is_ascii_digit() && word.chars().all(|ch| ch.is_ascii_digit() || ch == '_') {
                    Token::Number
                } else if if sql {
                    SQL.contains(&word.to_ascii_lowercase().as_str())
                } else {
                    KEYWORDS.contains(&word)
                        || (language == "python" || language == "py")
                            && matches!(word, "True" | "False" | "None")
                } {
                    Token::Keyword
                } else {
                    Token::Plain
                };
            (length, token)
        } else {
            (ch.len_utf8(), Token::Plain)
        };
        if token != Token::Plain {
            result.push((cursor..cursor + length, token));
        }
        cursor += length;
    }
    result
}
