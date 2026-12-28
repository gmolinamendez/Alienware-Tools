//! The computer is about to sleep: leaving manual mode goes first, and work
//! that no longer matters is left out.

use std::sync::atomic::Ordering;

use super::{Action, Command, CoolingControl, Written};
use crate::BackendError;

impl CoolingControl {
    /// Call as soon as a sleep begins, before anything that can wait. A
    /// running fan loop and a loop being started then leave manual mode as
    /// soon as the run of the tool in progress is over. Enabling control
    /// again ends it.
    pub fn sleep_is_coming(&self) {
        self.hurry.store(true, Ordering::SeqCst);
    }

    pub(super) fn hurried(&self) -> bool {
        self.hurry.load(Ordering::SeqCst)
    }

    /// A write that is dropped once a sleep is coming: what the fan loop or
    /// its start needs only while it goes on, and the guarded values. Never
    /// for the way out of manual mode or its checks.
    pub(super) fn send_while_unhurried(&self, action: Action) -> Result<Written, BackendError> {
        self.tell_working();
        self.backend
            .write_unless(&Command(action), &|| self.hurried())
    }
}
