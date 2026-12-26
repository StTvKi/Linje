//! A portable membership list. Only the scanner may supply a readable source.
use super::*;
use crate::inventory::{Gap, Problem};

use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct DocumentList {
    version: u32,
    pub files: Vec<String>,
}
pub fn parse<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<DocumentList>, D::Error> {
    let mut list = DocumentList::deserialize(d)?;
    list.files.sort();
    list.validate().map_err(serde::de::Error::custom)?;
    Ok(Some(list))
}
pub fn valid(s: &str) -> bool {
    library::markdown(Path::new(s))
        && s.split('/').all(|part| {
            let stem = part
                .split('.')
                .next()
                .unwrap_or_default()
                .trim_end()
                .to_uppercase();
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with(['.', ' '])
                && !part.to_lowercase().ends_with(".app")
                && !part.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
                && !part.chars().any(char::is_control)
                && !matches!(
                    stem.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                )
                && !(stem.len() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.ends_with(|c: char| c.is_ascii_digit()))
        })
}
fn invalid() -> io::Error {
    io::Error::other(tr(
        "Check document list version, duplicate names and relative paths.",
        "Sjekk dokumentlisteversjon, duplikater og relative stier.",
    ))
}
impl DocumentList {
    pub fn new(mut files: Vec<String>) -> Self {
        files.sort();
        Self { version: 1, files }
    }
    pub fn validate(&self) -> io::Result<()> {
        let mut seen = BTreeSet::new();
        if self.version != 1
            || self
                .files
                .iter()
                .any(|s| !valid(s) || !seen.insert(native::portable_name(s)))
        {
            return Err(invalid());
        }
        Ok(())
    }
    pub fn contains(&self, path: &Path) -> bool {
        categories::key(path).is_ok_and(|s| self.files.binary_search(&s).is_ok())
    }
    pub fn set(&mut self, key: &str, on: bool) {
        match self.files.binary_search_by(|p| p.as_str().cmp(key)) {
            Ok(i) if !on => {
                self.files.remove(i);
            }
            Err(i) if on => self.files.insert(i, key.to_owned()),
            _ => (),
        }
    }
}

impl project::Rules {
    pub fn forget_placement(&mut self, key: &str) {
        self.categories.documents.remove(key);
        self.reading_order.retain(|path| path != key);
    }

    pub fn reconnect(
        &mut self,
        pairs: &[(String, String)],
        remove: &BTreeSet<String>,
        add: &BTreeSet<String>,
    ) -> io::Result<()> {
        let mut next = self.clone();
        let list = next.document_list.as_mut().ok_or_else(invalid)?;
        for (old, new) in pairs {
            if !list.contains(Path::new(old)) || (old != new && list.contains(Path::new(new))) {
                return Err(invalid());
            }
            if old == new {
                continue;
            }
            list.set(old, false);
            list.set(new, true);
            next.reading_order.retain(|k| k != new);
            for key in &mut next.reading_order {
                if key == old {
                    key.clone_from(new)
                }
            }
            next.categories.documents.remove(new);
            if let Some(cat) = next.categories.documents.remove(old) {
                next.categories.documents.insert(new.clone(), cat);
            }
        }
        for key in remove {
            list.set(key, false);
        }
        for key in add {
            list.set(key, true);
            if !next.reading_order.is_empty() {
                next.reading_order.retain(|p| p != key);
                next.reading_order.push(key.clone())
            }
        }
        list.validate()?;
        for key in remove {
            next.forget_placement(key);
        }
        *self = next;
        Ok(())
    }
}
impl Library {
    pub fn fixed(&self) -> Option<&DocumentList> {
        self.project.as_ref()?.rules.document_list.as_ref()
    }
    pub fn organize(&mut self) {
        let Some(p) = self.project.as_deref() else {
            return;
        };
        let Some(list) = &p.rules.document_list else {
            return;
        };
        let mut absent: BTreeSet<PathBuf> = list.files.iter().map(PathBuf::from).collect();
        self.entries.retain_mut(|e| {
            if absent.remove(&e.source.relative) {
                true
            } else {
                self.inventory.others.push(e.source.clone());
                false
            }
        });
        for path in absent {
            self.inventory.gaps.push(Gap {
                category: p.rules.categories.effective(&path),
                problem: self.inventory.classify(&path),
                path,
                stamp: None,
                marked: false,
                matched: false,
            });
        }
    }
    pub fn refresh_members(&mut self, mut expected: BTreeMap<PathBuf, Gap>, old: &Library) {
        let fixed = self.fixed().is_some();
        if !fixed && old.fixed().is_some() {
            expected.clear()
        }
        for mut g in std::mem::take(&mut self.inventory.gaps) {
            if let Some(previous) = expected.remove(&g.path) {
                g.marked = previous.marked;
                g.stamp = previous.stamp;
                g.matched = previous.matched;
            }
            self.inventory.gaps.push(g)
        }
        let missing: BTreeSet<_> = old.inventory.gaps.iter().map(|g| &g.path).collect();
        self.entries.retain(|e| {
            let Some(mut g) = expected.remove(&e.source.relative) else {
                return true;
            };
            if missing.contains(&g.path)
                && !g
                    .stamp
                    .as_ref()
                    .is_some_and(|s| s.same_content(&e.source.stamp))
            {
                g.problem = Problem::Returned;
                self.inventory.others.push(e.source.clone());
                self.inventory.gaps.push(g);
                false
            } else {
                true
            }
        });
        if !fixed {
            for mut g in expected.into_values() {
                if let Some(p) = &self.project {
                    g.category = p.rules.categories.effective(&g.path);
                }
                g.problem = self.inventory.classify(&g.path);
                self.inventory.gaps.push(g)
            }
        }
        let known: BTreeSet<_> = old.inventory.others.iter().map(|s| &s.relative).collect();
        self.inventory
            .others
            .sort_by_key(|s| known.contains(&s.relative));
    }
    fn candidates(&self, rules: &project::Rules) -> BTreeSet<String> {
        self.entries
            .iter()
            .map(|e| &e.source.relative)
            .chain(self.inventory.others.iter().map(|s| &s.relative))
            .chain(self.inventory.gaps.iter().map(|g| &g.path))
            .filter_map(|p| categories::key(p).ok())
            .chain(rules.reading_order.iter().cloned())
            .chain(rules.categories.documents.keys().cloned())
            .collect()
    }
    fn permitted(&self, name: &str) -> bool {
        valid(name)
            && !self
                .inventory
                .excluded
                .iter()
                .any(|d| Path::new(name).starts_with(d))
    }
    pub fn initial_list(&self, rules: &project::Rules) -> DocumentList {
        DocumentList::new(
            self.candidates(rules)
                .into_iter()
                .filter(|s| self.permitted(s))
                .collect(),
        )
    }
    pub fn settings(&self, ui: &mut egui::Ui, rules: &mut project::Rules) {
        ui.separator();
        chrome::section(ui, tr("Documents", "Dokumenter"));
        let mut on = rules.document_list.is_some();
        ui.radio_value(&mut on, false, tr("Follow folder", "Følg mappen"));
        let complete = self.inventory.failed.is_empty() && !self.inventory.unsafe_project;
        ui.add_enabled_ui(complete || on, |ui| {
            ui.radio_value(
                &mut on,
                true,
                tr("Use fixed document list", "Bruk fast dokumentliste"),
            );
        });
        if !complete {
            ui.label(tr(
                "Resolve scan errors before confirming membership.",
                "Avklar lesefeil før du bekrefter dokumentlisten.",
            ));
        }
        if !on {
            rules.document_list = None;
            if self.fixed().is_some() {
                ui.label(tr(
                    "All readable files will be included. Missing paths will no longer be tracked.",
                    "Alle lesbare filer tas med. Manglende stier følges ikke lenger opp.",
                ));
                for s in &self.inventory.others {
                    ui.label(format!("+ {}", s.relative.display()));
                }
                for g in &self.inventory.gaps {
                    ui.label(format!("− {}", g.path.display()));
                }
            } else {
                ui.weak(tr(
                    "Include new files automatically.",
                    "Ta med nye filer automatisk.",
                ));
            }
            return;
        }
        ui.label(tr("Keep the hidden project file with the documents and images. Use Binder 0.27 or newer when sharing. Earlier versions include other files. History stays on this computer.","Behold den skjulte prosjektfilen sammen med dokumentene og bildene. Bruk Binder 0.27 eller nyere ved deling. Eldre versjoner tar med andre filer. Historikken blir på maskinen."));
        if self.fixed().is_some() {
            if rules.document_list.is_none() {
                rules.document_list = self.fixed().cloned()
            }
            ui.weak(tr(
                "Manage files from the Documents list.",
                "Administrer filer fra dokumentlisten.",
            ));
            return;
        }
        let candidates = self.candidates(rules);
        if rules.document_list.is_none() {
            rules.document_list = Some(self.initial_list(rules));
        }
        let list = rules.document_list.as_mut().unwrap();
        let available: BTreeSet<_> = self
            .entries
            .iter()
            .map(|e| e.source.relative.as_path())
            .collect();
        ui.strong(tr_format!(
            "{} included · Save to confirm",
            "{} inkludert · Lagre for å bekrefte",
            list.files.len()
        ));
        for path in candidates {
            let mut yes = list.contains(Path::new(&path));
            let label = if available.contains(Path::new(&path)) {
                path.clone()
            } else {
                format!(
                    "{} · {}",
                    path,
                    self.inventory.classify(Path::new(&path)).label()
                )
            };
            if ui
                .add_enabled(self.permitted(&path), egui::Checkbox::new(&mut yes, label))
                .changed()
            {
                list.set(&path, yes)
            }
        }
    }
}
