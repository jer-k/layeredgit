//! Query lifetime, background matching, and focused match navigation.

use std::{sync::Arc, time::Duration};

use rune::{HighlightLayoutBatch, Key, KeyEvent, Latest, TextEdit, Tx};

use crate::{
    keymap::{Action, Context},
    model::{FileBody, Review, search::Matches},
    selection::SCROLL_KEY,
};

use super::{State, Status};

pub(crate) const BAR_KEY: &str = "find-bar";
pub(crate) const INPUT_KEY: &str = "find-input";
pub(crate) const ACTIVE_HIGHLIGHT: &str = "current-find-match";

#[derive(Clone, Copy)]
struct Anchor {
    line: (usize, usize),
    occurrence: usize,
}

pub(crate) struct Find {
    anchor: Option<Anchor>,
    pub(crate) open: bool,
    pub(crate) query: TextEdit,
    pub(crate) pending: bool,
    pub(crate) results: Matches,
    pub(crate) current: Option<usize>,
    pub(crate) version: u64,
    pub(super) job: Latest<Matches>,
    restore_focus: Option<(String, bool)>,
}

impl Default for Find {
    fn default() -> Self {
        Self {
            anchor: None,
            open: false,
            query: TextEdit::default(),
            pending: false,
            results: Matches::default(),
            current: None,
            version: 0,
            job: Latest::default().debounce(Duration::from_millis(75)),
            restore_focus: None,
        }
    }
}

impl Find {
    pub(super) fn dismiss(&mut self) {
        self.open = false;
        self.restore_focus = None;
        self.clear_results();
    }

    fn clear_results(&mut self) {
        self.anchor = None;
        self.job.cancel();
        self.pending = false;
        self.results = Matches::default();
        self.current = None;
        self.version = self.version.wrapping_add(1);
    }
}

impl State {
    fn open_find(&mut self, tx: &mut Tx) -> bool {
        if !matches!(self.status, Status::Ready { .. }) {
            return false;
        }
        if !self.find.open {
            self.find.restore_focus = tx.focused().map(|key| (key.to_owned(), tx.focus_visible()));
            self.find.open = true;
            self.find_changed(tx);
        }
        self.find.query.set_selection(0, self.find.query.text.len());
        tx.focus(INPUT_KEY, true);
        true
    }

    pub(crate) fn close_find(&mut self, tx: &mut Tx) {
        let restore = self.find.restore_focus.take();
        self.find.dismiss();
        if let Some((key, ring)) = restore {
            tx.read_layout(key.clone(), move |_: &mut Self, rect, tx| {
                if rect.is_some() {
                    tx.focus(key, ring);
                } else {
                    tx.focus(SCROLL_KEY, false);
                }
            });
        } else {
            tx.focus(SCROLL_KEY, false);
        }
    }

    pub(crate) fn find_changed(&mut self, _tx: &mut Tx) {
        self.refresh_find();
    }

    pub(super) fn refresh_find(&mut self) {
        if !self.find.open {
            return;
        }
        self.find.clear_results();
        if self.find.query.text.is_empty() {
            return;
        }
        self.find.pending = true;
        self.find.job.request(
            (
                Arc::clone(&self.review),
                self.filter,
                self.find.query.text.clone(),
                self.sidebar.hidden.clone(),
            ),
            |(review, filter, query, hidden)| {
                Matches::excluding(&review, filter, &query, hidden.as_ref())
            },
        );
    }

    /// Carry the occurrence through consecutive reloads even while matching
    /// is still pending. Edits to the query continue to start a fresh search.
    pub(super) fn reload_find(&mut self, old: &Review, files: &[Option<usize>], same: bool) {
        if !self.find.open {
            return;
        }
        let relocate = || {
            let Anchor {
                line: (file, line),
                occurrence,
            } = self.find.anchor?;
            let next = (*files.get(file)?)?;
            let line = self
                .review
                .files
                .get(next)?
                .relocated_line(old.files.get(file)?, line)?;
            Some(Anchor {
                line: (next, line),
                occurrence,
            })
        };
        let anchor = if same { relocate() } else { None };
        self.refresh_find();
        self.find.anchor = anchor;
    }

    pub(super) fn poll_find(&mut self, tx: &mut Tx) -> bool {
        let Some(results) = self.find.job.take() else {
            return false;
        };
        self.find.pending = false;
        self.find.results = results;
        self.find.version = self.find.version.wrapping_add(1);
        let index = self
            .find
            .anchor
            .take()
            .and_then(|anchor| {
                let range = self.find.results.line(anchor.line)?;
                Some((range.start + anchor.occurrence).min(range.end - 1))
            })
            .unwrap_or(0);
        self.show_match(index, tx);
        true
    }

    pub(crate) fn find_input_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if matches!(event.key, Key::Text(_))
            && !event.mods.cmd
            && !event.mods.ctrl
            && !event.mods.logo
        {
            return false;
        }
        self.binding(Context::Review, event, tx)
            .filter(|action| {
                matches!(
                    action,
                    Action::Find | Action::NextMatch | Action::PreviousMatch
                )
            })
            .is_some_and(|action| self.find_action(action, tx))
    }

    pub(super) fn find_action(&mut self, action: Action, tx: &mut Tx) -> bool {
        match action {
            Action::Find => self.open_find(tx),
            Action::NextMatch | Action::PreviousMatch if self.find.open => {
                self.step_match(action == Action::NextMatch, tx);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn step_match(&mut self, forward: bool, tx: &mut Tx) {
        let count = self.find.results.ordered.len();
        if count == 0 {
            return;
        }
        let old = self.find.current.unwrap_or(0);
        let index = if forward {
            (old + 1) % count
        } else {
            old.checked_sub(1).unwrap_or(count - 1)
        };
        self.show_match(index, tx);
    }

    fn show_match(&mut self, index: usize, tx: &mut Tx) {
        let Some(hit) = self.find.results.ordered.get(index) else {
            return;
        };
        let (file, line) = hit.line;
        self.find.current = Some(index);
        self.find.anchor = self.find.results.line(hit.line).map(|range| Anchor {
            line: hit.line,
            occurrence: index - range.start,
        });
        let expanded_file = self.collapsed.remove(&file);
        let expanded_fold = self
            .review
            .files
            .get(file)
            .and_then(|file| match file.body(self.filter) {
                FileBody::Text(diff) => diff.fold_containing(self.filter, line),
                FileBody::Placeholder(_) => None,
            })
            .is_some_and(|fold| self.expanded.insert((file, fold.start, fold.end)));
        if expanded_file || expanded_fold {
            self.rebuild_rows(tx);
        }
        self.select_file(Some(file));
        tx.scroll_center_highlight_unless_visible_in_instant(
            SCROLL_KEY,
            format!("line/{file}/{line}"),
            ACTIVE_HIGHLIGHT,
        );
        if !self.wrap {
            tx.read_highlights_after_layout(SCROLL_KEY, [ACTIVE_HIGHLIGHT], |state, batch, tx| {
                reveal_horizontal(state, &batch, tx);
            });
        }
    }
}

fn reveal_horizontal(state: &mut State, batch: &HighlightLayoutBatch, tx: &mut Tx) {
    let (Some([_, _, viewport, _]), Some(Some(hit))) =
        (batch.viewport_rect, batch.highlights.first())
    else {
        return;
    };
    let [x, _, width, _] = hit.viewport_rect;
    let gutter = crate::view::code_inset(state.palette(state.system_dark.get()).edge_width);
    let right = viewport - 8.0;
    let delta = if x < gutter || width > right - gutter {
        x - gutter
    } else {
        (x + width - right).max(0.0)
    };
    if delta.abs() > 0.5 {
        tx.scroll_to_x(SCROLL_KEY, batch.scroll_offset[0] + delta);
    }
}
