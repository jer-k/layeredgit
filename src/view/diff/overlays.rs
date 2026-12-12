//! File header, find bar, and edit hints above the diff viewport.

use rune::{El, el, memo};
use rune_kit::Kit;

use crate::{
    palette::Palette,
    state::State,
    view::{find, pulse},
};

pub(super) fn build(
    state: &State,
    kit: &Kit,
    palette: Palette,
    viewport_width: f32,
    show_counts: bool,
) -> El {
    let mut overlays = el();
    // A file header can be far outside the virtual window while its file is still in view.
    if let Some(index) = state.sticky_file
        && let Some(file) = state.review.files.get(index)
    {
        overlays = overlays.child(memo(
            format!("sticky-header/{index}"),
            (
                state.review_version,
                state.filter,
                kit.dark,
                show_counts,
                state.feedback.revision,
                state.reviewed.contains(&index),
            ),
            || {
                super::file_header(index, file, state, false, true, show_counts, kit)
                    .absolute(0.0, 0.0)
                    .w_full()
            },
        ));
    }
    let find = state.find.open.then(|| {
        let find = find::bar(state, kit);
        if viewport_width > 0.0 {
            find.max_w((viewport_width - 16.0).max(0.0))
        } else {
            find
        }
    });
    overlays
        .children(pulse::hint(state, kit, palette))
        .children(find)
}
