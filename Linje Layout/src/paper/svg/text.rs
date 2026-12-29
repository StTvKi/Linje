//! Preserve line breaks, baselines and styled run advances. The recipient supplies fonts.
use super::*;

struct Span<'a> {
    text: &'a str,
    family: &'a str,
    bold: bool,
    italic: bool,
    size: f64,
    x: f64,
    advance: f64,
}

fn emit(out: &mut String, line: &Line, span: Span<'_>) {
    if span.text.trim().is_empty() {
        return;
    }
    let x = line.x + span.x;
    let y = line.y;
    let family = xml(span.family);
    let size = span.size;
    write!(
        out,
        r#"<tspan x="{x:.4}" y="{y:.4}" font-family="{family}" font-size="{size:.4}""#
    )
    .unwrap();
    if span.bold {
        out.push_str(r#" font-weight="bold""#);
    }
    if span.italic {
        out.push_str(r#" font-style="italic""#);
    }
    if span.advance > 0. {
        write!(
            out,
            r#" textLength="{:.4}" lengthAdjust="spacingAndGlyphs""#,
            span.advance
        )
        .unwrap();
    }
    write!(out, ">{}</tspan>", xml(span.text)).unwrap();
}

#[cfg(windows)]
pub(super) fn draw(out: &mut String, _: &Paper, b: &Block) -> io::Result<()> {
    for line in &b.lines {
        let color = hex(b.frame.text_color(line.tag.is_heading()));
        write!(out, r#"<text xml:space="preserve" fill="{color}">"#).unwrap();
        for (text, face, size, x, advance) in line.native.positioned_runs() {
            let (family, bold, italic) = fonts::svg_face(face);
            emit(
                out,
                line,
                Span {
                    text,
                    family,
                    bold,
                    italic,
                    size,
                    x,
                    advance,
                },
            );
        }
        out.push_str("</text>\n");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn draw(out: &mut String, paper: &Paper, b: &Block) -> io::Result<()> {
    // Only the first fragment owns the Markdown. Native line ranges use UTF-16,
    // including on continuation pages. Never index a UTF-8 string with them.
    let f = &b.frame;
    let story = if !f.text.is_empty() {
        &f.text
    } else {
        &paper
            .blocks
            .iter()
            .find(|other| other.frame.line == f.line)
            .unwrap()
            .frame
            .text
    };
    let paragraphs = markdown::paragraphs(story, &mut markdown::Markup::default());
    let mut previous = None;
    let mut units = Vec::new();
    let mut runs = Vec::new();
    let invalid = || {
        io::Error::other(ark_desktop::locale::pick(
            "Could not match text to the page.",
            "Kunne ikke knytte teksten til siden.",
        ))
    };
    for line in &b.lines {
        let p = paragraphs.get(line.paragraph).ok_or_else(invalid)?;
        if previous != Some(line.paragraph) {
            previous = Some(line.paragraph);
            units.clear();
            runs.clear();
            for run in &p.runs {
                let start = units.len();
                units.extend(run.text.encode_utf16());
                runs.push((start..units.len(), run.style));
            }
        }
        let size = markdown::metrics(f.sizes, p.heading, p.list).0;
        let color = hex(f.text_color(line.tag.is_heading()));
        write!(out, r#"<text xml:space="preserve" fill="{color}">"#).unwrap();
        // The line is retained by the measured block throughout these calls.
        let range = unsafe { CTLineGetStringRange(line.native.0) };
        let start = range.location as usize;
        let end = start
            .checked_add(range.length as usize)
            .filter(|&i| i <= units.len())
            .ok_or_else(invalid)?;
        let offset = |i| unsafe {
            CTLineGetOffsetForStringIndex(line.native.0, i as isize, std::ptr::null_mut())
        };
        for (run, style) in &runs[runs.partition_point(|(r, _)| r.end <= start)..] {
            if run.start >= end {
                break;
            }
            let a = run.start.max(start);
            let b = run.end.min(end);
            let text = String::from_utf16(&units[a..b]).map_err(|_| invalid())?;
            let (family, bold, italic, size) = style.resolve(f, p.heading, size);
            let (left, right) = (offset(a), offset(b));
            emit(
                out,
                line,
                Span {
                    text: &text,
                    family: family.name,
                    bold,
                    italic,
                    size,
                    x: left.min(right),
                    advance: (right - left).abs(),
                },
            );
        }
        out.push_str("</text>\n");
    }
    Ok(())
}
