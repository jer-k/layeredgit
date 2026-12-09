#![allow(
    clippy::unwrap_used,
    reason = "Test chords and lookup results must be valid"
)]

use rune::Mods;

use super::*;

#[test]
fn chord_strings_round_trip() {
    for spec in [
        "cmd+shift+t",
        "ctrl+`",
        "mod+comma",
        "shift+]",
        "alt+pageup",
        "mod+plus",
        "mod+space",
        "f24",
        "escape",
    ] {
        let chord = Chord::parse(spec).unwrap();
        assert_eq!(Chord::parse(&chord.to_string()).unwrap(), chord, "{spec}");
    }
    for spec in ["", "unknown", "cmd", "shift+shift+c", "foo+bar"] {
        assert!(Chord::parse(spec).is_err(), "{spec}");
    }
    let event = KeyEvent {
        key: Key::Text("å".into()),
        mods: Mods {
            alt: true,
            ..Mods::default()
        },
    };
    assert_eq!(capture(&event, Some('a')), Chord::parse("alt+a").ok());
    let event = KeyEvent {
        key: Key::Text("!".into()),
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    };
    assert_eq!(capture(&event, None), Chord::parse("shift+1").ok());
}

#[test]
fn defaults_preserve_existing_shortcuts() {
    use Action::*;
    for (action, spec) in [
        (AddRepository, "mod+o"),
        (PreviousRepository, "mod+["),
        (NextRepository, "mod+]"),
        (PreviousHunk, "k"),
        (NextHunk, "j"),
        (PreviousFile, "["),
        (NextFile, "]"),
        (PreviousEdit, "p"),
        (NextEdit, "n"),
        (Find, "mod+f"),
        (NextMatch, "mod+g"),
        (PreviousMatch, "mod+shift+g"),
        (Refresh, "r"),
        (OpenTerminal, "cmd+t"),
        (ToggleTerminal, "ctrl+`"),
        (CopyTerminal, "cmd+c"),
        (PasteTerminal, "mod+v"),
        (CopyDiff, "mod+c"),
        (SelectFileDiff, "mod+a"),
        (ClearSelection, "escape"),
        #[cfg(feature = "dev")]
        (TogglePalette, "mod+shift+k"),
        #[cfg(feature = "dev")]
        (ClosePalette, "escape"),
    ] {
        assert_eq!(
            action.default_chord(),
            Chord::parse(spec).ok(),
            "{action:?}"
        );
    }
    for (slot, action) in Action::REPO_SLOTS.into_iter().enumerate() {
        assert_eq!(action.repository_slot(), Some(slot));
        assert_eq!(
            action.default_chord(),
            Chord::parse(&format!("mod+{}", slot + 1)).ok()
        );
    }
    let defaults = Keymap::default();
    for &action in Action::ALL {
        assert_eq!(Action::from_id(action.id()), Some(action));
        if let Some(chord) = defaults.chord(action) {
            assert!(defaults.conflict(action, chord).is_none(), "{action:?}");
        }
    }
}

#[test]
fn dispatches_overrides_only_in_the_matching_context() {
    let mut keymap = Keymap::default();
    let tx = Tx::default();
    let next = KeyEvent::from(Key::Text("]".into()));
    assert_eq!(
        keymap.action(Context::Diff, &next, &tx),
        Some(Action::NextFile)
    );
    assert_eq!(keymap.action(Context::Terminal, &next, &tx), None);

    keymap
        .rebind(Action::NextFile, Chord::parse("u").unwrap())
        .unwrap();
    let rebound = KeyEvent::from(Key::Text("u".into()));
    assert_eq!(keymap.action(Context::Diff, &next, &tx), None);
    assert_eq!(
        keymap.action(Context::Review, &rebound, &tx),
        Some(Action::NextFile)
    );
    assert_eq!(keymap.action(Context::Terminal, &rebound, &tx), None);

    let toggle = KeyEvent {
        key: Key::Text("`".into()),
        mods: Mods {
            ctrl: true,
            ..Mods::default()
        },
    };
    assert_eq!(
        keymap.action(Context::Terminal, &toggle, &tx),
        Some(Action::ToggleTerminal)
    );
    let copy = KeyEvent {
        key: Key::Command('c'),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    };
    assert_eq!(
        keymap.action(Context::Diff, &copy, &tx),
        Some(Action::CopyDiff)
    );
    if cfg!(target_os = "macos") {
        assert_eq!(
            keymap.action(Context::Terminal, &copy, &tx),
            Some(Action::CopyTerminal)
        );
    }

    keymap.reset(Action::NextFile).unwrap();
    assert_eq!(keymap, Keymap::default());
}

#[test]
fn refuses_overlapping_bindings_and_resets_without_erasing_overrides() {
    let mut keymap = Keymap::default();
    assert_eq!(
        keymap.rebind(Action::NextFile, Chord::parse("k").unwrap()),
        Err(Action::PreviousHunk)
    );
    assert_eq!(keymap, Keymap::default());

    let previous = Chord::parse("u").unwrap();
    let next = Chord::parse("[").unwrap();
    keymap.rebind(Action::PreviousFile, previous).unwrap();
    keymap.rebind(Action::NextFile, next).unwrap();
    assert_eq!(keymap.reset(Action::PreviousFile), Err(Action::NextFile));
    assert_eq!(keymap.chord(Action::PreviousFile), Some(previous));
    assert_eq!(keymap.chord(Action::NextFile), Some(next));

    // On restart, a former default can be taken by an action that sorts before its owner.
    let mut relocated = Keymap::default();
    relocated
        .rebind(Action::NextFile, Chord::parse("y").unwrap())
        .unwrap();
    relocated
        .rebind(Action::PreviousFile, Chord::parse("]").unwrap())
        .unwrap();
    let (loaded, ignored) = Keymap::load(relocated.overrides().collect());
    assert_eq!(ignored, []);
    assert_eq!(loaded, relocated);
}
