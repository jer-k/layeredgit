//! Local review progress. Only cache keys are persisted, never file contents.

use std::{
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
};

use rune::{
    Tx,
    prefs::{Prefs, PrefsError},
};

use crate::{repositories::Request, state::State};

const KEY: &str = "reviewed_files_v1";

/// A change to the standard library's hash implementation invalidates this cache.
pub(crate) fn fingerprint(value: &impl Hash) -> u64 {
    let mut hash = DefaultHasher::new();
    value.hash(&mut hash);
    hash.finish()
}

#[derive(Clone, Default)]
pub(crate) struct Marks(HashMap<u64, HashSet<u64>>);

impl Marks {
    pub(crate) fn load(prefs: &Prefs) -> Self {
        Self(prefs.get(KEY).unwrap_or_default())
    }

    pub(crate) fn save(&self, prefs: &mut Prefs) -> Result<(), PrefsError> {
        prefs.set(KEY, &self.0)
    }
}

impl State {
    fn review_scope(&self) -> Option<u64> {
        let entry = self.workspace.as_ref()?.active()?;
        Some(fingerprint(&(
            &entry.repository.path,
            &entry.repository.base,
            &entry.head,
            &self.review.base_label,
            &self.review.head_label,
        )))
    }

    pub(crate) fn restore_reviewed(&mut self) {
        let Some(scope) = self.review_scope() else {
            return;
        };
        self.reviewed.clear();
        let Some(saved) = self.workspace.as_ref().and_then(|w| w.marks.0.get(&scope)) else {
            return;
        };
        self.reviewed.extend(
            self.review
                .files
                .iter()
                .enumerate()
                .filter_map(|(index, file)| saved.contains(&file.fingerprint?).then_some(index)),
        );
        // Drop obsolete entries so reverting a later edit doesn't re-check the file.
        if self.reviewed.len() != saved.len() {
            self.save_reviewed(scope);
        }
    }

    pub(crate) fn toggle_reviewed(&mut self, file: usize, tx: &mut Tx) {
        if self
            .review
            .files
            .get(file)
            .and_then(|f| f.fingerprint)
            .is_none()
        {
            return;
        }
        if !self.reviewed.remove(&file) {
            self.reviewed.insert(file);
        }
        if let Some(scope) = self.review_scope() {
            self.save_reviewed(scope);
        }
        if self.hiding_reviewed() {
            self.set_hide_reviewed(true, tx);
            return;
        }
        self.rows_version = self.rows_version.wrapping_add(1);
        tx.instant();
    }

    fn save_reviewed(&mut self, scope: u64) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        if self.reviewed.is_empty() {
            workspace.marks.0.remove(&scope);
        } else {
            workspace.marks.0.insert(
                scope,
                self.reviewed
                    .iter()
                    .filter_map(|&index| self.review.files.get(index)?.fingerprint)
                    .collect(),
            );
        }
        if workspace.sender.is_some()
            && !workspace.send(Request::SaveMarks(workspace.marks.clone()))
        {
            self.workspace_error("Couldn’t save reviewed files".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cli::Launch, source::tests::fixture};

    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "The test owns a temporary repository and preference file"
    )]
    fn marks_survive_restart_and_are_invalidated_by_edits() {
        let (dir, repository) = fixture();
        let path = dir.path().join("prefs.json");
        let open =
            || State::preview_workspace(Vec::new(), Launch::Review(repository.clone()), false);
        let mut state = open();
        let index = state
            .review
            .files
            .iter()
            .position(|file| file.path() == "src/lib.rs")
            .unwrap();
        state.toggle_reviewed(index, &mut Tx::default());
        state
            .workspace
            .unwrap()
            .marks
            .save(&mut Prefs::at(&path))
            .unwrap();
        let mut state = open();
        state.workspace.as_mut().unwrap().marks = Marks::load(&Prefs::at(&path));
        state.restore_reviewed();
        assert_eq!(state.reviewed, HashSet::from([index]));
        let marks = state.workspace.unwrap().marks;
        std::fs::write(repository.path.join("src/lib.rs"), "changed again").unwrap();
        let mut state = open();
        state.workspace.as_mut().unwrap().marks = marks;
        state.restore_reviewed();
        assert_eq!(state.reviewed, HashSet::new());
        assert_eq!(state.workspace.unwrap().marks.0, HashMap::new());
    }
}
