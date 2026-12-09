//! Clipboard feedback shared by both copies of a diff file header.

use std::collections::HashMap;

use rune::Tx;
use rune_kit::CopyButtonState;

use crate::toast::TransientToast;

const HOLD_SECONDS: f64 = 1.5;

#[derive(Default)]
pub(crate) struct Feedback {
    paths: HashMap<String, CopyButtonState>,
    pub(crate) toast: TransientToast,
    pub(crate) revision: u64,
}

impl Feedback {
    pub(crate) fn is_copied(&self, path: &str) -> bool {
        self.paths.get(path).is_some_and(CopyButtonState::is_copied)
    }

    pub(crate) fn copied(&mut self, path: &str, message: &str, tx: &mut Tx) {
        let button = self.paths.entry(path.to_owned()).or_default();
        if !button.is_copied() {
            self.revision = self.revision.wrapping_add(1);
        }
        button.trigger_tx(HOLD_SECONDS, tx);
        self.toast.show(message.to_owned(), HOLD_SECONDS, tx);
    }

    pub(super) fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let before = self.paths.len();
        self.paths.retain(|_, button| {
            button.poll(now);
            if let Some((_, due)) = button.due() {
                tx.wake_at(due);
            }
            button.is_copied()
        });
        let changed = self.paths.len() != before;
        if changed {
            self.revision = self.revision.wrapping_add(1);
            tx.animated();
        }
        self.toast.poll(now, tx) || changed
    }
}
