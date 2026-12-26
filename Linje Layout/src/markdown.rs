use crate::source::{
    Frame, TypeSizes,
    fonts::{self, Family},
};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default)]
pub struct Paragraph {
    pub heading: usize,
    pub list: bool,
    pub list_depth: usize,
    pub runs: Vec<Run>,
}

pub struct Run {
    pub text: String,
    pub style: Inline,
}

impl Paragraph {
    fn words(&self) -> usize {
        // Skip the generated list marker and keep words spanning styles intact.
        let runs = &self.runs[usize::from(self.list)..];
        if let [run] = runs {
            return run.text.unicode_words().count();
        }
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        text.unicode_words().count()
    }

    fn flush(&mut self, out: &mut Vec<Self>) {
        let paragraph = std::mem::take(self);
        if !paragraph.runs.is_empty() {
            out.push(paragraph)
        }
    }
    fn append(&mut self, text: &str, bold: bool, italic: bool, code: bool) {
        self.runs.push(Run {
            text: text.to_owned(),
            style: Inline { bold, italic, code },
        });
    }
}

/// The original scale at 11 pt. An explicit size preserves the level's
/// proportions for leading and paragraph spacing, independent of body size.
pub fn metrics(sizes: TypeSizes, heading: usize, list: bool) -> (f64, f64, f64) {
    let (size, leading, gap) = match heading {
        1 => (23., 29., 24.),
        2 => (15.5, 21., 21.),
        3 => (12., 16.5, 16.),
        4..=6 => (11., 15., 12.),
        _ => (11., 11. * 1.49, if list { 2.5 } else { 8. }),
    };
    if heading > 0
        && let Some(points) = sizes.headings[heading - 1]
    {
        let scale = points / size;
        return (points, leading * scale, gap * scale);
    }
    let scale = sizes.body / 11.;
    (size * scale, leading * scale, gap * scale)
}

#[derive(Clone, Copy, Default)]
pub struct Inline {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
}

impl Inline {
    pub fn resolve(self, frame: &Frame, heading: usize, size: f64) -> (Family, bool, bool, f64) {
        if self.code {
            (fonts::MENLO, false, false, size * 0.92)
        } else if heading > 0 {
            (frame.headings, true, self.italic, size)
        } else {
            (frame.body, self.bold, self.italic, size)
        }
    }
}

enum Mark {
    Heading(usize),
    Bold,
    Italic,
    Code,
}

/// Byte ranges in the same normalized story that Core Text receives.
#[derive(Default)]
pub struct Markup {
    ranges: Vec<(std::ops::Range<usize>, Mark)>,
    pub words: usize,
}

impl Markup {
    pub fn headings(&self) -> impl Iterator<Item = (usize, std::ops::Range<usize>)> + '_ {
        self.ranges.iter().filter_map(|(range, mark)| match mark {
            Mark::Heading(level) => Some((*level, range.clone())),
            _ => None,
        })
    }

    pub fn at(&self, byte: usize) -> (usize, Inline) {
        let mut level = 0;
        let mut style = Inline::default();
        for (range, mark) in self.ranges.iter().take_while(|(r, _)| r.start <= byte) {
            if range.contains(&byte) {
                match mark {
                    Mark::Heading(n) => level = *n,
                    Mark::Bold => style.bold = true,
                    Mark::Italic => style.italic = true,
                    Mark::Code => style.code = true,
                }
            }
        }
        (level, style)
    }
}

pub fn paragraphs(text: &str, marks: &mut Markup) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let mut p = Paragraph::default();
    let (mut bold, mut italic) = (0usize, 0usize);
    let mut lists = Vec::new();
    let mut code_block = false;
    for (event, range) in Parser::new(text).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                p.flush(&mut out);
                p.heading = level as usize;
                marks.ranges.push((range, Mark::Heading(p.heading)));
            }
            Event::Start(Tag::List(start)) => {
                p.flush(&mut out);
                lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                p.flush(&mut out);
                p.list = true;
                p.list_depth = lists.len();
                if let Some(Some(i)) = lists.last_mut() {
                    p.append(&format!("{i}.  "), false, false, false);
                    *i += 1;
                } else {
                    p.append("•  ", false, false, false)
                }
            }
            Event::Start(Tag::Strong) => {
                marks.ranges.push((range, Mark::Bold));
                bold += 1;
            }
            Event::End(TagEnd::Strong) => bold -= 1,
            Event::Start(Tag::Emphasis) => {
                marks.ranges.push((range, Mark::Italic));
                italic += 1;
            }
            Event::End(TagEnd::Emphasis) => italic -= 1,
            Event::Start(Tag::CodeBlock(_)) => {
                p.flush(&mut out);
                marks.ranges.push((range, Mark::Code));
                code_block = true;
            }
            Event::End(TagEnd::CodeBlock) => {
                p.flush(&mut out);
                code_block = false;
            }
            Event::End(
                TagEnd::Heading(_) | TagEnd::Paragraph | TagEnd::Item | TagEnd::HtmlBlock,
            ) => p.flush(&mut out),
            Event::HardBreak => {
                let level = p.heading;
                p.flush(&mut out);
                p.heading = level;
            }
            Event::SoftBreak => p.append(" ", false, false, false),
            Event::Code(s) => {
                marks.ranges.push((range, Mark::Code));
                p.append(&s, bold > 0, italic > 0, true);
            }
            Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => {
                if code_block {
                    for line in s.lines() {
                        p.append(line, false, false, true);
                        p.flush(&mut out)
                    }
                } else {
                    p.append(&s, bold > 0, italic > 0, false)
                }
            }
            Event::Rule => {
                p.flush(&mut out);
                p.append("────────", false, false, false);
                p.flush(&mut out)
            }
            _ => {}
        }
    }
    p.flush(&mut out);
    marks.words = out.iter().map(Paragraph::words).sum();
    out
}
