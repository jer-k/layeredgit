use std::{
    ffi::{OsStr, OsString},
    path::Path,
};

use rune::{Cursor, El, Tx, el, icon, row, text};
use rune_kit::{Combobox, ComboboxOption, Kit};

use crate::{
    desktop::path_key,
    repositories::{Entry, Side},
    source::ref_label,
    state::State,
};

use super::theme::{accent_surface, tint};

const MIN_CHIP_WIDTH: f32 = 60.0;
const CHIP_PADDING: f32 = 8.0;
const CHIP_GAP: f32 = 6.0;
const CHIP_ICON: f32 = 14.0;
// Reserve space for the wider HEAD label and its gap.
const MIN_TRIGGER_WIDTH: f32 = MIN_CHIP_WIDTH + 41.0;
const HANDLE_WIDTH: f32 = 12.0;
const RESIZE_STEP: f32 = 12.0;

pub(super) fn comparison(state: &State, kit: &Kit, window_width: f32, layer: &mut Vec<El>) -> El {
    row()
        .key("comparison")
        .items_center()
        .gap(5.0)
        .shrink()
        .min_w(0.0)
        .child(render(state, Side::Base, kit, window_width, layer))
        .child(text("→").font(kit.ty.ui).color(kit.c.text_muted))
        .child(render(state, Side::Head, kit, window_width, layer))
}

fn render(state: &State, side: Side, kit: &Kit, window_width: f32, layer: &mut Vec<El>) -> El {
    let name = state.active_label(side);
    let (key, chip_key, handle_key) = match side {
        Side::Base => ("base-picker", "base-chip", "resize-base-picker"),
        Side::Head => ("head-picker", "head-chip", "resize-head-picker"),
    };
    let popup_width = window_width * 0.65;
    let max_width = popup_width.max(MIN_CHIP_WIDTH);
    let width = state.workspace.as_ref().and_then(|workspace| {
        let preferred = workspace.picker_widths[side.index()];
        workspace
            .picker_drag
            .filter(|(active, _)| *active == side)
            .map_or(preferred, |(_, width)| Some(width))
    });
    // Resize from the requested width. The toolbar can temporarily squeeze the
    // chip below it, especially when both names are long.
    let width = width
        .unwrap_or_else(|| {
            let (text_width, _) = text::measure(&name, &[], kit.ty.mono, None);
            let natural_width = text_width + 2.0 * CHIP_PADDING + CHIP_GAP + CHIP_ICON;
            let default_max = (window_width * 0.20).clamp(190.0, 420.0);
            natural_width.min(default_max)
        })
        .clamp(MIN_CHIP_WIDTH, max_width);
    let chip = chip(chip_key, &name, side, kit).w(width);
    let trigger = trigger(key, &name, side, kit, chip);
    let Some(workspace) = &state.workspace else {
        return trigger;
    };
    let Some(entry) = workspace.active() else {
        return trigger;
    };
    let Some(combo) = workspace.picker.get(side.index()) else {
        return trigger;
    };
    let (options, values) = options(entry, side, combo.search().text.trim());
    let default = match side {
        Side::Base => entry.repository.base.is_none(),
        Side::Head => entry.head.is_none(),
    };
    let current = current(entry, side, &name).or_else(|| default.then(|| "reset".into()));
    let layer_count = layer.len();
    let picker = Combobox::new(key, combo, &options, move |state: &mut State| {
        state.picker_mut(side)
    })
    .label(format!("{}: {name}", side.label()))
    .current(current.as_deref())
    .search_placeholder("Search branches or enter a revision")
    .width(popup_width)
    .max_height(300.0)
    .trigger(trigger)
    .on_choose(move |state: &mut State, id, tx| {
        if let Some((_, revision)) = values.iter().find(|(key, _)| key == id) {
            state.choose_revision(side, revision.clone(), tx);
        }
    })
    .build(kit, layer)
    // The popover's trigger wrapper sizes to its content; let it shrink so long
    // names truncate inside the chip instead of running under the filters.
    .shrink()
    .min_w(MIN_TRIGGER_WIDTH);
    // Rune appends the anchored popup after the scrim and caps its outer width at 320.
    // Lift that cap as well as setting the combobox's inner list width.
    if let Some(popup) = layer.get_mut(layer_count..).and_then(<[El]>::last_mut) {
        popup.set_max_w(popup_width);
    }
    row()
        .items_center()
        .shrink()
        .min_w(MIN_TRIGGER_WIDTH + HANDLE_WIDTH)
        .child(picker)
        .child(resize_handle(handle_key, side, width, max_width, kit))
}

fn trigger(key: &'static str, name: &str, side: Side, kit: &Kit, chip: El) -> El {
    row()
        .key(key)
        .role("button")
        .label(format!("{}: {name}", side.label()))
        .focusable(true)
        .cursor(Cursor::Pointer)
        .items_center()
        .gap(7.0)
        .shrink()
        .min_w(MIN_TRIGGER_WIDTH)
        .child(
            text(side.label())
                .font(kit.ty.text_xsmall_medium)
                .color(kit.c.text_muted)
                .single_line(),
        )
        .child(chip)
}

fn chip(key: &'static str, name: &str, side: Side, kit: &Kit) -> El {
    let head = side == Side::Head;
    row()
        .key(key)
        .items_center()
        .gap(CHIP_GAP)
        .px(CHIP_PADDING)
        .h(30.0)
        .shrink()
        .min_w(MIN_CHIP_WIDTH)
        .radius(kit.radius.md)
        .fill(if head {
            accent_surface(kit)
        } else {
            kit.c.layer_01
        })
        .border(
            1.0,
            if head {
                kit.c.info.border
            } else {
                kit.c.border_muted
            },
        )
        .hover(kit.c.hover)
        .child(
            text(name)
                .font(kit.ty.mono)
                .color(if head { kit.c.info.fg } else { kit.c.text_base })
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .truncate_middle()
                .help_when_truncated(name),
        )
        .child(icon(kit.glyph.chevron_down, CHIP_ICON).color(kit.c.text_muted))
}

fn resize_handle(key: &'static str, side: Side, width: f32, max_width: f32, kit: &Kit) -> El {
    let clamp = move |width: f32| width.round().clamp(MIN_CHIP_WIDTH, max_width);
    let highlight = tint(kit.c.bg_base, kit.c.info.icon, 0.65);
    el().key(key)
        .role("separator")
        .label(format!("Resize {} branch picker", side.label()))
        .range_value(
            f64::from(width),
            f64::from(MIN_CHIP_WIDTH),
            f64::from(max_width),
        )
        .range_step(f64::from(RESIZE_STEP))
        .size(HANDLE_WIDTH, 30.0)
        .center()
        .cursor(Cursor::ResizeColumn)
        .hover(kit.c.hover)
        .focus_ring(1.0, -1.0, highlight)
        .help("Drag to resize. Double-click to reset.")
        .on_step(move |state: &mut State, steps, tx| {
            let steps = i16::try_from(steps).unwrap_or(if steps < 0 { i16::MIN } else { i16::MAX });
            state.set_picker_width(
                side,
                Some(clamp(width + RESIZE_STEP * f32::from(steps))),
                tx,
            );
        })
        .on_drag(move |state: &mut State, drag, tx| state.drag_picker(side, width, clamp, drag, tx))
        .on_double_press(move |state: &mut State, tx: &mut Tx| {
            state.set_picker_width(side, None, tx);
        })
        .child(
            el().size(2.0, 13.0)
                .radius(1.0)
                .fill(tint(kit.c.bg_base, kit.c.text_muted, 0.5))
                .a11y_hidden(),
        )
}

type ChoiceValues = Vec<(String, Option<OsString>)>;

fn options(entry: &Entry, side: Side, query: &str) -> (Vec<ComboboxOption>, ChoiceValues) {
    let reset = match side {
        Side::Base => "Use default base",
        Side::Head => "Reset to current",
    };
    let mut options = vec![ComboboxOption::new("reset", reset)];
    let mut values = vec![("reset".into(), None)];
    let mut group = String::new();
    let mut exact = false;
    for branch in &entry.branches {
        let name = branch.name.to_string_lossy();
        let remote = branch.is_remote.then(|| name.split_once('/')).flatten();
        let next = if branch.is_remote {
            remote.map_or("Remote branches", |(remote, _)| remote)
        } else {
            "Local branches"
        };
        if next != group {
            next.clone_into(&mut group);
            if query.is_empty() {
                let caption = if branch.is_remote {
                    format!("Remote · {group}")
                } else {
                    group.clone()
                };
                let mut heading = ComboboxOption::new(format!("group-{}", options.len()), caption);
                heading.disabled = true;
                options.push(heading);
            }
        }
        let key = branch_key(&branch.reference);
        let mut item = ComboboxOption::new(key.clone(), name.as_ref());
        let full_match = branch.reference == query;
        exact |= full_match || query == name || remote.is_some_and(|(_, short)| query == short);
        item.detail = if full_match {
            query.into()
        } else if branch.is_current {
            "Current checkout".into()
        } else if let Some(upstream) = &branch.upstream {
            format!("Tracks {}", ref_label(upstream))
        } else {
            branch.tip.chars().take(7).collect()
        };
        values.push((key, Some(branch.reference.clone())));
        options.push(item);
    }
    if !query.is_empty() && !exact {
        let mut custom = ComboboxOption::new("revision", "Use as revision");
        custom.detail = query.into();
        options.insert(0, custom);
        values.push(("revision".into(), Some(query.into())));
    }
    (options, values)
}

fn current(entry: &Entry, side: Side, name: &str) -> Option<String> {
    let reference = match side {
        Side::Base => entry.repository.base.as_ref(),
        Side::Head => entry.head.as_ref(),
    };
    let reference = if side == Side::Head && reference.is_none() {
        entry.branches.iter().find(|branch| branch.is_current)
    } else {
        entry.branches.iter().find(|branch| {
            reference.map_or(branch.name == name, |chosen| {
                *chosen == branch.reference || *chosen == branch.name
            })
        })
    }?;
    Some(branch_key(&reference.reference))
}

fn branch_key(reference: &OsStr) -> String {
    format!("ref-{}", path_key(Path::new(reference)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Repository;
    use repo::Branch;

    fn branch(name: &str, remote: bool) -> Branch {
        let namespace = if remote { "remotes" } else { "heads" };
        Branch {
            name: name.into(),
            reference: format!("refs/{namespace}/{name}").into(),
            upstream: None,
            tip: "1".repeat(40),
            is_current: false,
            is_remote: remote,
        }
    }

    fn entry(branches: Vec<Branch>) -> Entry {
        let mut entry = Entry::new(Repository {
            path: "fixture".into(),
            base: None,
        });
        entry.branches = branches;
        entry
    }

    #[test]
    fn remote_only_branch_search_uses_the_existing_ref() {
        let remote = branch("origin/team/long-review-branch", true);
        let key = branch_key(&remote.reference);
        let value = Some(remote.reference.clone());
        let entry = entry(vec![remote]);

        for query in [
            "team/long-review-branch",
            "origin/team/long-review-branch",
            "refs/remotes/origin/team/long-review-branch",
        ] {
            let (items, values) = options(&entry, Side::Base, query);
            assert!(!items.iter().any(|item| item.id == "revision"));
            assert!(values.contains(&(key.clone(), value.clone())));
        }
    }

    #[test]
    fn real_local_and_remote_refs_keep_their_distinct_values() {
        let local = branch("team/review", false);
        let origin = branch("origin/team/review", true);
        let fork = branch("fork/team/review", true);
        let entry = entry(vec![local.clone(), origin.clone(), fork.clone()]);
        let (_, values) = options(&entry, Side::Head, "team/review");

        for branch in [local, origin, fork] {
            assert!(values.contains(&(branch_key(&branch.reference), Some(branch.reference))));
        }
    }

    #[test]
    fn expressions_can_still_be_entered_as_custom_revisions() {
        let entry = entry(vec![branch("main", false)]);
        let (_, values) = options(&entry, Side::Head, "main~2");
        assert!(values.contains(&("revision".into(), Some("main~2".into()))));
    }
}
