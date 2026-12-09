//! Window-wide shortcut dispatch and the settings page's editing state.

use std::{cell::RefCell, rc::Rc};

use rune::{Key, KeyEvent, Mods, Tx};

use crate::{
    keymap::{Action, Context, Group, Keymap, capture},
    repositories::Request,
    selection::SCROLL_KEY,
};

use super::{PulseDirection, State, Status, terminal::SCREEN_KEY};

pub(crate) const OPEN_KEY: &str = "settings-open";

/// Keymap state stays with the window when repository documents are swapped.
#[derive(Default)]
pub(crate) struct Settings {
    pub(crate) keymap: Rc<RefCell<Keymap>>,
    pub(crate) page: Option<Page>,
    pub(crate) save_error: Option<String>,
}

#[derive(Default)]
pub(crate) struct Page {
    pub(crate) group: Group,
    pub(crate) recording: Option<Action>,
    pub(crate) conflict: Option<String>,
}

impl State {
    pub(crate) fn shortcut_label(&self, action: Action) -> Option<String> {
        self.settings
            .keymap
            .borrow()
            .chord(action)
            .map(|chord| chord.label())
    }

    pub(crate) fn open_settings(&mut self, tx: &mut Tx) {
        if let Some(workspace) = &mut self.workspace {
            for picker in &mut workspace.picker {
                picker.close();
            }
            workspace.menu = None;
        }
        self.settings.page = Some(Page::default());
        tx.instant();
    }

    pub(crate) fn close_settings(&mut self, tx: &mut Tx) {
        self.settings.page = None;
        tx.instant();
    }

    pub(crate) fn select_settings_group(&mut self, group: Group) {
        if let Some(page) = &mut self.settings.page {
            page.group = group;
            page.recording = None;
            page.conflict = None;
        }
    }

    pub(crate) fn record_shortcut(&mut self, action: Action, tx: &mut Tx) {
        if let Some(page) = &mut self.settings.page {
            page.recording = Some(action);
            page.conflict = None;
            tx.focus(format!("keymap-bind-{}", action.id()), true);
        }
    }

    pub(crate) fn reset_shortcut(&mut self, action: Action, tx: &mut Tx) {
        let result = self.settings.keymap.borrow_mut().reset(action);
        self.finish_binding(result, tx);
    }

    pub(crate) fn reset_keymap(&mut self, tx: &mut Tx) {
        self.settings.keymap.replace(Keymap::default());
        self.finish_binding(Ok(()), tx);
    }

    fn finish_binding(&mut self, result: Result<(), Action>, tx: &mut Tx) {
        let Some(page) = &mut self.settings.page else {
            return;
        };
        match result {
            Ok(()) => {
                page.recording = None;
                page.conflict = None;
                self.settings.save_error = None;
                if let Some(workspace) = &self.workspace
                    && workspace.sender.is_some()
                    && !workspace.send(Request::SaveKeymap(self.settings.keymap.borrow().clone()))
                {
                    self.settings.save_error =
                        Some("Couldn’t reach the preferences worker.".into());
                }
            }
            Err(other) => {
                let key = self.shortcut_label(other).unwrap_or_default();
                if let Some(page) = &mut self.settings.page {
                    page.conflict =
                        Some(format!("{key} is already assigned to “{}”.", other.label()));
                }
            }
        }
        tx.instant();
    }

    pub(crate) fn dismiss_settings(&mut self, tx: &mut Tx) {
        if let Some(page) = &mut self.settings.page {
            if page.recording.take().is_some() {
                page.conflict = None;
            } else {
                self.close_settings(tx);
            }
        }
    }

    pub(crate) fn settings_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(page) = &mut self.settings.page else {
            return false;
        };
        let recording = page.recording;
        let cancel = event.key == Key::Escape && event.mods == Mods::default();
        if tx.key_repeat() {
            return recording.is_some() || cancel;
        }
        if cancel {
            self.dismiss_settings(tx);
            return true;
        }
        if let Some(action) = recording {
            if let Some(chord) = capture(event, tx.key_base()) {
                let result = self.settings.keymap.borrow_mut().rebind(action, chord);
                self.finish_binding(result, tx);
            }
            return true;
        }
        false
    }

    pub(super) fn binding(&self, context: Context, event: &KeyEvent, tx: &Tx) -> Option<Action> {
        self.settings.keymap.borrow().action(context, event, tx)
    }

    pub(crate) fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.settings.page.is_some() {
            return self.settings_key(event, tx);
        }
        let context = match tx.focused() {
            Some(SCREEN_KEY) => return false, // Terminal keys are offered before the review.
            Some(SCROLL_KEY) if self.selection.has_selection() => Context::Diff,
            _ => Context::Review,
        };
        if self.find.open && event.key == Key::Escape && event.mods == Mods::default() {
            if !tx.key_repeat() {
                self.close_find(tx);
            }
            return true;
        }
        self.binding(context, event, tx)
            .is_some_and(|action| self.run_action(action, tx))
    }

    pub(crate) fn sidebar_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if let Some(action) = self.binding(Context::Review, event, tx) {
            return self.run_action(action, tx);
        }
        let (handled, file) = self.sidebar.key(event, tx);
        if let Some(file) = file {
            self.jump_to_file(file, tx);
        }
        handled
    }

    pub(super) fn run_action(&mut self, action: Action, tx: &mut Tx) -> bool {
        if matches!(
            action,
            Action::PreviousHunk
                | Action::NextHunk
                | Action::PreviousFile
                | Action::NextFile
                | Action::PreviousEdit
                | Action::NextEdit
                | Action::ToggleFile
                | Action::ToggleWrap
                | Action::Find
                | Action::NextMatch
                | Action::PreviousMatch
                | Action::Refresh
        ) && self.workspace.as_ref().is_some_and(|workspace| {
            workspace
                .picker
                .iter()
                .any(rune_kit::ComboboxState::is_open)
        }) {
            return false;
        }

        match action {
            Action::PreviousHunk | Action::NextHunk => {
                self.step_hunk(action == Action::NextHunk, tx)
            }
            Action::PreviousFile | Action::NextFile => {
                self.step_file(action == Action::NextFile, tx)
            }
            Action::PreviousEdit => self.jump_to_pulse(PulseDirection::Above, tx),
            Action::NextEdit => self.jump_to_pulse(PulseDirection::Below, tx),
            Action::ToggleFile => self.active_file.is_some_and(|file| {
                self.toggle_file(file, tx);
                true
            }),
            Action::ToggleWrap if matches!(self.status, Status::Ready { .. }) => {
                self.toggle_wrap(tx);
                true
            }
            Action::Find | Action::NextMatch | Action::PreviousMatch => {
                self.find_action(action, tx)
            }
            Action::SelectFileDiff | Action::CopyDiff | Action::ClearSelection => {
                self.selection_action(action, tx)
            }
            Action::Refresh => self.request_refresh(tx),
            Action::AddRepository if self.workspace.is_some() => {
                self.pick_folder(tx);
                true
            }
            Action::PreviousRepository | Action::NextRepository => {
                self.step_repository(action == Action::NextRepository, tx)
            }
            Action::Repo1
            | Action::Repo2
            | Action::Repo3
            | Action::Repo4
            | Action::Repo5
            | Action::Repo6
            | Action::Repo7
            | Action::Repo8
            | Action::Repo9 => action.repository_slot().is_some_and(|slot| {
                if self
                    .workspace
                    .as_ref()
                    .is_some_and(|workspace| !workspace.entries.is_empty())
                {
                    self.select_repository(slot, tx);
                    true
                } else {
                    false
                }
            }),
            Action::Settings => {
                if !tx.key_repeat() {
                    self.open_settings(tx);
                }
                true
            }
            #[cfg(feature = "dev")]
            Action::TogglePalette => {
                self.tuning.toggle(self.system_dark.get(), tx);
                true
            }
            #[cfg(feature = "dev")]
            Action::ClosePalette => self.tuning.close(tx),
            Action::OpenTerminal
            | Action::HideTerminal
            | Action::ToggleTerminal
            | Action::FocusTerminal
            | Action::FocusDiff
            | Action::CopyTerminal
            | Action::PasteTerminal => self.terminal_action(action, tx),
            _ => false,
        }
    }
}
