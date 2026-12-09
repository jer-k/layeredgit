//! Application actions and keyboard bindings, independent of window state.

use std::collections::BTreeMap;

use rune::{Chord, ChordKey, ChordMod, Key, KeyEvent, KeyPlatform, Tx};

/// Categories shown in keyboard settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Group {
    Repositories,
    #[default]
    Review,
    Terminal,
    General,
}

impl Group {
    pub(crate) const ALL: [Self; 4] = [
        Self::Repositories,
        Self::Review,
        Self::Terminal,
        Self::General,
    ];

    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Repositories => "repositories",
            Self::Review => "review",
            Self::Terminal => "terminal",
            Self::General => "general",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Repositories => "Repositories",
            Self::Review => "Review navigation",
            Self::Terminal => "Terminal",
            Self::General => "General",
        }
    }

    pub(crate) fn actions(self) -> impl Iterator<Item = Action> {
        Action::ALL
            .iter()
            .copied()
            .filter(move |action| action.group() == self)
    }
}

/// Where app shortcuts resolve. The terminal keeps its own typing and selection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Context {
    Review,
    Diff,
    Terminal,
}

#[derive(Clone, Copy)]
enum Scope {
    Global,
    Review,
    Diff,
    Terminal,
    #[cfg(feature = "dev")]
    OutsideSelection,
}

impl Scope {
    const fn accepts(self, context: Context) -> bool {
        match self {
            Self::Global => true,
            Self::Review => !matches!(context, Context::Terminal),
            Self::Diff => matches!(context, Context::Diff),
            Self::Terminal => matches!(context, Context::Terminal),
            #[cfg(feature = "dev")]
            Self::OutsideSelection => matches!(context, Context::Review),
        }
    }

    fn overlaps(self, other: Self) -> bool {
        [Context::Review, Context::Diff, Context::Terminal]
            .into_iter()
            .any(|context| self.accepts(context) && other.accepts(context))
    }
}

const fn plain(key: char) -> Chord {
    Chord::new(ChordKey::Char(key))
}

const fn primary(key: char) -> Chord {
    modified(key, ChordMod::Primary)
}

const fn modified(key: char, modifier: ChordMod) -> Chord {
    plain(key).with(modifier)
}

const fn primary_with(key: char, modifier: ChordMod) -> Chord {
    primary(key).with(modifier)
}

macro_rules! actions {
    ($($(#[$attr:meta])* $action:ident, $id:literal, $label:literal, $group:ident, $scope:ident, $chord:expr;)*) => {
        /// Commands that can be assigned a shortcut.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub(crate) enum Action { $($(#[$attr])* $action,)* }

        impl Action {
            const ALL: &'static [Self] = &[$($(#[$attr])* Self::$action,)*];

            pub(crate) const fn id(self) -> &'static str {
                match self { $($(#[$attr])* Self::$action => $id,)* }
            }

            pub(crate) const fn label(self) -> &'static str {
                match self { $($(#[$attr])* Self::$action => $label,)* }
            }

            const fn group(self) -> Group {
                match self { $($(#[$attr])* Self::$action => Group::$group,)* }
            }

            const fn scope(self) -> Scope {
                match self { $($(#[$attr])* Self::$action => Scope::$scope,)* }
            }

            const fn default_chord(self) -> Option<Chord> {
                match self { $($(#[$attr])* Self::$action => $chord,)* }
            }
        }
    };
}

actions! {
    AddRepository, "add-repository", "Add repository", Repositories, Global, Some(primary('o'));
    PreviousRepository, "previous-repository", "Previous repository", Repositories, Global, Some(primary('['));
    NextRepository, "next-repository", "Next repository", Repositories, Global, Some(primary(']'));
    Repo1, "repository-1", "Jump to repository 1", Repositories, Global, Some(primary('1'));
    Repo2, "repository-2", "Jump to repository 2", Repositories, Global, Some(primary('2'));
    Repo3, "repository-3", "Jump to repository 3", Repositories, Global, Some(primary('3'));
    Repo4, "repository-4", "Jump to repository 4", Repositories, Global, Some(primary('4'));
    Repo5, "repository-5", "Jump to repository 5", Repositories, Global, Some(primary('5'));
    Repo6, "repository-6", "Jump to repository 6", Repositories, Global, Some(primary('6'));
    Repo7, "repository-7", "Jump to repository 7", Repositories, Global, Some(primary('7'));
    Repo8, "repository-8", "Jump to repository 8", Repositories, Global, Some(primary('8'));
    Repo9, "repository-9", "Jump to repository 9", Repositories, Global, Some(primary('9'));

    PreviousHunk, "previous-hunk", "Previous hunk", Review, Review, Some(plain('k'));
    NextHunk, "next-hunk", "Next hunk", Review, Review, Some(plain('j'));
    PreviousFile, "previous-file", "Previous file", Review, Review, Some(plain('['));
    NextFile, "next-file", "Next file", Review, Review, Some(plain(']'));
    PreviousEdit, "previous-edit", "Previous new edit", Review, Review, Some(plain('p'));
    NextEdit, "next-edit", "Next new edit", Review, Review, Some(plain('n'));
    ToggleFile, "toggle-file", "Collapse or expand current diff", Review, Review, None;
    ToggleWrap, "toggle-wrap", "Toggle line wrapping", Review, Review, None;
    Find, "find", "Find in changes", Review, Review, Some(primary('f'));
    NextMatch, "next-match", "Next find match", Review, Review, Some(primary('g'));
    PreviousMatch, "previous-match", "Previous find match", Review, Review, Some(primary_with('g', ChordMod::Shift));
    SelectFileDiff, "select-file-diff", "Select all lines in file diff", Review, Diff, Some(primary('a'));
    CopyDiff, "copy-diff", "Copy diff selection", Review, Diff, Some(primary('c'));
    ClearSelection, "clear-selection", "Clear diff selection", Review, Diff, Some(Chord::new(ChordKey::Escape));

    OpenTerminal, "open-terminal", "Open or focus terminal", Terminal, Review, Some(modified('t', ChordMod::Super));
    HideTerminal, "hide-terminal", "Hide terminal", Terminal, Global, Some(primary_with('w', ChordMod::Shift));
    ToggleTerminal, "toggle-terminal", "Toggle terminal", Terminal, Global, Some(modified('`', ChordMod::Ctrl));
    FocusTerminal, "focus-terminal", "Focus open terminal", Terminal, Review, Some(primary_with('t', ChordMod::Alt));
    FocusDiff, "focus-diff", "Focus diff", Terminal, Global, Some(primary_with('d', ChordMod::Alt));
    CopyTerminal, "copy-terminal", "Copy terminal selection", Terminal, Terminal, Some(modified('c', ChordMod::Super));
    PasteTerminal, "paste-terminal", "Paste into terminal", Terminal, Terminal, Some(primary('v'));

    Settings, "open-settings", "Open settings", General, Global, Some(primary(','));
    Refresh, "refresh", "Refresh review", General, Review, Some(plain('r'));
    #[cfg(feature = "dev")]
    TogglePalette, "toggle-palette", "Toggle palette tuner", General, Global, Some(primary_with('k', ChordMod::Shift));
    #[cfg(feature = "dev")]
    ClosePalette, "close-palette", "Close palette tuner", General, OutsideSelection, Some(Chord::new(ChordKey::Escape));
}

impl Action {
    const REPO_SLOTS: [Self; 9] = [
        Self::Repo1,
        Self::Repo2,
        Self::Repo3,
        Self::Repo4,
        Self::Repo5,
        Self::Repo6,
        Self::Repo7,
        Self::Repo8,
        Self::Repo9,
    ];

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|action| action.id() == id)
    }

    pub(crate) fn repository_slot(self) -> Option<usize> {
        Self::REPO_SLOTS.iter().position(|&action| action == self)
    }
}

/// The effective bindings, represented solely by differences from the defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Keymap(BTreeMap<Action, Chord>);

impl Keymap {
    pub(crate) fn chord(&self, action: Action) -> Option<Chord> {
        self.0
            .get(&action)
            .copied()
            .or_else(|| action.default_chord())
    }

    pub(crate) fn is_overridden(&self, action: Action) -> bool {
        self.0.contains_key(&action)
    }

    pub(crate) fn overrides(&self) -> impl Iterator<Item = (Action, Chord)> + '_ {
        self.0.iter().map(|(&action, &chord)| (action, chord))
    }

    /// Validates a complete saved table so borrowing another action's former default
    /// gives the same result regardless of the order in the file.
    pub(crate) fn load(bindings: BTreeMap<Action, Chord>) -> (Self, Vec<(Action, Action)>) {
        let mut map = Self(bindings);
        let mut ignored = Vec::new();
        map.0.retain(|action, chord| {
            !action
                .default_chord()
                .is_some_and(|default| default.same_keys(chord, KeyPlatform::current()))
        });
        loop {
            let rejected = map.overrides().find_map(|(action, chord)| {
                map.conflict(action, chord).and_then(|other| {
                    (!map.is_overridden(other) || other < action).then_some((action, other))
                })
            });
            let Some((action, conflict)) = rejected else {
                break;
            };
            map.0.remove(&action);
            ignored.push((action, conflict));
        }
        (map, ignored)
    }

    pub(crate) fn rebind(&mut self, action: Action, chord: Chord) -> Result<(), Action> {
        let platform = KeyPlatform::current();
        if let Some(conflict) = self.conflict(action, chord) {
            return Err(conflict);
        }
        if action
            .default_chord()
            .is_some_and(|default| default.same_keys(&chord, platform))
        {
            self.0.remove(&action);
        } else {
            self.0.insert(action, chord);
        }
        Ok(())
    }

    pub(crate) fn reset(&mut self, action: Action) -> Result<(), Action> {
        if let Some(chord) = action.default_chord() {
            return self.rebind(action, chord);
        }
        self.0.remove(&action);
        Ok(())
    }

    fn conflict(&self, action: Action, chord: Chord) -> Option<Action> {
        Action::ALL.iter().copied().find(|&other| {
            other != action
                && action.scope().overlaps(other.scope())
                && self
                    .chord(other)
                    .is_some_and(|binding| chord.same_keys(&binding, KeyPlatform::current()))
        })
    }

    pub(crate) fn action(&self, context: Context, event: &KeyEvent, tx: &Tx) -> Option<Action> {
        let pressed = capture(event, tx.key_base())?;
        let eligible = || {
            Action::ALL.iter().copied().filter_map(|action| {
                action
                    .scope()
                    .accepts(context)
                    .then(|| self.chord(action).map(|chord| (action, chord)))
                    .flatten()
            })
        };
        // Prefer the unmodified key for this layout when a typed symbol also spells another binding.
        eligible()
            .find(|(_, chord)| chord.same_keys(&pressed, KeyPlatform::current()))
            .or_else(|| match pressed.key() {
                ChordKey::Char(ch) if !ch.is_ascii() => {
                    eligible().find(|(_, chord)| chord.matches_tx(event, tx))
                }
                ChordKey::Escape => eligible().find(|(action, chord)| {
                    // The previous diff and palette dismiss handlers accepted Esc with modifiers.
                    chord.key() == ChordKey::Escape && !self.is_overridden(*action)
                }),
                _ => None,
            })
            .map(|(action, _)| action)
    }
}

/// Canonical form for symbols produced with Shift when no layout-specific base is available.
fn normalize(chord: Chord) -> Chord {
    const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
    const BASE: &str = "`1234567890-=[]\\;',./";
    let ChordKey::Char(key) = chord.key() else {
        return chord;
    };
    let Some(base) = SHIFTED.find(key).and_then(|index| BASE.chars().nth(index)) else {
        return chord;
    };
    let mut shifted = Chord::new(ChordKey::Char(base)).with(ChordMod::Shift);
    for modifier in [
        ChordMod::Primary,
        ChordMod::Ctrl,
        ChordMod::Alt,
        ChordMod::Super,
    ] {
        if chord.has(modifier) {
            shifted = shifted.with(modifier);
        }
    }
    shifted
}

/// Convert a key press into a shortcut using its unmodified character where available.
pub(crate) fn capture(event: &KeyEvent, base: Option<char>) -> Option<Chord> {
    use ChordKey as C;
    let key = match &event.key {
        Key::Text(text) => {
            let mut chars = text.chars();
            let character = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            C::Char(base.unwrap_or(character))
        }
        Key::Command(character) => C::Char(base.unwrap_or(*character)),
        Key::Enter => C::Enter,
        Key::Tab => C::Tab,
        Key::Escape => C::Escape,
        Key::Backspace => C::Backspace,
        Key::Delete => C::Delete,
        Key::Insert => C::Insert,
        Key::Home => C::Home,
        Key::End => C::End,
        Key::PageUp => C::PageUp,
        Key::PageDown => C::PageDown,
        Key::Left => C::Left,
        Key::Right => C::Right,
        Key::Up => C::Up,
        Key::Down => C::Down,
        Key::Function(number) => C::Function(*number),
        Key::ContextMenu => C::ContextMenu,
        Key::PrintScreen => C::PrintScreen,
        Key::ScrollLock => C::ScrollLock,
        Key::Pause => C::Pause,
        _ => return None,
    };
    let mods = event.mods;
    let mut chord = Chord::new(key);
    for (held, modifier) in [
        (mods.ctrl, ChordMod::Ctrl),
        (mods.alt, ChordMod::Alt),
        (mods.shift, ChordMod::Shift),
        (mods.logo, ChordMod::Super),
        (mods.cmd && !mods.ctrl && !mods.logo, ChordMod::Primary),
    ] {
        if held {
            chord = chord.with(modifier);
        }
    }
    Some(if base.is_none() && mods.shift {
        normalize(chord)
    } else {
        chord
    })
}

#[cfg(test)]
mod tests;
