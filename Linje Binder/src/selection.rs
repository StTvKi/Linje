//! A checked path, including a missing one, takes precedence over the
//! highlighted document and the selected group. Never broaden an edit to
//! the rest of the group when its last checked file disappears.
use super::*;

#[derive(Default)]
pub(super) struct Selection {
    pub current: Option<usize>,
    pub marked: BTreeSet<usize>,
    pub collective: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Scope {
    Current,
    Checked,
    Group,
}

impl Selection {
    fn scope(&self, inventory: &inventory::Inventory, temporary: bool) -> Scope {
        if !self.marked.is_empty() || inventory.gaps.iter().any(|gap| gap.marked) {
            Scope::Checked
        } else if self.collective && !temporary {
            Scope::Group
        } else {
            Scope::Current
        }
    }

    fn indices<'a>(
        &'a self,
        visible: &'a [usize],
        scope: Scope,
    ) -> impl Iterator<Item = usize> + 'a {
        let rows = match scope {
            Scope::Current => self.current.as_slice(),
            Scope::Group | Scope::Checked => visible,
        };
        rows.iter()
            .copied()
            .filter(move |i| scope != Scope::Checked || self.marked.contains(i))
    }

    pub(super) fn retain_visible(&mut self, visible: &[usize]) {
        if !self.marked.is_empty() {
            let visible: BTreeSet<_> = visible.iter().copied().collect();
            self.marked.retain(|i| visible.contains(i));
        }
    }

    // Scans, recovered drafts and searches can all change the list indices.
    // Paths are stable across those transitions.
    pub(super) fn restore_files(&mut self, entries: &[Entry], paths: &BTreeSet<PathBuf>) {
        self.marked = entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| paths.contains(&e.source.path).then_some(i))
            .collect();
    }

    pub(super) fn restore_marks(
        &mut self,
        library: &mut Library,
        root: Option<&Path>,
        paths: &BTreeSet<PathBuf>,
    ) {
        self.restore_files(&library.entries, paths);
        if let Some(root) = root {
            for gap in &mut library.inventory.gaps {
                gap.marked = paths.contains(&root.join(&gap.path));
            }
        }
    }
}

impl Studio {
    pub(super) fn selected(&self) -> Option<&Entry> {
        self.selection.current.map(|i| &self.library.entries[i])
    }

    fn selection_scope(&self) -> Scope {
        self.selection
            .scope(&self.library.inventory, self.batch.is_some())
    }

    pub(super) fn has_marks(&self) -> bool {
        self.selection_scope() == Scope::Checked
    }

    pub(super) fn checked_count(&self) -> usize {
        self.selection.marked.len()
            + self
                .library
                .inventory
                .gaps
                .iter()
                .filter(|gap| gap.marked)
                .count()
    }

    pub(super) fn current_outside_selection(&self) -> bool {
        self.has_marks()
            && self
                .selection
                .current
                .is_some_and(|i| !self.selection.marked.contains(&i))
    }

    pub(super) fn group_active(&self) -> bool {
        self.selection_scope() == Scope::Group
    }

    pub(super) fn selection_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.selection
            .indices(&self.visible, self.selection_scope())
    }

    pub(super) fn first_target(&self) -> Option<&Entry> {
        if let Some(batch) = &self.batch {
            return batch.entries.first();
        }
        self.selection_indices()
            .next()
            .map(|i| &self.library.entries[i])
    }

    pub(super) fn target_entries(&self) -> Vec<&Entry> {
        if let Some(batch) = &self.batch {
            batch.entries.iter().collect()
        } else {
            self.selection_indices()
                .map(|i| &self.library.entries[i])
                .collect()
        }
    }

    #[cfg(test)]
    pub(super) fn targets(&self) -> Vec<Source> {
        self.target_entries()
            .into_iter()
            .map(|e| e.source.clone())
            .collect()
    }

    pub(super) fn pending_approvals(&self) -> usize {
        if let Some(batch) = &self.batch {
            batch.entries.iter().filter(|e| e.changed).count()
        } else {
            self.selection_indices()
                .filter(|&i| self.library.entries[i].changed)
                .count()
        }
    }

    pub(super) fn mark_visible(&mut self) {
        let paths: BTreeSet<_> = self
            .gaps(batch::Scope::Visible, false)
            .into_iter()
            .map(|g| g.path.clone())
            .collect();
        self.selection.marked.extend(&self.visible);
        for g in &mut self.library.inventory.gaps {
            g.marked = paths.contains(&g.path);
        }
    }

    pub(super) fn checked_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.selection
            .marked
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

    pub(super) fn clear_marks(&mut self) {
        self.selection.marked.clear();
        for g in &mut self.library.inventory.gaps {
            g.marked = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    #[test]
    fn first_target_and_pending_approvals_follow_the_same_order_as_edits() {
        let root = Folder::new("Selection ordering");
        for name in ["a.md", "b.md", "c.md"] {
            root.put(name, "# Chapter");
        }
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
        app.library = root.scan();
        app.root = Some(root.0.clone());
        app.visible = vec![2, 0, 1];
        app.select(Some(0));
        app.library.entries[1].changed = true;
        app.library.entries[2].changed = true;
        let check = |app: &Studio, expected: &[usize], pending: usize| {
            assert_eq!(app.selection_indices().collect::<Vec<_>>(), expected);
            assert_eq!(
                app.first_target().map(|e| &e.source.path),
                expected
                    .first()
                    .map(|&i| &app.library.entries[i].source.path)
            );
            assert_eq!(app.pending_approvals(), pending);
            assert_eq!(
                app.target_entries()
                    .iter()
                    .map(|e| &e.source.path)
                    .collect::<Vec<_>>(),
                expected
                    .iter()
                    .map(|&i| &app.library.entries[i].source.path)
                    .collect::<Vec<_>>()
            );
        };
        check(&app, &[0], 0);
        app.selection.collective = true;
        check(&app, &[2, 0, 1], 2);
        app.selection.marked.extend([0, 1]);
        check(&app, &[0, 1], 1);
        app.visible = vec![2];
        check(&app, &[], 0);
    }
}
