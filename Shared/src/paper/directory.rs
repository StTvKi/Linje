// A directory is composed from literal strings, never interpreted as Markdown.
// Use the same typesetter, style metrics, PDF outlines and page marks as prose.
use super::*;
use crate::locale::pick as tr;

pub struct Directory {
    pub title: String,
    pub label: String,
    pub summary: String,
    pub count: String,
    pub groups: Vec<Group>,
}
pub struct Group {
    pub name: String,
    pub items: Vec<Item>,
}
pub struct Item {
    pub title: String,
    pub reference: String,
    pub path: String,
    pub detail: String,
}

struct Band {
    line: Line,
    ink: Ink,
    height: f64,
    right: Option<Line>,
}
impl Band {
    fn draw(self, c: &mut Composer, x: f64, width: f64) {
        if let Some(r) = self.right {
            c.line(x + width - r.width, c.y, self.height, r, Ink::Accent);
        }
        c.line(x, c.y, self.height, self.line, self.ink);
        c.y += self.height;
    }
}
type Lines = VecDeque<Band>;

fn height(lines: &Lines) -> f64 {
    lines.iter().map(|l| l.height).sum()
}

fn wrap(c: &mut Composer, text: &str, face: Face, size: f64, width: f64, ink: Ink) -> Lines {
    if text.is_empty() {
        return Lines::new();
    }
    c.typesetter
        .lines(&[plain(text)], face, size, width)
        .into_iter()
        .map(|line| {
            let height = (size * 1.34).max(line.ascent + line.descent + 1.);
            Band {
                line,
                ink,
                height,
                right: None,
            }
        })
        .collect()
}

struct Flow {
    width: f64,
    top: f64,
    x: f64,
    columns: bool,
    pad: f64,
    label: String,
    headings: Vec<Heading>,
}
impl Flow {
    fn next(&mut self, c: &mut Composer) {
        let g = c.geometry;
        if self.columns && self.x == g.left {
            self.x = g.right - self.width;
            c.y = self.top;
        } else {
            c.pages.push(Page::default());
            self.x = g.left;
            c.y = g.top;
            self.top = c.y;
        }
    }
    fn draw(&mut self, c: &mut Composer, lines: Lines) {
        for line in lines {
            if c.y + line.height > c.geometry.bottom {
                self.next(c);
            }
            line.draw(c, self.x, self.width);
        }
    }

    fn item(&self, c: &mut Composer, item: &Item) -> Lines {
        let size = c.body_size.clamp(10., 13.);
        let small = (size * 0.81).clamp(8.5, 10.5);
        let reference = c
            .typesetter
            .unwrapped(
                &item.reference,
                c.secondary_body_face.with_emphasis(true, false),
                small,
            )
            .filter(|line| line.width > 0. && line.width <= self.width * 0.40);
        let avail = self.width - reference.as_ref().map_or(0., |r| r.width + 12.);
        let mut row = wrap(c, &item.title, c.body_face, size * 1.08, avail, Ink::Body);
        if let Some(first) = row.front_mut()
            && reference.is_some()
        {
            first.right = reference;
        } else {
            row.extend(wrap(
                c,
                &item.reference,
                c.secondary_body_face,
                small,
                self.width,
                Ink::Accent,
            ));
        }
        row.extend(wrap(
            c,
            &item.path,
            c.secondary_body_face,
            small,
            self.width,
            Ink::Muted,
        ));
        row.extend(wrap(
            c,
            &item.detail,
            c.secondary_body_face,
            small,
            self.width,
            Ink::Body,
        ));
        row
    }

    fn group(&mut self, c: &mut Composer, group: &Group, last: bool) {
        let mut rows = group
            .items
            .iter()
            .map(|item| self.item(c, item))
            .collect::<VecDeque<_>>();
        let Some(first) = rows.front() else { return };
        let heading = if group.name.is_empty() {
            self.label.clone()
        } else {
            group.name.clone()
        };
        let h = c.style.headings[1];
        let face = h.family.regular().with_emphasis(h.bold, h.italic);
        let heading_lines = |c: &mut Composer| {
            wrap(
                c,
                &heading,
                face,
                h.size.clamp(13., 17.),
                self.width,
                Ink::Accent,
            )
        };
        let mut title = heading_lines(c);
        for (index, band) in title.iter_mut().enumerate() {
            band.line.tag = crate::pdf::TextTag::new(2, index > 0);
        }
        let mut head_height = height(&title) + 7.;
        let pad = self.pad;
        let row_height = |r: &Lines| height(r) + pad * 2.;
        let full = c.geometry.bottom - c.geometry.top;
        let opening = row_height(first);
        let pair = opening + rows.get(1).map_or(0., row_height);
        let reserve = if head_height + pair <= full {
            pair
        } else {
            opening.min((full - head_height).max(32.))
        };
        if c.y > self.top && c.y + 15. + head_height + reserve > c.geometry.bottom {
            self.next(c);
        }
        if c.y > self.top {
            c.y += 15.;
        }
        if c.y + head_height + opening > c.geometry.bottom
            && head_height + opening <= full
            && self.top > c.geometry.top
        {
            // A short opening column under a deep masthead cannot hold a normal item.
            self.x = c.geometry.right - self.width;
            self.next(c);
        }
        if let Some(line) = title.front()
            && c.y + line.height > c.geometry.bottom
        {
            self.next(c);
        }
        c.mark(Mark::Destination {
            heading: self.headings.len(),
            x: self.x,
            y: c.y,
        });
        self.headings.push(Heading {
            omit_from_contents: false,
            block: 0,
            source: None,
            level: 1,
            number: String::new(),
            text: heading.clone(),
            page_number: c.pages.len(),
        });
        self.draw(c, title);
        c.y += 6.;
        c.rect(
            self.x,
            c.y,
            self.width,
            c.style.table.head_rule.max(0.6),
            Ink::Accent,
        );
        c.y += 1.;
        // Exceptionally long category paths are printed in full once.
        let repeated = if head_height > full * 0.25 {
            tr("Continued", "Fortsettelse")
        } else {
            &heading
        };
        let width = self.width;
        let repeat = |c: &mut Composer| {
            wrap(
                c,
                repeated,
                face,
                h.size.clamp(13., 17.),
                width,
                Ink::Accent,
            )
        };
        head_height = height(&repeat(c)) + 7.;
        let mut left = rows.iter().map(row_height).sum::<f64>();
        let mut count = 0;
        while let Some(mut row) = rows.pop_front() {
            let space = c.geometry.bottom - c.y;
            let needed = row_height(&row);
            // When the last two fit together, move them as a pair instead of
            // leaving a lone item at the top of the following page or column.
            let pair = needed + rows.front().map_or(0., row_height);
            let carry = rows.len() == 1 && count >= 2 && pair > space && pair + head_height <= full;
            // Balance the last pair of columns only when all remaining entries
            // fit on this page. Never add another page for visual balance.
            let balance = last
                && self.columns
                && self.x == c.geometry.left
                && count >= 2
                && !rows.is_empty()
                && left + head_height <= c.geometry.bottom - self.top
                && c.y + needed > self.top + head_height + left;
            left -= needed;
            if count > 0 && (needed > space || carry || balance) {
                self.next(c);
                let repeated = repeat(c);
                self.draw(c, repeated);
                c.y += 6.;
                c.rect(
                    self.x,
                    c.y,
                    self.width,
                    c.style.table.head_rule.max(0.6),
                    Ink::Accent,
                );
                c.y += 1.;
                count = 0;
            }
            c.y += self.pad;
            while let Some(line) = row.pop_front() {
                if c.y + line.height > c.geometry.bottom {
                    self.next(c);
                    let repeated = repeat(c);
                    self.draw(c, repeated);
                    c.y += 5.;
                }
                line.draw(c, self.x, self.width);
            }
            c.y += self.pad;
            if c.y <= c.geometry.bottom {
                c.rect(
                    self.x,
                    c.y,
                    self.width,
                    c.style.table.row_rule.clamp(0.28, 0.55),
                    Ink::Rule,
                );
            }
            count += 1;
        }
    }
}

impl Directory {
    pub fn compose(&self, settings: &Settings, date: &str) -> Paper {
        crate::platform::pool(|| {
            let mut c = Composer::new(settings, None, None);
            let g = c.geometry;
            let width = g.content();
            let mut flow = Flow {
                width,
                x: g.left,
                top: g.top,
                columns: false,
                pad: (c.style.table.y_pad + 1.).clamp(4., 8.),
                label: self.label.clone(),
                headings: vec![],
            };
            let label_face = c.metadata_face.with_emphasis(true, false);
            let mut caption = wrap(
                &mut c,
                &self.label.to_uppercase(),
                label_face,
                9.5,
                width,
                Ink::Accent,
            );
            if !self.count.is_empty() {
                if let Some(first) = caption.front_mut()
                    && let Some(count) = c.typesetter.unwrapped(&self.count, label_face, 9.5)
                    && count.width + first.line.width + 12. < width
                {
                    first.right = Some(count);
                } else {
                    caption.extend(wrap(
                        &mut c,
                        &self.count,
                        label_face,
                        9.5,
                        width,
                        Ink::Accent,
                    ));
                }
            }
            if !caption.is_empty() {
                flow.draw(&mut c, caption);
                c.y += 6.;
                c.rect(g.left, c.y, width, 0.55, Ink::Accent);
                c.y += 9.;
            }
            let h = c.style.headings[0];
            let mut title = wrap(
                &mut c,
                &self.title,
                h.family.regular().with_emphasis(h.bold, h.italic),
                h.size.clamp(23., 34.),
                width,
                Ink::Body,
            );
            for (index, band) in title.iter_mut().enumerate() {
                band.line.tag = crate::pdf::TextTag::new(1, index > 0);
            }
            flow.draw(&mut c, title);
            if !self.summary.is_empty() {
                c.y += 4.;
                let secondary = c.metadata_face;
                let summary = wrap(&mut c, &self.summary, secondary, 10.5, width, Ink::Muted);
                flow.draw(&mut c, summary);
            }
            c.y += 21.;
            if c.y + 92. > g.bottom {
                flow.next(&mut c);
            }
            flow.top = c.y;
            if (settings.layout.landscape || c.style.two_columns) && width >= 428. {
                flow.columns = true;
                flow.width = (width - 27.) / 2.;
            }
            for (index, group) in self.groups.iter().enumerate() {
                flow.group(&mut c, group, index + 1 == self.groups.len());
            }
            // A literal running title avoids interpreting braces in a project
            // name as page tokens. The full title always appears on page one.
            if c.pages.len() > 1 && !self.title.is_empty() {
                let face = c.metadata_face;
                for page in &mut c.pages {
                    if let Some(mut line) =
                        c.typesetter
                            .unwrapped(&self.title, face, c.style.margin_size)
                        && line.width < width - 80.
                    {
                        line.tag.role = crate::pdf::TextRole::Artifact;
                        page.0.push(Mark::Text {
                            x: g.left,
                            baseline: (g.bottom + 39.).min(g.height - 12.),
                            line,
                            ink: Ink::Muted,
                        });
                    }
                }
            }
            let mut paper = c.finish_document(
                self.title.clone(),
                &flow.headings,
                GeneratedPages::default(),
                "",
                date,
            );
            paper.creator = crate::native::Product::Studio;
            paper
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{DocumentStyle, PaperSize};

    #[test]
    fn long_directory_entries_flow_inside_each_page() {
        let directory = Directory {
            title: "A long project name with spaces ".repeat(3),
            label: "Directory".into(),
            summary: "A project".into(),
            count: "3 files".into(),
            groups: vec![Group {
                name: "Operations and incident response".into(),
                items: (0..3)
                    .map(|n| Item {
                        title: format!("Report {n}"),
                        path: format!("Accounts/{} budget.md", "ab_".repeat(40)),
                        detail: if n == 1 {
                            "Description of the incident with more details. ".repeat(90)
                        } else {
                            "Short".into()
                        },
                        reference: "001 / B".into(),
                    })
                    .collect(),
            }],
        };
        for style in DocumentStyle::ALL {
            let mut settings = Settings {
                document_style: Some(style),
                ..Default::default()
            };
            settings.layout.paper = PaperSize::A5;
            settings.layout.landscape = true;
            let paper = directory.compose(&settings, "Today");
            assert!(paper.page_count() > 2);
            let g = paper.geometry;
            for page in &paper.pages {
                let mut body = 0;
                for mark in &page.0 {
                    if let Mark::Text {
                        x, baseline, line, ..
                    } = mark
                    {
                        // Margin text is positioned by visible ink, including
                        // the side bearings of the first and last glyphs.
                        let (offset, width) = if *baseline > g.bottom {
                            line.horizontal_ink()
                        } else {
                            (0., line.width)
                        };
                        assert!(
                            x + offset >= g.left - 0.1 && x + offset + width <= g.right + 0.5,
                            "{}: {x} + {offset} + {width} > {}",
                            style.label(),
                            g.right
                        );
                        if *baseline < g.bottom + 10. {
                            assert!(*baseline <= g.bottom && *baseline >= g.top);
                            body += 1;
                        }
                    }
                }
                assert!(body > 1);
            }
        }
    }
}
