// Categories use relative document paths. They never perform file operations.
use crate::library::Entry;
use crate::locale::pick as tr;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Categories {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub follow_folders: bool,
    pub paths: BTreeSet<String>,
    pub documents: BTreeMap<String, String>,
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}
pub fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
pub fn below(path: &str, branch: &str) -> bool {
    branch.is_empty()
        || path == branch
        || path
            .strip_prefix(branch)
            .is_some_and(|s| s.starts_with('/'))
}
pub(super) fn key(path: &Path) -> io::Result<String> {
    let name = path.to_str().ok_or_else(|| {
        io::Error::other(tr(
            "The filename is not valid Unicode.",
            "Filnavnet er ikke gyldig Unicode.",
        ))
    })?;
    Ok(if cfg!(windows) {
        name.replace('\\', "/")
    } else {
        name.to_owned()
    })
}
fn valid(name: &str) -> bool {
    !name.is_empty()
        && !matches!(name, "." | "..")
        && !name.contains('/')
        && !name.chars().any(char::is_control)
}

impl Categories {
    pub fn validate(&self) -> io::Result<()> {
        if self.paths.iter().any(|p| {
            !valid(leaf(p))
                || (!parent(p).is_empty() && !self.paths.contains(parent(p)))
                || p.starts_with('/')
        }) || self
            .documents
            .iter()
            .any(|(file, path)| !self.paths.contains(path) || file.split('/').any(|s| !valid(s)))
        {
            return Err(io::Error::other(tr(
                "Check the category paths in the project file.",
                "Sjekk kategoristiene i prosjektfilen.",
            )));
        }
        Ok(())
    }
    pub fn get(&self, path: &Path) -> Option<&str> {
        self.documents.get(&key(path).ok()?).map(String::as_str)
    }
    pub fn effective(&self, path: &Path) -> Option<String> {
        if let Some(category) = self.get(path) {
            return Some(category.into());
        }
        if !self.follow_folders {
            return None;
        }
        key(path.parent()?)
            .ok()
            .filter(|name| !name.is_empty() && name.split('/').all(valid))
    }

    pub fn create(&mut self, under: &str, name: &str) -> io::Result<String> {
        let name = name.trim();
        if !valid(name) {
            return Err(io::Error::other(tr(
                "Enter a name without a slash.",
                "Skriv et navn uten skråstrek.",
            )));
        }
        if !under.is_empty() && !self.paths.contains(under) {
            return Err(io::Error::other(tr(
                "Choose a parent category.",
                "Velg en overordnet kategori.",
            )));
        }
        let path = if under.is_empty() {
            name.to_owned()
        } else {
            format!("{under}/{name}")
        };
        if !self.paths.insert(path.clone()) {
            return Err(io::Error::other(tr(
                "This category already exists.",
                "Denne kategorien finnes allerede.",
            )));
        }
        Ok(path)
    }
    pub fn assign(&mut self, entries: &[&Entry], category: &str) -> io::Result<()> {
        if !category.is_empty() && !self.paths.contains(category) {
            return Err(io::Error::other(tr(
                "Choose an existing category.",
                "Velg en eksisterende kategori.",
            )));
        }
        let keys = entries
            .iter()
            .map(|e| key(&e.source.relative))
            .collect::<io::Result<Vec<_>>>()?;
        for path in keys {
            if category.is_empty() {
                self.documents.remove(&path);
            } else {
                self.documents.insert(path, category.to_owned());
            }
        }
        Ok(())
    }
    pub fn relocate(&mut self, from: &str, under: &str, name: &str) -> io::Result<String> {
        if !self.paths.contains(from) || below(under, from) {
            return Err(io::Error::other(tr(
                "Choose a parent outside this category.",
                "Velg en overordnet kategori utenfor denne kategorien.",
            )));
        }
        if parent(from) == under && leaf(from) == name.trim() {
            return Ok(from.to_string());
        }
        let target = self.create(under, name)?;
        let relocate = |path: &str| format!("{target}{}", &path[from.len()..]);
        self.paths = self
            .paths
            .iter()
            .map(|path| {
                if below(path, from) {
                    relocate(path)
                } else {
                    path.clone()
                }
            })
            .collect();
        for path in self.documents.values_mut() {
            if below(path, from) {
                *path = relocate(path);
            }
        }
        Ok(target)
    }
    pub fn remove(&mut self, path: &str) -> io::Result<()> {
        if self.paths.iter().any(|p| parent(p) == path) {
            return Err(io::Error::other(tr(
                "Remove subcategories first.",
                "Fjern underkategoriene først.",
            )));
        }
        self.documents.retain(|_, p| p != path);
        self.paths.remove(path);
        Ok(())
    }
}

#[derive(Default)]
pub struct Tree {
    pub rows: Vec<(String, usize)>,
    pub unassigned: usize,
}

impl Tree {
    pub fn build(library: &crate::Library) -> Self {
        let Some(project) = &library.project else {
            return Self {
                rows: Vec::new(),
                unassigned: library.entries.len(),
            };
        };
        let categories = &project.rules.categories;
        let mut counts: BTreeMap<_, usize> =
            categories.paths.iter().map(|p| (p.as_str(), 0)).collect();
        let mut unassigned = 0;
        let assigned = library
            .entries
            .iter()
            .map(|entry| entry.category())
            .chain(library.inventory.gaps.iter().map(|g| g.category.as_deref()));
        for category in assigned {
            if let Some(mut branch) = category {
                while !branch.is_empty() {
                    *counts.entry(branch).or_default() += 1;
                    branch = parent(branch);
                }
            } else {
                unassigned += 1;
            }
        }
        let mut rows: Vec<_> = counts.into_iter().map(|(s, n)| (s.to_owned(), n)).collect();
        rows.sort_by(|a, b| a.0.split('/').cmp(b.0.split('/')));
        Self { rows, unassigned }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    New,
    Assign,
    Edit(String),
}
pub struct Editor {
    pub data: crate::project::Project,
    pub selected: String,
    pub name: String,
    pub action: Action,
    pub assign: bool,
    pub error: String,
}
impl Editor {
    pub fn save(&self, entries: &[&Entry]) -> io::Result<Option<String>> {
        let mut data = self.data.clone();
        let categories = &mut data.rules.categories;
        let mut target = self.selected.clone();

        if categories.follow_folders && !target.is_empty() {
            // An explicit assignment or subcategory makes the chosen parent
            // independent of future changes to the folder tree.
            let mut prefix = target.as_str();
            while !prefix.is_empty() {
                categories.paths.insert(prefix.into());
                prefix = parent(prefix);
            }
        }
        match &self.action {
            Action::New => target = categories.create(&target, &self.name)?,
            Action::Edit(path) => target = categories.relocate(path, &target, &self.name)?,
            Action::Assign => {}
        }
        if self.assign {
            categories.assign(entries, &target)?;
        }
        data.save()?;
        Ok((self.assign || matches!(self.action, Action::Edit(_))).then_some(target))
    }
}
