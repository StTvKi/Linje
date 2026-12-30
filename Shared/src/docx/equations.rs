//! Office Math from the same expression tree as the preview. Keep the
//! equation editable even when it sits inside a link, table or note.
use super::{Error, io, tr, xml};
use crate::markdown::Span;
use crate::math::{Accent, Expression, Variant};

pub(super) fn inline(out: &mut String, expression: &Expression) {
    out.push_str("<m:oMath>");
    write(out, expression, false, Variant::Normal);
    out.push_str("</m:oMath>");
}

pub(super) fn display(out: &mut String, spans: &[Span]) -> io::Result<()> {
    let expression = match spans {
        [span] => span.math.as_deref(),
        _ => None,
    }
    .ok_or_else(|| {
        let source = spans.first().map_or("", |s| s.text.trim());
        let excerpt: String = source.chars().take(80).collect();
        let message = tr(
            "Check this display equation before exporting to Word.",
            "Kontroller denne frittstående formelen før eksport til Word.",
        );
        Error::other(format!("{message} {excerpt}"))
    })?;
    out.push_str(r#"<m:oMathPara><m:oMathParaPr><m:jc m:val="center"/></m:oMathParaPr><m:oMath>"#);
    write(out, expression, true, Variant::Normal);
    out.push_str("</m:oMath></m:oMathPara>");
    Ok(())
}

fn run(out: &mut String, text: &str, variant: Variant) {
    if text.is_empty() {
        return;
    }
    out.push_str("<m:r>");
    match variant {
        Variant::Normal => (),
        Variant::Text => out.push_str("<m:rPr><m:nor/></m:rPr>"),
        Variant::Bold => out.push_str(r#"<m:rPr><m:sty m:val="b"/></m:rPr>"#),
        Variant::Roman | Variant::Operator => out.push_str(r#"<m:rPr><m:sty m:val="p"/></m:rPr>"#),
    }
    out.push_str(r#"<m:t xml:space="preserve">"#);
    out.push_str(&xml(text));
    out.push_str("</m:t></m:r>");
}

fn write(out: &mut String, expression: &Expression, display: bool, variant: Variant) {
    match expression {
        Expression::Text(text) => run(out, text, variant),
        Expression::Operator(symbol) => run(
            out,
            symbol,
            if symbol.is_ascii() {
                Variant::Operator
            } else {
                variant
            },
        ),
        Expression::Space(mu) => run(
            out,
            match mu {
                36 => "  ",
                18 => " ",
                ..=0 => "",
                _ => " ",
            },
            variant,
        ),
        Expression::Styled(style, value) => write(out, value, display, *style),
        Expression::Fenced(left, value, right) => {
            let delimiter = |ch: &char| {
                if *ch == '.' {
                    String::new()
                } else {
                    ch.to_string()
                }
            };
            out.push_str(&format!(
                r#"<m:d><m:dPr><m:begChr m:val="{}"/><m:endChr m:val="{}"/></m:dPr><m:e>"#,
                delimiter(left),
                delimiter(right)
            ));
            write(out, value, display, variant);
            out.push_str("</m:e></m:d>");
        }
        Expression::Row(row) => {
            // The parser usually emits one Text per character.
            let mut text = String::new();
            for item in row {
                if let Expression::Text(value) = item {
                    text.push_str(value);
                } else {
                    run(out, &text, variant);
                    text.clear();
                    write(out, item, display, variant);
                }
            }
            run(out, &text, variant);
        }
        Expression::Fraction(_, top, bottom) => {
            out.push_str("<m:f><m:num>");
            write(out, top, false, variant);
            out.push_str("</m:num><m:den>");
            write(out, bottom, false, variant);
            out.push_str("</m:den></m:f>");
        }
        Expression::Root(degree, value) => {
            out.push_str("<m:rad>");
            if let Some(degree) = degree {
                out.push_str("<m:deg>");
                write(out, degree, false, variant);
                out.push_str("</m:deg>");
            } else {
                out.push_str(r#"<m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/>"#);
            }
            out.push_str("<m:e>");
            write(out, value, false, variant);
            out.push_str("</m:e></m:rad>");
        }
        Expression::Accent(Accent::Bar, value) => {
            out.push_str(r#"<m:bar><m:barPr><m:pos m:val="top"/></m:barPr><m:e>"#);
            write(out, value, false, variant);
            out.push_str("</m:e></m:bar>");
        }
        Expression::Accent(accent, value) => {
            let mark = match accent {
                Accent::Hat => '\u{302}',
                Accent::Tilde => '\u{303}',
                Accent::Dot => '\u{307}',
                Accent::DoubleDot => '\u{308}',
                Accent::Vector => '\u{20d7}',
                Accent::Bar => unreachable!(),
            };
            out.push_str(&format!(
                r#"<m:acc><m:accPr><m:chr m:val="{mark}"/></m:accPr><m:e>"#
            ));
            write(out, value, false, variant);
            out.push_str("</m:e></m:acc>");
        }
        Expression::Scripts { base, sub, sup } => {
            // A sum, product or limit has bounds but no bound operand in the parser.
            // Keep the next term independent instead of guessing its scope.
            if display && base.takes_limits() {
                if sup.is_some() {
                    out.push_str("<m:limUpp><m:e>");
                }
                if sub.is_some() {
                    out.push_str("<m:limLow><m:e>");
                }
                write(out, base, false, variant);
                if let Some(sub) = sub {
                    out.push_str("</m:e><m:lim>");
                    write(out, sub, false, variant);
                    out.push_str("</m:lim></m:limLow>");
                }
                if let Some(sup) = sup {
                    out.push_str("</m:e><m:lim>");
                    write(out, sup, false, variant);
                    out.push_str("</m:lim></m:limUpp>");
                }
                return;
            }
            let tag = match (sub, sup) {
                (Some(_), Some(_)) => "sSubSup",
                (Some(_), None) => "sSub",
                (None, Some(_)) => "sSup",
                (None, None) => return write(out, base, display, variant),
            };
            out.push_str(&format!("<m:{tag}><m:e>"));
            write(out, base, false, variant);
            out.push_str("</m:e>");
            if let Some(sub) = sub {
                out.push_str("<m:sub>");
                write(out, sub, false, variant);
                out.push_str("</m:sub>");
            }
            if let Some(sup) = sup {
                out.push_str("<m:sup>");
                write(out, sup, false, variant);
                out.push_str("</m:sup>");
            }
            out.push_str(&format!("</m:{tag}>"));
        }
        Expression::Matrix { rows, fence } => {
            if let Some((left, right)) = fence {
                out.push_str(&format!(r#"<m:d><m:dPr><m:begChr m:val="{left}"/><m:endChr m:val="{right}"/></m:dPr><m:e>"#));
            }
            let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
            out.push_str(&format!(r#"<m:m><m:mPr><m:plcHide m:val="1"/><m:mcs><m:mc><m:mcPr><m:count m:val="{columns}"/><m:mcJc m:val="center"/></m:mcPr></m:mc></m:mcs></m:mPr>"#));
            for row in rows {
                out.push_str("<m:mr>");
                for cell in row {
                    out.push_str("<m:e>");
                    write(out, cell, false, variant);
                    out.push_str("</m:e>");
                }
                for _ in row.len()..columns {
                    out.push_str("<m:e/>");
                }
                out.push_str("</m:mr>");
            }
            out.push_str("</m:m>");
            if fence.is_some() {
                out.push_str("</m:e></m:d>");
            }
        }
    }
}
