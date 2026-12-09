use std::rc::Rc;

use rune::{
    ChromeInsets, Cursor, El, GrowthSpec, KeyPlatform, ScrollSpec, TextStyle, Transition, Tx, col,
    el, row, text,
};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use crate::{
    keymap::{Action, Group},
    state::{
        State,
        settings::{OPEN_KEY, Page},
    },
};

use super::{TOOLBAR_HEIGHT, theme::accent_surface};

const ROW_HEIGHT: f32 = 46.0;
const BINDING_WIDTH: f32 = 174.0;

pub(super) fn trigger(state: &State, kit: &Kit) -> El {
    Button::new("Settings")
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(State::open_settings)
        .build(kit)
        .key(OPEN_KEY)
        .keeps_text_selection()
        .help(state.shortcut_label(Action::Settings).map_or_else(
            || "Settings".to_owned(),
            |shortcut| format!("Settings ({shortcut})"),
        ))
}

pub(super) fn page(state: &State, page: &Page, kit: &Kit, insets: ChromeInsets) -> El {
    col()
        .key("settings-page")
        .role("dialog")
        .label("Keyboard shortcut settings")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(kit.c.page)
        .transition(Transition::none())
        .modal_tx(false, State::dismiss_settings)
        .on_key(State::settings_key)
        .items_center()
        .child(
            row()
                .key("settings-toolbar")
                .h(TOOLBAR_HEIGHT)
                .w_full()
                .pl(insets.leading + 24.0)
                .pr(insets.trailing + 24.0)
                .items_center()
                .justify_between()
                .window_drag()
                .fill(kit.c.bg_base)
                .border_sides([0.0, 0.0, 1.0, 0.0], kit.c.border_muted)
                .child(title("Settings", 17.0, kit))
                .child(
                    Button::new("Done")
                        .variant(ButtonVariant::Neutral)
                        .on_press(State::close_settings)
                        .build(kit)
                        .key("settings-close")
                        .autofocus(),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .max_w(1060.0)
                .px(44.0)
                .pt(30.0)
                .pb(28.0)
                .gap(22.0)
                .child(
                    col()
                        .gap(4.0)
                        .child(title("Keyboard shortcuts", 24.0, kit))
                        .child(
                            text("Select a shortcut to record a new one. Press Esc to cancel recording.")
                                .font(kit.ty.ui)
                                .color(kit.c.text_muted),
                        ),
                )
                .child(
                    row()
                        .grow(1.0)
                        .min_h(0.0)
                        .w_full()
                        .gap(30.0)
                        .child(categories(page.group, kit))
                        .child(bindings(state, page, kit)),
                ),
        )
}

fn title(label: &str, size: f32, kit: &Kit) -> El {
    text(label)
        .role("heading")
        .font(TextStyle {
            size,
            weight: 650.0,
            ..kit.ty.body
        })
        .color(kit.c.text_base)
}

fn categories(selected: Group, kit: &Kit) -> El {
    col()
        .key("settings-groups")
        .role("radiogroup")
        .label("Shortcut categories")
        .w(174.0)
        .gap(4.0)
        .children(Group::ALL.map(|group| {
            let selected = group == selected;
            row()
                .key(format!("settings-group-{}", group.id()))
                .role("radio")
                .label(group.label())
                .checked(selected)
                .focusable(true)
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(12.0)
                .items_center()
                .radius(kit.radius.md)
                .fill(if selected {
                    accent_surface(kit)
                } else {
                    kit.c.page
                })
                .hover(kit.c.hover)
                .press(kit.c.pressed)
                .child(
                    text(group.label())
                        .font(kit.ty.ui_medium)
                        .color(if selected {
                            kit.c.info.fg
                        } else {
                            kit.c.text_muted
                        }),
                )
                .on_press(move |state: &mut State| state.select_settings_group(group))
        }))
}

fn bindings(state: &State, page: &Page, kit: &Kit) -> El {
    let group = page.group;
    let actions: Rc<[Action]> = group.actions().collect();
    let row_actions = Rc::clone(&actions);
    let row_kit = kit.clone();
    col()
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .h(36.0)
                .items_center()
                .justify_between()
                .child(title(group.label(), 17.0, kit))
                .child(
                    Button::new("Reset all")
                        .variant(ButtonVariant::GhostMuted)
                        .on_press(State::reset_keymap)
                        .build(kit)
                        .key("keymap-reset-all")
                        .help("Restore the default shortcuts in every category"),
                ),
        )
        .children(
            [
                ("keymap-conflict", page.conflict.as_deref()),
                ("keymap-save-error", state.settings.save_error.as_deref()),
            ]
            .into_iter()
            .filter_map(|(key, error)| error.map(|error| (key, error)))
            .map(|(key, error)| {
                text(error)
                    .key(key)
                    .role("alert")
                    .font(kit.ty.ui)
                    .color(kit.c.danger.fg)
                    .w_full()
                    .px(12.0)
                    .py(6.0)
                    .wrap()
                    .radius(kit.radius.md)
                    .fill(kit.c.danger.bg)
            }),
        )
        .child(
            col()
                .key(format!("keymap-list-{}", group.id()))
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .key("keymap-rows")
                        .w_full()
                        .growth(GrowthSpec::default())
                        .virtual_rows(
                            actions.len(),
                            ROW_HEIGHT,
                            move |_: &State, index| {
                                actions.get(index).map_or("", |action| action.id()).into()
                            },
                            move |state: &State, index| {
                                row_actions
                                    .get(index)
                                    .map_or_else(el, |&action| binding_row(state, action, &row_kit))
                            },
                        ),
                ),
        )
}

fn binding_row(state: &State, action: Action, kit: &Kit) -> El {
    let keymap = state.settings.keymap.borrow();
    let chord = keymap.chord(action);
    let recording = state
        .settings
        .page
        .as_ref()
        .is_some_and(|page| page.recording == Some(action));
    let label = match (recording, chord) {
        (true, _) => "Press shortcut…".into(),
        (false, Some(chord)) => chord.label(),
        (false, None) => "Unassigned".into(),
    };
    let binding = row()
        .key(format!("keymap-bind-{}", action.id()))
        .role("button")
        .label(format!("Change shortcut for {}", action.label()))
        .a11y_value(&label)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .w(BINDING_WIDTH)
        .h(29.0)
        .px(7.0)
        .items_center()
        .gap(3.0)
        .radius(kit.radius.md)
        .border(
            1.0,
            if recording {
                kit.c.border_focus
            } else {
                kit.c.border_muted
            },
        )
        .fill(if recording {
            accent_surface(kit)
        } else {
            kit.c.bg_base
        })
        .hover(kit.c.hover)
        .on_press(move |state: &mut State, tx: &mut Tx| state.record_shortcut(action, tx));
    let binding = match (recording, chord) {
        (false, Some(chord)) => binding.children(
            chord
                .keycaps_on(KeyPlatform::current())
                .into_iter()
                .map(|key| {
                    el().min_w(18.0)
                        .h(19.0)
                        .px(4.0)
                        .center()
                        .radius(kit.radius.sm)
                        .fill(kit.c.layer_01)
                        .border(1.0, kit.c.border_muted)
                        .child(text(key).font(kit.ty.mono).color(kit.c.text_base))
                }),
        ),
        _ => binding.child(
            text(label)
                .font(kit.ty.text_xsmall)
                .color(kit.c.text_muted)
                .a11y_hidden(),
        ),
    };
    row()
        .h(ROW_HEIGHT)
        .w_full()
        .px(12.0)
        .gap(12.0)
        .items_center()
        .fill(kit.c.bg_base)
        .border_sides([1.0, 0.0, 0.0, 0.0], kit.c.border_muted)
        .child(
            text(action.label())
                .grow(1.0)
                .font(kit.ty.ui)
                .color(kit.c.text_base),
        )
        .child(binding)
        .child(
            Button::new("Reset")
                .variant(ButtonVariant::GhostMuted)
                .disabled(!keymap.is_overridden(action))
                .on_press(move |state: &mut State, tx: &mut Tx| state.reset_shortcut(action, tx))
                .build(kit)
                .label(format!("Reset shortcut for {}", action.label()))
                .key(format!("keymap-reset-{}", action.id())),
        )
}
