//! Floating search controls for the changes pane.

use rune::El;
use rune_kit::{FindBar, Kit};

use crate::{
    keymap::Action,
    state::{
        State,
        find::{BAR_KEY, INPUT_KEY},
    },
};

pub(super) fn bar(state: &State, kit: &Kit) -> El {
    let find = &state.find;
    let bar = FindBar::new(&find.query)
        .label("Find in changes")
        .placeholder("Find in changes")
        .input_key(INPUT_KEY)
        .matches(find.current, find.results.ordered.len())
        .on_edit(|state: &mut State| &mut state.find.query)
        .on_change(State::find_changed)
        .on_step(State::step_match)
        .on_close(State::close_find)
        .on_key(State::find_input_key)
        .previous_shortcut(
            state
                .shortcut_label(Action::PreviousMatch)
                .unwrap_or_default(),
        )
        .next_shortcut(state.shortcut_label(Action::NextMatch).unwrap_or_default());
    let bar = if find.pending {
        bar.status_text("Searching…")
    } else {
        bar
    };
    bar.build(kit)
        .key(BAR_KEY)
        .pin(None, Some(8.0), Some(8.0), None)
}
