//! Headers, footers and contents numbers use the same shaped text across
//! layout trials. Resolve dynamic fields first. Placement and collision
//! checks still use the current page geometry and the actual ink bounds.
use super::*;

const MAX_LINES: usize = 2048;
const MAX_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Kind {
    Margin,
    Contents,
}

#[derive(Hash, PartialEq, Eq)]
struct Key {
    kind: Kind,
    text: String,
    face: Face,
    digits: Digits,
    size: u64,
}

#[derive(Clone)]
struct Measured {
    line: Line,
    offset: f64,
    width: f64,
}

struct Entry {
    measured: Measured,
    used: bool,
}

#[derive(Default)]
pub(super) struct Cache {
    entries: HashMap<Key, Entry>,
    bytes: usize,
    #[cfg(test)]
    hits: usize,
}

impl Cache {
    pub(super) fn finish(&mut self) {
        self.entries.retain(|key, entry| {
            if std::mem::take(&mut entry.used) {
                return true;
            }
            self.bytes -= key.text.capacity();
            false
        });
    }

    fn lookup(&mut self, key: &Key) -> Option<Measured> {
        let entry = self.entries.get_mut(key)?;
        entry.used = true;
        #[cfg(test)]
        {
            self.hits += 1;
        }
        Some(entry.measured.clone())
    }

    fn store(&mut self, key: Key, measured: &Measured) {
        let bytes = key.text.capacity();
        if self.entries.len() < MAX_LINES && self.bytes + bytes <= MAX_BYTES {
            self.bytes += bytes;
            self.entries.insert(
                key,
                Entry {
                    measured: measured.clone(),
                    used: true,
                },
            );
        }
    }
}

impl Typesetter {
    // LineCache belongs to one style and language. Contents numbers fit a
    // fixed column and align by advance. Margins align by visible ink.
    fn page_field(&mut self, kind: Kind, text: String, face: Face) -> Option<Measured> {
        let size = match kind {
            Kind::Margin => self.style.margin_size,
            Kind::Contents => self.style.number_size,
        };
        let key = Key {
            kind,
            text,
            face,
            size: size.to_bits(),
            digits: self.digits,
        };
        if let Some(cache) = &self.line_cache
            && let Some(hit) = cache.borrow_mut().fields.lookup(&key)
        {
            return Some(hit);
        }
        let measured = match kind {
            Kind::Margin => {
                let line = self.unwrapped(&key.text, face, size)?;
                let (offset, width) = line.horizontal_ink();
                Measured {
                    line,
                    offset,
                    width,
                }
            }
            Kind::Contents => {
                let line = self.single(&key.text, face, size, 38.0)?;
                Measured {
                    offset: 0.,
                    width: line.width,
                    line,
                }
            }
        };
        if let Some(cache) = &self.line_cache {
            cache.borrow_mut().fields.store(key, &measured);
        }
        Some(measured)
    }

    pub(super) fn contents_number(&mut self, number: usize, face: Face) -> Option<Line> {
        self.page_field(Kind::Contents, number.to_string(), face)
            .map(|m| m.line)
    }
}

impl Page {
    pub(super) fn header_rule(&mut self, geometry: Geometry, y: f64, weight: f64) {
        self.0.push(Mark::Rect {
            x: geometry.left,
            y,
            w: geometry.content(),
            h: weight,
            radii: [0.; 2],
            ink: Ink::Rule,
        });
        self.0.push(Mark::Rect {
            x: geometry.left,
            y,
            w: 32.0,
            h: 1.8,
            radii: [0.; 2],
            ink: Ink::Accent,
        });
    }

    pub(super) fn margin_row(
        &mut self,
        geometry: Geometry,
        typesetter: &mut Typesetter,
        fields: [String; 3],
        face: Face,
        baseline: f64,
        mut report: impl FnMut(MarginIssue),
    ) {
        let mut intervals = [None; FieldPosition::ALL.len()];
        for (i, (position, value)) in FieldPosition::ALL.into_iter().zip(fields).enumerate() {
            if value.trim().is_empty() {
                continue;
            }
            let value = if value.contains(['\r', '\n', '\u{2028}', '\u{2029}']) {
                value
                    .replace("\r\n", " ")
                    .replace(['\r', '\n', '\u{2028}', '\u{2029}'], " ")
            } else {
                value
            };
            let Some(Measured {
                mut line,
                offset,
                width,
            }) = typesetter.page_field(Kind::Margin, value, face)
            else {
                continue;
            };
            let left = match position {
                FieldPosition::Left => geometry.left,
                FieldPosition::Center => (geometry.left + geometry.right - width) / 2.0,
                FieldPosition::Right => geometry.right - width,
            };
            let right = left + width;
            let tolerance = 1e-6;
            if left < geometry.left - tolerance || right > geometry.right + tolerance {
                report(MarginIssue::OutsideMargins(position));
            }
            for &(other, other_left, other_right) in intervals[..i].iter().flatten() {
                if right.min(other_right) - left.max(other_left) > tolerance {
                    report(MarginIssue::Overlap(other, position));
                }
            }
            intervals[i] = Some((position, left, right));
            line.tag.role = crate::pdf::TextRole::Artifact;
            self.0.push(Mark::Text {
                x: left - offset,
                baseline,
                line,
                ink: Ink::Muted,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{DocumentStyle, PaperSize};

    #[test]
    fn changed_fields_and_page_sizes_match_uncached_composition() {
        let mut preview = PreviewLayout::default();
        let mut doc = Document::default();
        // One column and no trials make publication an uncached reference.
        doc.settings.layout.disable_fine_tuning = true;
        doc.settings.contents = true;
        doc.settings.contents_own_page = true;
        doc.settings.header.left = "{pdf.author}\r\n{pdf.revision}".into();
        doc.settings.header.right = "{date} · {page}/{pages}".into();
        doc.settings.footer.right = "{page}".into();
        doc.settings.footer.show_on_contents = true;
        for (count, date, author, paper) in [
            (8, "01", "Åse", PaperSize::A4),
            (9, "02", "李 {page}", PaperSize::A5),
            (8, "03", "Anne", PaperSize::A4),
        ] {
            doc.text = (1..=count)
                .map(|n| format!("# Kapittel {n}"))
                .collect::<Vec<_>>()
                .join("\n\n<!-- linje:pagebreak -->\n\n");
            doc.settings.layout.paper = paper;
            doc.settings.pdf_metadata.author = author.into();
            doc.settings.pdf_metadata.revision = date.into();
            doc.settings.header.show_on_contents = count == 9;
            doc.settings.footer.left = "W".repeat(72);
            let blocks = crate::markdown::parse(&doc.text, None);
            let fresh = Paper::compose(&doc, &blocks, date, None, Some("nb"));
            assert_eq!(fresh.page_count(), count + 1);
            for _ in 0..2 {
                let warm = preview.compose(&doc, &blocks, date, None, Some("nb"));
                assert_eq!(warm.page_count(), fresh.page_count());
                assert_eq!(warm.warnings.header, fresh.warnings.header);
                assert_eq!(warm.warnings.footer, fresh.warnings.footer);
                assert!(!warm.warnings.footer.is_empty());
                for i in 0..fresh.page_count() {
                    assert_eq!(
                        warm.inspect_layout(i + 1).unwrap(),
                        fresh.inspect_layout(i + 1).unwrap()
                    );
                    assert!(
                        warm.preview(i, 400).pixels() == fresh.preview(i, 400).pixels(),
                        "page {}",
                        i + 1
                    );
                }
            }
            let cache = preview.line_cache(&doc.settings, Some("nb")).borrow();
            let has = |text: &str| cache.fields.entries.keys().any(|k| k.text == text);
            assert!(has(&format!("{author} {date}")));
            assert_eq!(has("10"), count == 9);
            assert!(cache.fields.hits > 0);
        }
        let nb = Rc::clone(preview.line_cache(&doc.settings, Some("nb")));
        let en = Rc::clone(preview.line_cache(&doc.settings, Some("en")));
        assert!(!Rc::ptr_eq(&nb, &en));
        doc.settings.document_style = Some(DocumentStyle::Literary);
        assert!(!Rc::ptr_eq(
            &en,
            preview.line_cache(&doc.settings, Some("en"))
        ));
    }

    #[test]
    fn field_reuse_distinguishes_number_formats_and_respects_limits() {
        let mut preview = PreviewLayout::default();
        let settings = Settings::default();
        let mut c = Composer::new(&settings, None, None);
        let face = c.metadata_face;
        let cache = preview.line_cache(&settings, None);
        let setter = &mut c.typesetter;
        setter.line_cache = Some(cache.clone());
        for digits in [Digits::Proportional, Digits::Tabular] {
            setter.digits = digits;
            setter.page_field(Kind::Margin, "12".into(), face).unwrap();
        }
        setter.contents_number(12, face).unwrap();
        setter.contents_number(12, face).unwrap();
        assert_eq!(cache.borrow().fields.hits, 1);
        assert_eq!(cache.borrow().fields.entries.len(), 3);
        cache.borrow_mut().finish();
        setter.contents_number(12, face).unwrap();
        cache.borrow_mut().finish();
        assert_eq!(cache.borrow().fields.entries.len(), 1);
        // A short value can come from a much larger metadata template.
        let mut large = String::with_capacity(MAX_BYTES + 1);
        large.push_str("Side 12");
        assert!(setter.page_field(Kind::Margin, large, face).is_some());
        assert_eq!(cache.borrow().fields.entries.len(), 1);
        cache.borrow_mut().finish();
        assert_eq!(cache.borrow().fields.bytes, 0);
    }
}
