use crate::locale::pick as tr;
use std::{collections::HashSet, time::Instant};

use eframe::egui::{self, RichText, Stroke};
#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2_app_kit::NSSpellChecker;
#[cfg(target_os = "macos")]
use objc2_foundation::{NSRange, NSString};

use crate::{
    dialog, markdown,
    preferences::{self, ProofingLanguage},
    toolbar::{self, Navigation},
    writing::{self, Match},
};

#[cfg(windows)]
mod windows_review;
pub use ark_desktop::shortcuts::*;
#[cfg(windows)]
use windows_review::NativeReview;
#[derive(Default)]
pub struct Review {
    source: String,
    revision: Option<u64>,
    language: Option<ProofingLanguage>,
    native: Option<NativeReview>,
    matches: Vec<Match>,
    current: usize,
    suggestions: Vec<String>,
    ignored: HashSet<String>,
    error: Option<&'static str>,
    pending: Option<Instant>,
    advance_to: Option<usize>,
    reveal: bool,
}

impl Review {
    pub fn ready(&self, revision: u64) -> bool {
        self.revision == Some(revision)
    }

    pub fn changed(&mut self, refresh_at: Instant) {
        self.pending = Some(refresh_at);
    }

    pub fn refresh(
        &mut self,
        ctx: &egui::Context,
        document: &crate::document::Document,
        revision: u64,
        language: ProofingLanguage,
    ) {
        let language_changed = self.language != Some(language);
        if !language_changed && self.ready(revision) {
            return;
        }
        if !language_changed
            && self.advance_to.is_none()
            && let Some(wait) = self
                .pending
                .and_then(|at| at.checked_duration_since(Instant::now()))
        {
            ctx.request_repaint_after(wait);
            return;
        }
        self.pending = None;
        let advance = self.advance_to.take();
        let start = if language_changed {
            0
        } else {
            advance
                .or_else(|| {
                    self.matches
                        .get(self.current)
                        .map(|found| rebase(&self.source, &document.text, found.bytes.start))
                })
                .unwrap_or(0)
        };
        let blocks = markdown::parse_shared(&document.text, document.path.as_deref());
        let proofing = proofing_text(&document.text, &blocks);
        self.source.clone_from(&document.text);
        self.revision = Some(revision);
        self.language = Some(language);
        self.native = None;
        self.matches.clear();
        self.error = None;
        if !proofing.trim().is_empty() {
            match NativeReview::check(proofing, &self.source, language, &self.ignored) {
                Ok((native, matches)) => {
                    self.native = Some(native);
                    self.matches = matches;
                }
                Err(error) => self.error = Some(error),
            }
        }
        self.current = self
            .matches
            .partition_point(|found| found.bytes.end <= start);
        self.reveal |= language_changed || advance.is_some();
        self.load_suggestions();
    }

    pub fn can_previous(&self) -> bool {
        self.current > 0
    }

    pub fn can_next(&self) -> bool {
        self.current < self.matches.len()
    }

    pub fn navigate(&mut self, previous: bool) {
        if previous && self.can_previous() {
            self.current -= 1;
        } else if !previous && self.can_next() {
            self.current += 1;
        } else {
            return;
        }
        self.load_suggestions();
        self.request_reveal();
    }

    pub fn ignore(&mut self) {
        if let Some(found) = self.matches.get(self.current) {
            let word = self.source[found.bytes.clone()].to_lowercase();
            let start = found.bytes.end;
            self.matches
                .retain(|found| self.source[found.bytes.clone()].to_lowercase() != word);
            self.ignored.insert(word);
            self.current = self
                .matches
                .partition_point(|found| found.bytes.end <= start);
            self.load_suggestions();
            self.request_reveal();
        }
    }

    pub fn correct(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &mut String,
        suggestion: usize,
    ) -> bool {
        let Some((found, replacement)) = self
            .matches
            .get(self.current)
            .zip(self.suggestions.get(suggestion))
        else {
            return false;
        };
        let original = &self.source[found.bytes.clone()];
        if *text != self.source || replacement == original {
            return false;
        }
        let new_end = found.chars.start + replacement.chars().count();
        writing::edit_with_undo(ctx, id, text, |text, mut selection| {
            text.replace_range(found.bytes.clone(), replacement);
            for cursor in [&mut selection.primary, &mut selection.secondary] {
                if cursor.index.0 >= found.chars.end {
                    cursor.index.0 = new_end + (cursor.index.0 - found.chars.end);
                } else if cursor.index.0 > found.chars.start {
                    cursor.index.0 = new_end;
                }
            }
            selection
        });
        self.advance_to = Some(found.bytes.start + replacement.len());
        true
    }

    fn load_suggestions(&mut self) {
        self.suggestions = self
            .native
            .as_ref()
            .zip(self.matches.get(self.current))
            .map_or_else(Vec::new, |(native, found)| native.suggestions(found));
    }

    fn request_reveal(&mut self) {
        self.reveal = true;
    }

    pub fn mark(&mut self, revision: u64) -> Option<Mark<'_>> {
        if !self.ready(revision) {
            return None;
        }
        let reveal = std::mem::take(&mut self.reveal);
        self.matches
            .get(self.current)
            .map(|found| Mark { found, reveal })
    }

    pub fn bar(
        &self,
        ui: &mut egui::Ui,
        revision: u64,
        language: &mut Option<ProofingLanguage>,
        default: ProofingLanguage,
    ) -> (Option<ReviewAction>, bool) {
        let ready = self.ready(revision);
        toolbar::editor_tool_bar(ui, |ui| {
            let found = self.matches.get(self.current).filter(|_| ready);
            let navigation = ui
                .horizontal_wrapped(|ui| {
                    if !ready {
                        dialog::status(
                            ui,
                            tr("Updating spelling review…", "Oppdaterer stavekontroll…"),
                        );
                    } else if let Some(error) = self.error {
                        dialog::status(ui, error);
                    } else if let Some(found) = found {
                        let word = &self.source[found.bytes.clone()];
                        ui.add(egui::Label::new(RichText::new(word).strong()).truncate())
                            .on_hover_text(word);
                        dialog::status(
                            ui,
                            &crate::locale::tr_format!(
                                "{} of {}",
                                "{} av {}",
                                self.current + 1,
                                self.matches.len()
                            ),
                        );
                    } else {
                        dialog::status(
                            ui,
                            tr("Spelling review complete.", "Stavekontrollen er fullført."),
                        );
                    }
                    let navigation = toolbar::editor_navigation(
                        ui,
                        [ready && self.can_previous(), ready && self.can_next()],
                        [
                            ui.ctx().format_shortcut(&PREVIOUS),
                            ui.ctx().format_shortcut(&NEXT),
                        ],
                    );
                    if ui.available_size_before_wrap().x < 132.0 {
                        ui.end_row();
                    }
                    preferences::language_picker(ui, language, Some(default)).on_hover_text(tr(
                        "Document language for spelling and callout titles",
                        "Dokumentspråk for stavekontroll og merknadstitler",
                    ));
                    navigation
                })
                .inner;
            let mut action = match navigation {
                Some(Navigation::Previous) => Some(ReviewAction::Previous),
                Some(Navigation::Next) => Some(ReviewAction::Next),
                _ => None,
            };
            if found.is_some() {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(egui::Button::new(tr("Ignore", "Ignorer")).frame(false))
                        .clicked()
                    {
                        action = Some(ReviewAction::Ignore);
                    }
                    for (index, suggestion) in self.suggestions.iter().enumerate() {
                        if ui.add(egui::Button::new(suggestion).wrap()).clicked() {
                            action = Some(ReviewAction::Correct(index));
                        }
                    }
                    if self.suggestions.is_empty() {
                        dialog::status(ui, tr("No suggestions", "Ingen forslag"));
                    }
                });
            }
            (action, navigation == Some(Navigation::Done))
        })
    }
}

#[derive(Clone, Copy)]
pub enum ReviewAction {
    Previous,
    Next,
    Ignore,
    Correct(usize),
}

pub struct Mark<'a> {
    found: &'a Match,
    reveal: bool,
}

impl Mark<'_> {
    pub fn show(&self, ui: &egui::Ui, output: &egui::text_edit::TextEditOutput) {
        let mut start = egui::text::CCursor::new(self.found.chars.start);
        start.prefer_next_row = true;
        let start = output.galley.layout_from_cursor(start);
        let mut end = egui::text::CCursor::new(self.found.chars.end);
        end.prefer_next_row = false;
        let end = output.galley.layout_from_cursor(end);
        let row_rect = |row_index: usize| {
            let row = &output.galley.rows[row_index];
            let left = if row_index == start.row {
                row.pos.x + row.x_offset(start.column)
            } else {
                row.rect().left()
            };
            let right = if row_index == end.row {
                row.pos.x + row.x_offset(end.column)
            } else {
                row.rect().right()
            };
            egui::Rect::from_min_max(
                egui::pos2(left, row.rect().top()),
                egui::pos2(right, row.rect().bottom()),
            )
            .translate(output.galley_pos.to_vec2())
        };
        if self.reveal {
            let rect = row_rect(start.row).union(row_rect(end.row));
            if !ui.clip_rect().contains_rect(rect) {
                ui.scroll_to_rect(rect, None);
            }
        }
        let color = ui.visuals().selection.stroke.color.gamma_multiply(0.60);
        for row in start.row..=end.row {
            let rect = row_rect(row);
            if rect.width() > 0.0 {
                ui.painter().rect_stroke(
                    rect,
                    2.0,
                    Stroke::new(1.0_f32, color),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
}

fn rebase(before: &str, after: &str, offset: usize) -> usize {
    let prefix: usize = before
        .chars()
        .zip(after.chars())
        .take_while(|(old, new)| old == new)
        .map(|(ch, _)| ch.len_utf8())
        .sum();
    if offset < prefix || before == after {
        return offset;
    }
    let suffix: usize = before[prefix..]
        .chars()
        .rev()
        .zip(after[prefix..].chars().rev())
        .take_while(|(old, new)| old == new)
        .map(|(ch, _)| ch.len_utf8())
        .sum();
    if offset >= before.len() - suffix {
        after.len() - (before.len() - offset)
    } else {
        prefix
    }
}

#[cfg(target_os = "macos")]
struct NativeReview {
    checker: Retained<NSSpellChecker>,
    text: Retained<NSString>,
    language: Option<Retained<NSString>>,
    index: Vec<(usize, usize)>,
}

#[cfg(target_os = "macos")]
impl NativeReview {
    fn check(
        proofing: String,
        source: &str,
        language: ProofingLanguage,
        ignored: &HashSet<String>,
    ) -> Result<(Self, Vec<Match>), &'static str> {
        let unavailable = tr(
            "The macOS spelling service is unavailable.",
            "Stavekontroll er utilgjengelig i macOS.",
        );
        let checker: Option<Retained<NSSpellChecker>> =
            unsafe { objc2::msg_send![objc2::class!(NSSpellChecker), sharedSpellChecker] };
        let checker = checker.ok_or(unavailable)?;
        let language = language.identifier().map(NSString::from_str);
        if let Some(language) = &language
            && !checker
                .availableLanguages()
                .iter()
                .any(|available| *available == **language)
        {
            return Err(tr(
                "This spelling language is unavailable in macOS.",
                "Dette språket er utilgjengelig for stavekontroll i macOS.",
            ));
        }
        let text = NSString::from_str(&proofing);
        let index = writing::utf16_index(source);
        let mut start = 0;
        let mut matches = Vec::new();
        let length = text.length();
        objc2::rc::autoreleasepool(|_| {
            while start < length {
                let mut word_count = -1;
                let range = unsafe {
                    checker.checkSpellingOfString_startingAt_language_wrap_inSpellDocumentWithTag_wordCount(
                        &text, start as isize, language.as_deref(), false, 0, &mut word_count,
                    )
                };
                if range.length == 0 {
                    if word_count < 0
                        && checker.countWordsInString_language(&text, language.as_deref()) < 0
                    {
                        return Err(unavailable);
                    }
                    break;
                }
                let found = writing::from_utf16(&index, range.location, range.length)
                    .filter(|_| range.location >= start)
                    .ok_or(unavailable)?;
                start = range.location + range.length;
                if !ignored.contains(&source[found.bytes.clone()].to_lowercase()) {
                    matches.push(found);
                }
            }
            Ok(())
        })?;
        Ok((
            Self {
                checker,
                text,
                language,
                index,
            },
            matches,
        ))
    }

    fn suggestions(&self, found: &Match) -> Vec<String> {
        let start = self.index[found.chars.start].0;
        let end = self.index[found.chars.end].0;
        self.checker
            .guessesForWordRange_inString_language_inSpellDocumentWithTag(
                NSRange::new(start, end - start),
                &self.text,
                self.language.as_deref(),
                0,
            )
            .map_or_else(Vec::new, |items| {
                items.iter().take(5).map(|item| item.to_string()).collect()
            })
    }
}

fn proofing_text(text: &str, blocks: &[crate::markdown::Block]) -> String {
    use markdown::BlockKind;
    let mut prose = vec![false; text.chars().count()];
    let mut include = |span: &markdown::Span| {
        let url = !span.text.contains(char::is_whitespace) && is_address(&span.text)
            || span
                .link
                .as_deref()
                .and_then(|link| link.strip_prefix("mailto:"))
                == Some(span.text.as_str());
        if !span.code
            && span.math.is_none()
            && span.footnote.is_none()
            && !url
            && let Some(range) = span.source.clone()
            && let Some(allowed) = prose.get_mut(range)
        {
            allowed.fill(true);
        }
    };
    for block in blocks {
        match &block.kind {
            BlockKind::Code | BlockKind::Math | BlockKind::PageBreak | BlockKind::Rule => {}
            BlockKind::TableRow { cells, .. } => cells.iter().flatten().for_each(&mut include),
            _ => block.spans.iter().for_each(&mut include),
        }
    }
    let mut result = String::with_capacity(text.len());
    for (token, space) in text
        .split_inclusive(char::is_whitespace)
        .scan(0, |offset, token| {
            let start = *offset;
            *offset += token.chars().count();
            Some((token, &prose[start..*offset]))
        })
    {
        let url = is_address(token.trim_start_matches(['<', '(', '[', '*', '_', '"', '\'']));
        for (character, &check) in token.chars().zip(space) {
            if character.is_whitespace()
                || check
                    && !url
                    && (character.is_alphanumeric()
                        || matches!(character, '\'' | '’' | '-' | '\u{0300}'..='\u{036f}'))
            {
                result.push(character);
            } else {
                result.extend(std::iter::repeat_n(' ', character.len_utf16()));
            }
        }
    }
    result
}

fn is_address(text: &str) -> bool {
    text.get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("www."))
        || text
            .get(..7)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("mailto:"))
        || text.split_once("://").is_some_and(|(scheme, _)| {
            scheme.starts_with(|ch: char| ch.is_ascii_alphabetic())
                && scheme
                    .bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'+' | b'-' | b'.'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_checks_prose_and_preserves_utf16_offsets() {
        let text = "# Ærlig heading\n\n🦀 **prose** and `ignore_this` with $x_2$ and [label](https://example.test/words).\n\n```mermaid\nflowchart TD\n```\n\n$$\\unsupported{invalid}$$\n\nFinal https://example.test/path and FTP://myserver.test.";
        let blocks = crate::markdown::parse_shared(text, None);
        let masked = proofing_text(text, &blocks);
        assert_eq!(masked.encode_utf16().count(), text.encode_utf16().count());
        for word in ["Ærlig", "heading", "prose", "label", "Final"] {
            let position =
                |source: &str| source[..source.find(word).unwrap()].encode_utf16().count();
            assert_eq!(position(&masked), position(text));
        }
        for syntax in [
            "ignore",
            "x_2",
            "flowchart",
            "unsupported",
            "invalid",
            "example",
            "mermaid",
            "myserver",
        ] {
            assert!(!masked.contains(syntax), "{syntax}: {masked:?}");
        }
    }

    fn fixture(source: &str, words: &[&str]) -> Review {
        let mut start = 0;
        let matches = words
            .iter()
            .map(|word| {
                let first = start + source[start..].find(word).unwrap();
                start = first + word.len();
                Match {
                    bytes: first..start,
                    chars: source[..first].chars().count()..source[..start].chars().count(),
                }
            })
            .collect();
        Review {
            source: source.into(),
            revision: Some(1),
            matches,
            ..Review::default()
        }
    }

    #[test]
    fn review_can_go_back_from_completion_and_ignore_all_instances() {
        let mut review = fixture("onee ONeE otherr", &["onee", "ONeE", "otherr"]);
        assert!(!review.can_previous());
        review.navigate(false);
        review.ignore();
        assert_eq!(review.ignored.len(), 1);
        assert!(!review.can_previous());
        assert_eq!(
            &review.source[review.matches[review.current].bytes.clone()],
            "otherr"
        );
        review.navigate(false);
        assert!(!review.can_next());
        assert!(review.can_previous());
        review.navigate(true);
        assert_eq!(review.current, 0);
    }

    #[test]
    fn correction_preserves_selection_supports_undo_and_rejects_stale_text() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("spelling-test");
        let mut text = String::from("🦀 spellling after");
        let mut review = fixture(&text, &["spellling"]);
        review.suggestions.push("spelling".into());
        let before = writing::cursors(12..17);
        let mut state = egui::text_edit::TextEditState::default();
        state.cursor.set_char_range(Some(before));
        state.store(&ctx, id);
        assert!(!review.correct(&ctx, id, &mut "🦀 spellling changed".into(), 0));
        assert!(review.correct(&ctx, id, &mut text, 0));
        assert_eq!(text, "🦀 spelling after");
        let state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
        let after = state.cursor.char_range().unwrap();
        assert_eq!(after, writing::cursors(11..16));
        let mut undoer = state.undoer();
        let undone = undoer.undo(&(after, text.clone())).unwrap().clone();
        assert_eq!(undone, (before, "🦀 spellling after".into()));
        assert_eq!(undoer.redo(&undone), Some(&(after, text)));
        assert!(review.mark(2).is_none());
        assert_eq!(
            rebase("🦀 spellling", "🦀 ÆØ spellling", "🦀 ".len()),
            "🦀 ÆØ ".len()
        );
    }

    #[test]
    fn review_bar_keeps_navigation_and_language_inside_a_narrow_window() {
        let review = Review {
            suggestions: [
                "skrivefeil",
                "stavefeilene",
                "stavefeilens",
                "stavefeils",
                "stavefeil",
            ]
            .map(str::to_owned)
            .into(),
            ..fixture("stavefiel", &["stavefiel"])
        };
        for (width, dark) in [180.0, 330.0, 690.0, 1100.0]
            .into_iter()
            .flat_map(|width| [(width, false), (width, true)])
        {
            let ctx = egui::Context::default();
            crate::chrome::install(&ctx, dark);
            crate::fonts::install_fonts(&ctx);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 460.0));
            let output = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        review.bar(ui, 1, &mut None, ProofingLanguage::Norwegian);
                    });
                },
            );
            for label in ["↑", "↓", "Done", "Ignore", "Norsk bokmål", "stavefeil"] {
                let (rect, clip) = output
                    .shapes
                    .iter()
                    .find_map(|shape| {
                        if let egui::Shape::Text(text) = &shape.shape
                            && text.galley.text() == label
                        {
                            Some((text.visual_bounding_rect(), shape.clip_rect))
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| panic!("missing {label} at width {width}"));
                assert!(
                    screen.contains_rect(rect) && clip.contains_rect(rect),
                    "{label}: {rect:?} at width {width}"
                );
            }
        }
    }
}
