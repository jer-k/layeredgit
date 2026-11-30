//! Persistent workspace settings, read and written by the repository worker.

pub(crate) mod migration;

use std::{collections::BTreeMap, ffi::OsString, path::PathBuf};

use rune::{
    Chord,
    prefs::{Prefs, PrefsError},
};
use serde_json::Value;

use crate::keymap::{Action, Keymap};

const KEY: &str = "repository_sidebar";
const KEYMAP_KEY: &str = "keymap_overrides";
const RECENTS_KEY: &str = "recent_repositories";
type StoredRepository = (PathBuf, Option<OsString>);
type Stored = (Vec<(OsString, Option<OsString>)>, Option<OsString>, bool);

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(crate) struct Preferences {
    pub(crate) repositories: Vec<StoredRepository>,
    pub(crate) selected: Option<PathBuf>,
    pub(crate) collapsed: bool,
}

impl Preferences {
    pub(crate) fn load(prefs: &Prefs) -> Self {
        let mut paths = Vec::new();
        let (repositories, selected, collapsed) = prefs.get::<Stored>(KEY).unwrap_or_else(|| {
            let previous = prefs.get::<Vec<OsString>>(RECENTS_KEY).unwrap_or_default();
            (
                previous.into_iter().map(|path| (path, None)).collect(),
                None,
                false,
            )
        });
        for (path, base) in repositories {
            let path = PathBuf::from(path);
            if path.is_absolute() && !paths.iter().any(|(previous, _)| previous == &path) {
                paths.push((path, base));
            }
        }
        Self {
            repositories: paths,
            selected: selected.map(PathBuf::from),
            collapsed,
        }
    }

    pub(crate) fn save(&self, prefs: &mut Prefs) -> Result<(), PrefsError> {
        let paths: Vec<_> = self
            .repositories
            .iter()
            .map(|(path, base)| (path.as_os_str(), base))
            .collect();
        let selected = self.selected.as_deref().map(std::path::Path::as_os_str);
        prefs.set(KEY, &(paths, selected, self.collapsed))
    }
}

/// Reads optional shortcut overrides without changing existing workspace preferences.
#[allow(
    clippy::print_stderr,
    reason = "Report invalid preferences without failing startup"
)]
pub(crate) fn load_keymap(prefs: &Prefs) -> Keymap {
    let Some(value) = prefs.get::<Value>(KEYMAP_KEY) else {
        return Keymap::default();
    };
    let Value::Object(entries) = value else {
        eprintln!("Ignoring {KEYMAP_KEY}: expected an object of action IDs and chords");
        return Keymap::default();
    };
    let bindings = entries.into_iter().filter_map(|(id, binding)| {
        let Some(action) = Action::from_id(&id) else {
            eprintln!("Ignoring shortcut for unknown action {id:?}");
            return None;
        };
        let Some(chord) = binding.as_str().and_then(|spec| Chord::parse(spec).ok()) else {
            eprintln!("Ignoring invalid shortcut for {id:?}: {binding}");
            return None;
        };
        Some((action, chord))
    });
    let (keymap, ignored) = Keymap::load(bindings.collect());
    for (action, conflict) in ignored {
        eprintln!(
            "Ignoring shortcut for {:?}: conflicts with {:?}",
            action.id(),
            conflict.id()
        );
    }
    keymap
}

/// Writes just user shortcuts in a separate preference key that older versions can ignore.
pub(crate) fn save_keymap(prefs: &mut Prefs, keymap: &Keymap) -> Result<(), PrefsError> {
    let overrides: BTreeMap<_, _> = keymap
        .overrides()
        .map(|(action, chord)| (action.id(), chord.to_string()))
        .collect();
    prefs.set(KEYMAP_KEY, &overrides)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::unwrap_used, reason = "Temporary preferences must be writable")]
    fn migrates_recents_and_never_restores_deleted_entries() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("prefs.json");
        let mut prefs = Prefs::at(&path);
        prefs
            .set(
                RECENTS_KEY,
                &["/one", "/two", "/one", "relative"].map(OsString::from),
            )
            .unwrap();
        let mut settings = Preferences::load(&prefs);
        assert_eq!(
            settings.repositories,
            [("/one".into(), None), ("/two".into(), None)]
        );
        settings.repositories.remove(0);
        if let Some((_, base)) = settings.repositories.first_mut() {
            *base = Some("main".into());
        }
        settings.selected = Some("/two".into());
        settings.collapsed = true;
        settings.save(&mut prefs).unwrap();
        assert_eq!(Preferences::load(&Prefs::at(&path)), settings);
        settings.repositories.clear();
        settings.save(&mut prefs).unwrap();
        assert_eq!(Preferences::load(&Prefs::at(&path)).repositories, []);
    }

    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "Temporary preferences and test chords must be valid"
    )]
    fn keymap_round_trip_preserves_workspace_and_skips_invalid_entries() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("prefs.json");
        let mut prefs = Prefs::at(&path);
        let old_settings = Preferences {
            repositories: vec![("/existing".into(), Some("main".into()))],
            selected: Some("/existing".into()),
            collapsed: true,
        };
        old_settings.save(&mut prefs).unwrap();
        assert_eq!(load_keymap(&Prefs::at(&path)), Keymap::default());

        prefs
            .set(
                KEYMAP_KEY,
                &serde_json::json!({
                    "next-file": "cmd+shift+l",
                    "missing-action": "m",
                    "next-hunk": "invalid chord",
                    "previous-hunk": 42,
                    "previous-file": "j",
                }),
            )
            .unwrap();

        let mut keymap = Keymap::default();
        keymap
            .rebind(Action::NextFile, Chord::parse("cmd+shift+l").unwrap())
            .unwrap();
        assert_eq!(load_keymap(&Prefs::at(&path)), keymap);

        save_keymap(&mut prefs, &keymap).unwrap();
        let mut prefs = Prefs::at(&path);
        assert_eq!(
            prefs.get::<Value>(KEYMAP_KEY),
            Some(serde_json::json!({
                "next-file": "shift+super+l",
            }))
        );
        assert_eq!(Preferences::load(&prefs), old_settings);

        save_keymap(&mut prefs, &Keymap::default()).unwrap();
        assert_eq!(
            Prefs::at(&path).get::<Value>(KEYMAP_KEY),
            Some(serde_json::json!({}))
        );
    }
}
