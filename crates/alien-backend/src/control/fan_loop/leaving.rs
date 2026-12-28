//! How a loop's engine gets out of manual mode, and keeps trying.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use alien_core::{Percent, PowerMode, Readback};

use super::ending::{disable_session, finish_disable, retry_disable};
use super::requests::{Message, next_before};
use super::runner::Engine;
use super::{LoopEvent, LoopExit, LoopReport, Restore, StopRequest};

/// Tries after a stop was asked for, so that closing cannot hang.
const CLOSING_TRIES: u8 = 3;
const CLOSING_PAUSE: Duration = Duration::from_secs(1);

impl Engine {
    /// Leaves manual mode. Dropping the engine then frees the claim.
    pub(crate) fn finish(
        self,
        exit: LoopExit,
        pause: Duration,
        received: &Receiver<Message>,
        events: &Sender<LoopEvent>,
    ) -> LoopReport {
        if let LoopExit::PowerMode(index) = exit {
            let left = catch_unwind(AssertUnwindSafe(|| self.leave_for(index)));
            if let Ok(Some(mode)) = left {
                let restore = Restore::StillOn(mode);
                return LoopReport { exit, restore };
            }
        }
        let mut restore = self.leave_manual_mode(exit);
        // A disable from outside may have failed.
        if restore == Restore::AlreadyDisabled && self.control.has_leftover_changes() {
            restore = retry_disable(&self.control);
        }
        let closing = matches!(exit, LoopExit::Requested(_));
        let restore = self.keep_trying(restore, closing, pause, received, events);
        let restore = finish_disable(&self.control, restore);
        LoopReport { exit, restore }
    }

    /// Goes on until the fans are safe. Once a stop has been asked for, or
    /// the handle is gone, only a few more times.
    fn keep_trying(
        &self,
        mut restore: Restore,
        closing: bool,
        pause: Duration,
        received: &Receiver<Message>,
        events: &Sender<LoopEvent>,
    ) -> Restore {
        if restore.left_fans_unsafe() {
            let _ = events.send(LoopEvent::StuckInManualMode(restore.clone()));
        }
        let mut tries_left = closing.then_some(CLOSING_TRIES);
        while restore.left_fans_unsafe() && tries_left != Some(0) {
            if let Some(left) = &mut tries_left {
                *left -= 1;
                thread::sleep(pause.min(CLOSING_PAUSE));
            } else if asked_to_end(received, pause) {
                // Tried again at once: the computer may be about to sleep.
                tries_left = Some(CLOSING_TRIES - 1);
            }
            restore = retry_disable(&self.control);
        }
        restore
    }

    /// The code of the chosen mode, if it was reached and the boost taken off.
    fn leave_for(&self, index: usize) -> Option<u8> {
        let chosen = self.control.set_power_mode(&self.permit, index);
        let is_normal = |code: u8| code != PowerMode::MANUAL_RAW && code != PowerMode::G_MODE_RAW;
        // Only the read-back of this write says which code the index has.
        let code = match chosen {
            Ok(Readback::Confirmed(mode)) if is_normal(mode.raw) => Some(mode.raw),
            _ => None,
        }?;
        // One value per fan, as many as the plan has.
        let fans = 0..self.plan.fans().len();
        let none: Vec<Percent> = fans.filter_map(|_| Percent::new(0).ok()).collect();
        let reset = self.control.set_fan_boost(&self.permit, &none);
        // Another program can switch to manual mode at any moment, so the mode
        // is read again with the fans at 0.
        let left = matches!(reset, Ok(Readback::Confirmed(_)))
            && self
                .control
                .settled_power_mode()
                .is_some_and(|mode| is_normal(mode.raw));
        left.then_some(code)
    }

    fn leave_manual_mode(&self, exit: LoopExit) -> Restore {
        // Restoring the previous mode would undo what someone else just chose.
        let chosen_elsewhere = matches!(exit, LoopExit::ModeChanged | LoopExit::GModeOn);
        let restore_previous = self.restore_previous_mode && !chosen_elsewhere;
        // Windows may suspend before a slower stop has written anything.
        // A sleep that interrupted the start comes before any reading, but
        // manual mode was set just now.
        let manual = self.state.saw_manual_mode() || self.control.hurried();
        let urgent = exit == LoopExit::Requested(StopRequest::Sleep) && manual;
        disable_session(&self.control, self.permit.session, restore_previous, urgent)
    }
}

/// Waits out the pause, unless a stop is asked for. Other messages no longer
/// apply.
fn asked_to_end(received: &Receiver<Message>, pause: Duration) -> bool {
    let due = Instant::now() + pause;
    while let Some(message) = next_before(received, due) {
        if matches!(message, Message::Stop(_)) {
            return true;
        }
    }
    false
}
