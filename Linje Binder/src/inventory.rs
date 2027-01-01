//! Missing paths remain separate from sources. Never construct a synthetic document.
use super::*;
use ark_desktop::file_io::Revision;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Problem {
    Missing,
    Unavailable,
    Unreadable,
    Returned,
}
impl Problem {
    pub fn label(self) -> &'static str {
        match self {
            Self::Missing => tr("Missing", "Mangler"),
            Self::Unavailable => tr("Unavailable", "Utilgjengelig"),
            Self::Unreadable => tr("Cannot read", "Kan ikke leses"),
            Self::Returned => tr("Check file", "Kontroller fil"),
        }
    }
}
#[derive(Clone)]
pub struct Gap {
    pub path: PathBuf,
    pub problem: Problem,
    pub stamp: Option<Revision>,
    pub marked: bool,
    pub category: Option<String>,
    pub matched: bool,
}
#[derive(Default)]
pub struct Inventory {
    pub others: Vec<Source>,
    pub gaps: Vec<Gap>,
    pub excluded: BTreeSet<PathBuf>,
    pub failed: BTreeSet<PathBuf>,
    pub read: BTreeSet<PathBuf>,
    pub unsafe_project: bool,
}
impl Inventory {
    pub fn classify(&self, path: &Path) -> Problem {
        if self.failed.contains(path) {
            return Problem::Unreadable;
        }
        if self.excluded.iter().any(|d| path.starts_with(d))
            || self.failed.iter().any(|d| path.starts_with(d))
            || !self.read.contains(Path::new(""))
        {
            return Problem::Unavailable;
        }
        Problem::Missing
    }
}
impl Library {
    pub fn compare(&mut self, old: &Library, marked: &BTreeSet<usize>, matches: &[usize]) {
        let mut expected: BTreeMap<_, _> = old
            .inventory
            .gaps
            .iter()
            .map(|g| (g.path.clone(), g.clone()))
            .collect();
        let matches: BTreeSet<_> = matches.iter().copied().collect();
        for (i, e) in old.entries.iter().enumerate() {
            let path = e.source.relative.clone();
            expected.insert(
                path.clone(),
                Gap {
                    path,
                    problem: Problem::Missing,
                    stamp: Some(e.source.stamp.clone()),
                    marked: marked.contains(&i),
                    category: e.category().map(str::to_owned),
                    matched: matches.contains(&i),
                },
            );
        }
        self.refresh_members(expected, old);
    }
    pub fn positions(&self) -> HashMap<&str, usize> {
        self.project
            .as_ref()
            .map(|p| {
                p.rules
                    .reading_order
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (s.as_str(), i))
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn pin_missing(&self, mut paths: Vec<String>) -> Vec<String> {
        if self.inventory.gaps.is_empty() {
            return paths;
        }
        let positions = self.positions();
        let mut all: Vec<_> = paths.iter().cloned().map(|s| (s, false)).collect();
        all.extend(
            self.inventory
                .gaps
                .iter()
                .filter_map(|g| categories::key(&g.path).ok().map(|s| (s, true))),
        );
        all.sort_by_cached_key(|(p, _)| {
            (
                positions.get(p.as_str()).copied().unwrap_or(usize::MAX),
                p.to_lowercase(),
            )
        });
        let mut next = paths.drain(..);
        all.into_iter()
            .map(|(s, gap)| if gap { s } else { next.next().unwrap() })
            .collect()
    }
}
impl Studio {
    pub fn has_marks(&self) -> bool {
        !self.marked.is_empty() || self.library.inventory.gaps.iter().any(|g| g.marked)
    }
    pub fn gaps(&self, scope: batch::Scope, all: bool) -> Vec<&Gap> {
        if self.batch.is_some() {
            return vec![];
        }
        let marks = self.has_marks();
        let collective = self.group_active();
        self.library
            .inventory
            .gaps
            .iter()
            .filter(|g| {
                if all {
                    return true;
                }
                if scope == batch::Scope::Selection && marks {
                    return g.marked;
                }
                if scope != batch::Scope::Visible
                    && !(scope == batch::Scope::Selection && collective)
                {
                    return false;
                }
                self.folder
                    .as_deref()
                    .is_none_or(|f| g.path.parent() == Some(f))
                    && self
                        .desk
                        .folder
                        .as_deref()
                        .is_none_or(|f| g.path.starts_with(f))
                    && self.category.as_deref().is_none_or(|c| {
                        if c.is_empty() {
                            g.category.is_none()
                        } else {
                            g.category.as_ref().is_some_and(|s| categories::below(s, c))
                        }
                    })
                    && (self.search.query.is_empty() && self.filter == Filter::All || g.matched)
            })
            .collect()
    }
    pub fn mark_visible(&mut self) {
        let paths: BTreeSet<_> = self
            .gaps(batch::Scope::Visible, false)
            .into_iter()
            .map(|g| g.path.clone())
            .collect();
        self.marked.extend(&self.visible);
        for g in &mut self.library.inventory.gaps {
            g.marked = paths.contains(&g.path);
        }
    }
    pub fn checked_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.marked
            .iter()
            .map(|&i| self.library.entries[i].source.path.clone())
            .chain(
                self.library
                    .inventory
                    .gaps
                    .iter()
                    .filter(|g| g.marked)
                    .filter_map(|g| self.root.as_ref().map(|r| r.join(&g.path))),
            )
    }
    pub fn clear_marks(&mut self) {
        self.marked.clear();
        for g in &mut self.library.inventory.gaps {
            g.marked = false;
        }
    }
    pub fn check_export(&self, items: &[Source], visible: bool) -> Option<usize> {
        if self.batch.is_none() && self.library.inventory.unsafe_project {
            native::confirm_output(
                tr("Project unavailable", "Prosjekt utilgjengelig"),
                tr(
                    "Check the project file and refresh before exporting.",
                    "Sjekk prosjektfilen og oppdater før eksport.",
                ),
            );
            return None;
        }
        let lost = self.gaps(
            if visible {
                batch::Scope::Visible
            } else {
                batch::Scope::Selection
            },
            false,
        );
        if items.is_empty() {
            return None;
        }
        let returned = self.root.as_ref().is_some_and(|root| {
            lost.iter()
                .any(|g| g.problem == Problem::Missing && root.join(&g.path).is_file())
        });
        if returned || items.iter().any(|s| s.verify().is_err()) {
            native::confirm_output(
                tr("Files changed", "Filer endret"),
                tr(
                    "Refresh and review the selection before exporting.",
                    "Oppdater og gjennomgå utvalget før eksport.",
                ),
            );
            return None;
        }
        if lost.is_empty() {
            return Some(0);
        }
        let n = items.len();
        let action = tr_format!(
            "Export {n} available as selection",
            "Eksporter {n} tilgjengelige som utvalg"
        );
        let text = tr_format!(
            "{} expected · {n} available · {} omitted",
            "{} forventet · {n} tilgjengelige · {} utelatt",
            n + lost.len(),
            lost.len()
        );
        let paths = lost
            .iter()
            .take(6)
            .map(|g| format!("{} · {}", g.path.display(), g.problem.label()))
            .collect::<Vec<_>>()
            .join("\n");
        native::studio_continue(&format!("{text}\n\n{paths}"), &action).then_some(lost.len())
    }
    pub fn inventory_warning(&self) -> Option<String> {
        let inv = &self.library.inventory;
        if inv.unsafe_project {
            return Some(
                if self.root.as_ref().is_some_and(|r| !r.exists()) {
                    tr(
                        "Folder unavailable · Try again",
                        "Mappe utilgjengelig · Prøv igjen",
                    )
                } else {
                    tr("Check project file", "Sjekk prosjektfilen")
                }
                .to_owned(),
            );
        }
        match inv.gaps.as_slice() {
            [] => None,
            [gap] => Some(format!("{} · {}", gap.problem.label(), gap.path.display())),
            gaps => {
                let n = gaps.len();
                Some(if gaps.iter().all(|g| g.problem == Problem::Missing) {
                    tr_format!("{n} documents missing", "{n} dokumenter mangler")
                } else {
                    tr_format!("{n} documents to check", "{n} dokumenter må sjekkes")
                })
            }
        }
    }

    pub fn inventory_bar(&mut self, ui: &mut egui::Ui) {
        if self.suggest_list
            && self.library.fixed().is_none()
            && !self.library.inventory.unsafe_project
        {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .link(tr(
                        "Remember project documents",
                        "Husk dokumentene i prosjektet",
                    ))
                    .clicked()
                {
                    self.suggest_list = false;
                    self.edit_project(None);
                }
                if ui.small_button("×").clicked() {
                    self.suggest_list = false;
                }
            });
            ui.weak(tr(
                "Find missing chapters after reopening.",
                "Oppdag manglende kapitler også etter ny åpning.",
            ));
        }
        if let Some(project) = &self.library.project
            && !project.rules.inserts.is_empty()
        {
            let count = project.rules.inserts.len();
            let names = project
                .rules
                .inserts
                .iter()
                .map(|i| i.path.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            if ui
                .link(tr_format!(
                    "Combined PDF · {count} inserts",
                    "Samlet PDF · {count} innlegg"
                ))
                .on_hover_text(names)
                .clicked()
            {
                self.edit_inserts();
            }
        }
        let inv = &self.library.inventory;
        if inv.gaps.is_empty() && !inv.unsafe_project && self.library.fixed().is_none() {
            return;
        }
        let n = self.library.entries.len();
        let m = inv.gaps.len();
        let other = inv.others.len().saturating_sub(
            inv.gaps
                .iter()
                .filter(|g| g.problem == Problem::Returned)
                .count(),
        );
        let label = if inv.unsafe_project {
            self.inventory_warning().unwrap()
        } else if m == 0 {
            tr_format!(
                "{n} in project · {other} other files",
                "{n} i prosjektet · {other} andre filer"
            )
        } else if self.library.fixed().is_none() {
            tr_format!(
                "{n} of {} available · {m} to check",
                "{n} av {} tilgjengelige · {m} må sjekkes",
                n + m
            )
        } else {
            tr_format!(
                "{n} of {} available · {m} to check · {other} other files",
                "{n} av {} tilgjengelige · {m} må sjekkes · {other} andre filer",
                n + m
            )
        };
        if ui.add(egui::Button::new(label).wrap()).clicked() {
            self.panel = Some(Panel::Documents(Default::default()))
        }
    }
}
