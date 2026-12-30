use crate::document::Recovery;
use crate::editor::notebook::Layout;
use crate::file_io::{self, Revision};
use crate::locale::pick as tr;
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub auto_save: bool,
    pub line_numbers: bool,
    pub scroll_sync_paused: bool,
    pub locale: crate::locale::Locale,
    #[serde(flatten, with = "ark_desktop::preferences::theme")]
    pub theme: ark_desktop::chrome::Theme,
    pub editor_size: u8,
    pub suggested_name: crate::preferences::SuggestedName,
    pub default_folder: Option<PathBuf>,
    pub outline: bool,
    pub blank: bool,
    pub layout: Layout,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            auto_save: true,
            line_numbers: false,
            scroll_sync_paused: false,
            locale: Default::default(),
            theme: Default::default(),
            editor_size: 14,
            suggested_name: Default::default(),
            default_folder: None,
            outline: false,
            blank: true,
            // Layout::default() is also the on-disk meaning of a headerless notebook.
            layout: Layout {
                page: crate::document::Settings::default(),
                ..Layout::default()
            },
        }
    }
}
#[derive(Serialize, Deserialize)]
pub struct Note {
    pub path: Option<PathBuf>,
    revision: Option<Revision>,
    pub text: String,
    pub layout: Layout,
    saved: String,
    saved_layout: Layout,
    pub example: bool,
    #[serde(default)]
    bom: bool,
    #[serde(default)]
    crlf: bool,
}

impl crate::autosave::Source for Note {
    fn dirty(&self) -> bool {
        self.dirty()
    }
    fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    fn save_original(&mut self) -> io::Result<()> {
        let path = self.path.clone().ok_or_else(file_io::changed)?;
        self.save(&path)
    }
}

impl Note {
    pub fn new(layout: Layout, example: bool) -> Self {
        let text = if example {
            include_str!("../../examples/Studio.solve")
        } else {
            ""
        };
        Self {
            path: None,
            revision: None,
            text: text.to_string(),
            layout: layout.clone(),
            saved: text.to_string(),
            saved_layout: layout,
            example,
            bom: false,
            crlf: false,
        }
    }
    pub fn restore(store: &Recovery) -> io::Result<Option<Self>> {
        let Some(draft) = store.read_draft::<Self>()? else {
            return Ok(None);
        };
        if !draft.layout.valid() || !draft.saved_layout.valid() {
            return store.quarantine(tr(
                "Invalid draft settings",
                "Ugyldige innstillinger i utkast",
            ));
        }
        // A save can commit just before an interrupted recovery cleanup.
        if let Some(file) = draft.path.as_deref().and_then(|path| Self::open(path).ok())
            && file.text == draft.text
            && file.layout == draft.layout
            && file.crlf == draft.crlf
            && file.bom == draft.bom
        {
            store.clear()?;
            return Ok(None);
        }
        Ok(Some(draft))
    }
    fn check_name(path: &Path) -> io::Result<()> {
        if ark_desktop::native::is_tall(path) {
            Ok(())
        } else {
            Err(io::Error::other(tr(
                "Choose a .solve notebook.",
                "Velg en .solve-notatbok.",
            )))
        }
    }
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::check_name(path)?;
        let path = path.canonicalize()?;
        Self::check_name(&path)?;
        let (bytes, revision) = file_io::read(&path)?;
        let bom = bytes.starts_with('\u{feff}');
        let crlf = bytes.contains("\r\n")
            && bytes
                .match_indices('\n')
                .all(|(i, _)| i > 0 && bytes.as_bytes()[i - 1] == b'\r');
        let (text, layout) = Layout::decode(bytes.strip_prefix('\u{feff}').unwrap_or(&bytes))
            .map_err(io::Error::other)?;
        Ok(Self {
            path: Some(path),
            revision: Some(revision),
            saved: text.clone(),
            text,
            layout: layout.clone(),
            saved_layout: layout,
            example: false,
            bom,
            crlf,
        })
    }
    pub fn title(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_name)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                if self.example {
                    tr("Studio workshop.solve", "Studioverksted.solve").into()
                } else {
                    tr("Untitled.solve", "Uten navn.solve").into()
                }
            })
    }
    pub fn dirty(&self) -> bool {
        self.text != self.saved || self.layout != self.saved_layout
    }
    pub(super) fn original_revision(&self) -> Option<&Revision> {
        self.revision.as_ref()
    }
    pub(super) fn changed_on_disk(&mut self) -> bool {
        file_io::external_change(self.path.as_deref(), &mut self.revision).unwrap_or(true)
    }
    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        Self::check_name(path)?;
        let target = file_io::output_path(path).map_err(|e| file_io::save_error(path, e))?;
        let current = file_io::destination(&target).map_err(|e| file_io::save_error(&target, e))?;
        // A Save As dialog can return the original path, with a different spelling.
        let original = self
            .path
            .as_deref()
            .is_some_and(|path| file_io::same_path(path, &target))
            || self
                .revision
                .as_ref()
                .zip(current.as_ref())
                .is_some_and(|(a, b)| a.same_file(b));
        if original
            && !self
                .revision
                .as_ref()
                .zip(current.as_ref())
                .is_some_and(|(a, b)| a.matches_saved(b))
        {
            return Err(io::Error::other(tr(
                "The notebook changed on disk. Use Save As… with another name to keep both versions.",
                "Notatboken er endret på disken. Velg Lagre som… med et annet navn for å beholde begge.",
            )));
        }
        self.commit(target, current.as_ref())
    }

    pub(super) fn commit(
        &mut self,
        target: PathBuf,
        expected: Option<&Revision>,
    ) -> io::Result<()> {
        Self::check_name(&target)?;
        let mut output = self.layout.encode(&self.text);
        if self.crlf {
            output = output.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        if self.bom {
            output.insert(0, '\u{feff}');
        }
        let revision = file_io::write_checked(&target, output.as_bytes(), expected)?;
        self.path = Some(target);
        self.revision = Some(revision);
        self.saved.clone_from(&self.text);
        self.saved_layout.clone_from(&self.layout);
        self.example = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_notebooks_save_contemporary_and_headerless_files_keep_technical() {
        use crate::document::DocumentStyle;
        let layout = Preferences::default().layout;
        assert_eq!(layout.page.style_id(), DocumentStyle::Contemporary);
        let (text, restored) = Layout::decode(&layout.encode("År = 2")).unwrap();
        assert_eq!(text, "År = 2");
        assert_eq!(restored, layout);
        let (_, old) = Layout::decode(&text).unwrap();
        assert_eq!(old.page.style_id(), DocumentStyle::Technical);
        assert_eq!(old.encode(&text), text);
    }

    #[test]
    fn appearance_preserves_existing_settings() {
        let mut prefs: Preferences =
            serde_json::from_str(r#"{"dark":true,"auto_save":false}"#).unwrap();
        assert!(prefs.theme == crate::chrome::Theme::Dark && !prefs.auto_save);
        assert_eq!(prefs.editor_size, 14);
        prefs.theme = crate::chrome::Theme::System;
        prefs.editor_size = 22;
        assert_eq!(
            prefs,
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap()
        );
    }

    #[test]
    fn damaged_settings_preserve_the_draft_without_blocking_later_recovery() {
        let dir = std::env::temp_dir().join(format!("tall-damaged-{}", std::process::id()));
        let store = Recovery::for_window(&dir).unwrap();
        let mut note = Note::new(Layout::default(), false);
        note.text = "12 + 2".into();
        note.layout.digits = Some(13);
        store.store_draft(&note).unwrap();
        assert!(Note::restore(&store).is_err());
        assert!(store.can_start_fresh());
        assert_eq!(
            std::fs::read(dir.join("draft.damaged-0.json")).unwrap(),
            serde_json::to_vec(&note).unwrap()
        );
        note.layout.digits = Some(2);
        store.store_draft(&note).unwrap();
        assert_eq!(Note::restore(&store).unwrap().unwrap().text, note.text);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn checked_overwrite_preserves_encoding_and_rejects_later_edits() {
        let path = std::env::temp_dir().join(format!("Linje Solve ø {}.solve", std::process::id()));
        std::fs::write(&path, "\u{feff}A = 3\r\n").unwrap();
        let mut note = Note::open(&path).unwrap();
        assert_eq!(note.text, "A = 3\n");
        note.text.push_str("A + 4\n");
        let old = file_io::revision(&path).unwrap();
        std::fs::write(&path, "external").unwrap();
        assert!(note.commit(path.clone(), Some(&old)).is_err());
        assert!(note.dirty());
        let latest = file_io::revision(&path).unwrap();
        note.commit(path.clone(), Some(&latest)).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "\u{feff}A = 3\r\nA + 4\r\n"
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn timestamp_only_changes_are_safe_but_changed_aliases_are_not() {
        let dir = std::env::temp_dir().join(format!("ark alias ø {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Ære.solve");
        let alias = dir.join("Copy.solve");
        let mut note = Note::new(Layout::default(), false);
        note.text = "12 + 3".into();
        note.save(&path).unwrap();
        note.text = "local".into();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(500))
            .unwrap();
        assert!(!note.changed_on_disk());
        assert!(note.dirty());
        note.save(&path).unwrap();
        std::fs::hard_link(&path, &alias).unwrap();
        std::fs::write(&path, "other").unwrap();
        assert!(note.changed_on_disk());
        assert!(note.save(&alias).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "other");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn external_change_recovery_and_copy() {
        let dir = std::env::temp_dir().join(format!("tall-session-{}", std::process::id()));
        let store = Recovery::for_window(&dir).unwrap();
        let path = dir.join("Ære.solve");
        let mut note = Note::new(Layout::default(), true);
        note.save(&path).unwrap();
        note.text.push_str("\n3 + 2");
        note.layout.digits = Some(3);
        store.store_draft(&note).unwrap();
        let mut draft = Note::restore(&store).unwrap().unwrap();
        assert!(draft.save(&dir.join("wrong.md")).is_err());
        std::fs::write(&path, "external").unwrap();
        assert!(draft.save(&path).is_err());
        assert!(draft.dirty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "external");
        let copy = dir.join("Copy.solve");
        draft.save(&copy).unwrap();
        assert!(!draft.dirty());
        let opened = Note::open(&copy).unwrap();
        assert_eq!(opened.layout, note.layout);
        assert_eq!(opened.text, note.text);
        store.store_draft(&opened).unwrap();
        assert!(Note::restore(&store).unwrap().is_none());
        assert!(store.can_start_fresh());
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
