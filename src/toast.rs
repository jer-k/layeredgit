//! A transient, accessible notification that uses the window clock.

use rune::{El, Spring, Transition, Tx};
use rune_kit::{Kit, Toast, ToastRegion};

const WIDTH: f32 = 270.0;

/// Displays the latest message and wakes once to dismiss it.
#[derive(Default)]
pub(crate) struct TransientToast {
    message: Option<(String, f64)>,
}

impl TransientToast {
    /// Shows a message for the given number of seconds, replacing the previous one.
    pub(crate) fn show(&mut self, title: String, seconds: f64, tx: &mut Tx) {
        let due = tx.clock() + seconds;
        self.message = Some((title, due));
        tx.wake_at(due);
    }

    /// Removes an expired message and reports whether to rebuild the overlay.
    pub(crate) fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some((_, due)) = &self.message else {
            return false;
        };
        if now < *due {
            tx.wake_at(*due);
            return false;
        }
        self.message = None;
        tx.animated();
        true
    }

    /// Builds the overlay. The region stays mounted so the message can animate out.
    pub(crate) fn view(&self, kit: &Kit) -> El {
        let region = ToastRegion::new().pin(None, None, Some(24.0), Some(24.0));
        let region = if let Some((title, _)) = &self.message {
            region.toast(
                Toast::new("transient-toast", title)
                    .width(WIDTH)
                    .build(kit)
                    .transition(Transition::opacity())
                    .motion(Spring::new(0.2, 0.0)),
            )
        } else {
            region
        };
        region.build(kit).size(WIDTH, kit.text_size(20.0) + 24.0)
    }
}
