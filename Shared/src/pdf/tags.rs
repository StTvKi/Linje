//! Logical roles come from the source, never font size or page coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextRole {
    #[default]
    Paragraph,
    Heading(u8),
    Artifact,
    Formula,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Member {
    #[default]
    Plain,
    // Generated cover and contents headings stand outside the body outline.
    FrontMatter,
    Label(usize),
    Body(usize),
    // Linje Layout draws the marker and body in a single text run.
    Item(usize),
    Cell {
        table: usize,
        row: usize,
        column: usize,
        columns: usize,
    },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TextTag {
    pub role: TextRole,
    pub(crate) member: Member,
    pub continued: bool,
}

impl TextTag {
    pub fn new(level: usize, continued: bool) -> Self {
        let role = match level {
            1..=6 => TextRole::Heading(level as u8),
            _ => TextRole::Paragraph,
        };
        Self {
            role,
            continued,
            member: Member::Plain,
        }
    }

    pub fn with_list_depth(mut self, depth: usize) -> Self {
        if depth > 0 {
            self.member = Member::Item(depth);
        }
        self
    }

    pub fn is_heading(self) -> bool {
        matches!(self.role, TextRole::Heading(_))
    }
}

#[cfg(windows)]
pub use windows::WindowsTags;

#[cfg(windows)]
mod windows {
    use super::*;
    use krilla::{
        surface::Surface,
        tagging::{ArtifactType, ContentTag, SpanTag, Tag, TagGroup, TagTree},
    };

    /// Krilla needs one owner for every marked sequence. Join wrapped lines
    /// in the tree while keeping the original per-line ActualText for extraction.
    #[derive(Default)]
    pub struct WindowsTags {
        tree: TagTree,
        pub(crate) order: crate::pdf::ReadingOrder,
        current: Option<(TextRole, TagGroup)>,
    }

    impl WindowsTags {
        fn flush(&mut self) {
            if let Some((_, group)) = self.current.take() {
                self.tree.push(group);
            }
        }

        pub fn begin(&mut self, s: &mut Surface, tag: TextTag, text: &str) {
            if !tag.continued || self.current.as_ref().is_none_or(|(r, _)| *r != tag.role) {
                self.flush();
                let group = match tag.role {
                    TextRole::Heading(level) => TagGroup::new(Tag::Hn(
                        std::num::NonZeroU16::new(level.into()).unwrap(),
                        None,
                    )),
                    TextRole::Paragraph => TagGroup::new(Tag::P),
                    TextRole::Formula => TagGroup::new(Tag::Formula(Some(text.into()))),
                    TextRole::Artifact => {
                        // ReadingOrder converts this unnumbered span to an
                        // Artifact with ActualText. Krilla cannot nest both.
                        s.start_alt_text(text);
                        return;
                    }
                };
                self.order.push(tag);
                self.current = Some((tag.role, group));
            }
            let id = s.start_tagged(ContentTag::Span(
                SpanTag::empty().with_actual_text(Some(text)),
            ));
            self.current.as_mut().unwrap().1.push(id);
        }

        pub fn end(&self, s: &mut Surface) {
            if self.current.is_none() {
                s.end_alt_text();
            } else {
                s.end_tagged();
            }
        }

        pub fn artifact(s: &mut Surface) {
            s.start_tagged(ContentTag::Artifact(ArtifactType::Other));
        }

        pub fn layer_image(&mut self, alt: &str) {
            self.order.layer_image(alt);
        }

        pub fn image(&mut self, s: &mut Surface, alt: &str) {
            self.flush();
            if alt.trim().is_empty() {
                Self::artifact(s);
            } else {
                let mut group = TagGroup::new(Tag::Figure(Some(alt.into())));
                group.push(s.start_tagged(ContentTag::Other));
                self.tree.push(group);
            }
        }

        pub fn append_to(mut self, tree: &mut TagTree, order: &mut crate::pdf::ReadingOrder) {
            self.flush();
            order.append(self.order);
            tree.children.append(&mut self.tree.children);
        }
    }
}
