//! A note has one native reference. Later citations use a bookmark and
//! NOTEREF so the definition is never duplicated or numbered twice.
use super::*;
use ark_desktop::{
    document::{NoteNumbering, NotePlacement, NoteSettings},
    markdown::{Block, BlockKind},
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Foot,
    End,
}

impl Kind {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Foot => "footnote",
            Self::End => "endnote",
        }
    }
}

#[derive(Default)]
pub(super) struct NotesPart {
    pub rels: media::Relationships,
    pub content: String,
}

pub(super) struct Notes {
    parts: [NotesPart; 2],
    end_ids: HashSet<usize>,
    end_position: Option<NotePlacement>,
    numbering: NoteNumbering,
    counts: [usize; 2],
    pending_section: bool,
    labels: HashMap<usize, String>,
    heading_count: usize,
    pub has_repeats: bool,
}

impl Notes {
    pub fn new(blocks: &[Block], settings: &NoteSettings) -> io::Result<Self> {
        let mut notes = Self {
            parts: Default::default(),
            end_ids: HashSet::new(),
            end_position: None,
            numbering: settings.numbering,
            counts: [0; 2],
            pending_section: false,
            labels: HashMap::new(),
            heading_count: 0,
            has_repeats: false,
        };
        // Definitions can follow the references and appear in any order.
        for block in blocks {
            if matches!(block.kind, BlockKind::Heading(_)) {
                notes.heading_count += 1;
            }
            let BlockKind::Footnote(id) = block.kind else {
                continue;
            };
            let placement = settings.placement_for(block.note_id.as_deref().unwrap_or(""));
            if placement == NotePlacement::Page {
                continue;
            }
            if notes
                .end_position
                .is_some_and(|position| position != placement)
            {
                return Err(Error::other(tr(
                    "Choose either chapter end or document end for all endnotes in Advanced Settings → Notes, or use PDF to keep both placements.",
                    "Velg enten kapittelslutt eller dokumentslutt for alle sluttnoter under Avanserte innstillinger → Noter, eller bruk PDF for å beholde begge plasseringene.",
                )));
            }
            if settings.numbering == NoteNumbering::Page {
                return Err(Error::other(tr(
                    "For Word endnotes, choose continuous or per-chapter numbering in Advanced Settings → Notes.",
                    "For sluttnoter i Word velger du fortløpende nummerering eller nummerering per kapittel under Avanserte innstillinger → Noter.",
                )));
            }
            notes.end_ids.insert(id);
            notes.end_position = Some(placement);
        }
        Ok(notes)
    }

    pub fn kind(&self, id: usize) -> Kind {
        if self.end_ids.contains(&id) {
            Kind::End
        } else {
            Kind::Foot
        }
    }

    pub fn part(&mut self, kind: Kind) -> &mut NotesPart {
        &mut self.parts[kind as usize]
    }

    // Word's chapter numbering and endnotes follow section boundaries.
    // A generated page inside a chapter must not silently move or restart them.
    pub fn check_boundary(&self, rest: &[Block]) -> io::Result<()> {
        if self.pending_section
            && rest
                .iter()
                .find(|b| {
                    !matches!(
                        b.kind,
                        BlockKind::Footnote(_)
                            | BlockKind::PageBreak
                            | BlockKind::Title(_)
                            | BlockKind::Contents { .. }
                    )
                })
                .is_some_and(|b| {
                    !matches!(b.kind, BlockKind::Heading(1)) || b.item || b.quote_depth > 0
                })
        {
            return Err(Error::other(tr(
                "A separate title or contents page would split a chapter with chapter notes in Word. Move the page before the next level-one heading or export PDF.",
                "En egen tittel- eller innholdsside vil dele et kapittel med kapittelnoter i Word. Flytt siden foran neste overskrift på nivå 1 eller eksporter PDF.",
            )));
        }
        Ok(())
    }

    // Avoid introducing sections for documents without chapter-dependent notes.
    pub fn split_before(&mut self, block: &Block) -> bool {
        if !matches!(block.kind, BlockKind::Heading(1)) || block.item || block.quote_depth != 0 {
            return false;
        }
        if self.numbering == NoteNumbering::Chapter {
            self.counts = [0; 2];
        }
        std::mem::take(&mut self.pending_section)
    }

    pub fn reference(&mut self, out: &mut String, id: usize) -> io::Result<()> {
        let style = r#"<w:vertAlign w:val="superscript"/>"#;
        if let Some(label) = self.labels.get(&id) {
            if self.numbering == NoteNumbering::Page {
                return Err(Error::other(tr(
                    "For repeated Word note references, choose continuous or per-chapter numbering in Advanced Settings → Notes.",
                    "For gjentatte notehenvisninger i Word velger du fortløpende nummerering eller nummerering per kapittel under Avanserte innstillinger → Noter.",
                )));
            }
            self.has_repeats = true;
            out.push_str(&format!(
                r#"<w:fldSimple w:instr=" NOTEREF LinjeNote{id} \f \h " w:dirty="true">"#
            ));
            content::run(out, label, style);
            out.push_str("</w:fldSimple>");
            return Ok(());
        }
        let kind = self.kind(id);
        self.pending_section |= self.numbering == NoteNumbering::Chapter
            || (matches!(kind, Kind::End) && self.end_position == Some(NotePlacement::Chapter));
        let tag = kind.tag();
        let count = &mut self.counts[kind as usize];
        *count += 1;
        let label = match kind {
            Kind::Foot => count.to_string(),
            Kind::End => paper::endnote_number(*count),
        };
        self.labels.insert(id, label);
        let bookmark = self.heading_count + id;
        out.push_str(&format!(r#"<w:bookmarkStart w:id="{bookmark}" w:name="LinjeNote{id}"/><w:r><w:rPr>{style}</w:rPr><w:{tag}Reference w:id="{id}"/></w:r><w:bookmarkEnd w:id="{bookmark}"/>"#));
        Ok(())
    }

    pub fn write(
        &self,
        zip: &mut Store,
        types: &mut String,
        rels: &mut String,
        settings: &mut String,
    ) -> io::Result<()> {
        let restart = match self.numbering {
            NoteNumbering::Continuous => "continuous",
            NoteNumbering::Page => "eachPage",
            NoteNumbering::Chapter => "eachSect",
        };
        for kind in [Kind::Foot, Kind::End] {
            let notes = &self.parts[kind as usize];
            if notes.content.is_empty() {
                continue;
            }
            let tag = kind.tag();
            let name = format!("{tag}s");
            let (pos, format) = match kind {
                Kind::Foot => ("pageBottom", "decimal"),
                Kind::End if self.end_position == Some(NotePlacement::Chapter) => {
                    ("sectEnd", "lowerRoman")
                }
                Kind::End => ("docEnd", "lowerRoman"),
            };
            settings.push_str(&format!(r#"<w:{tag}Pr><w:pos w:val="{pos}"/><w:numFmt w:val="{format}"/><w:numStart w:val="1"/><w:numRestart w:val="{restart}"/><w:{tag} w:id="-1"/><w:{tag} w:id="0"/></w:{tag}Pr>"#));
            let data = format!(
                r#"<w:{name} xmlns:w="{W}" xmlns:r="{R}" xmlns:m="{M}">
<w:{tag} w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:{tag}>
<w:{tag} w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{tag}>
{}</w:{name}>"#,
                notes.content
            );
            part(zip, types, &name, &name, &data)?;
            rels.push_str(&format!(
                r#"<Relationship Id="{name}" Type="{R}/{name}" Target="{name}.xml"/>"#
            ));
            if !notes.rels.xml.is_empty() {
                let xml = format!(
                    r#"<Relationships xmlns="{PACKAGE}">{}</Relationships>"#,
                    notes.rels.xml
                );
                zip.add(&format!("word/_rels/{name}.xml.rels"), xml.as_bytes())?;
            }
        }
        Ok(())
    }
}
