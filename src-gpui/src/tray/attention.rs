//! When a hidden window has to come up: something went wrong that would
//! otherwise be seen by nobody. And when closing may hide it at all.

use crate::service::{Phase, Service, WriteOutcome};

#[derive(Debug, Default)]
pub(crate) struct Attention {
    /// What control last had to say in the banner.
    message: Option<String>,
    /// A choice made from the menu whose result has not been seen yet.
    choice_pending: bool,
    /// The service was in the middle of writing.
    writing: bool,
}

impl Attention {
    /// A choice was sent from the menu.
    pub(crate) fn chose(&mut self) {
        self.choice_pending = true;
    }

    /// Call after every change of the service. `true` once for each new
    /// message, and once for a menu choice that was not confirmed.
    pub(crate) fn needed(&mut self, service: &Service) -> bool {
        let control = service.control();
        let message = service.control_message();
        let began = message.is_some() && message != self.message;
        self.message = message;
        // Curves are confirmed by their loop, after the request has ended.
        let written = control.last_write().map(|write| &write.outcome);
        let outcome = written.filter(|_| self.choice_pending && !control.in_flight());
        self.choice_pending &= outcome.is_none();
        let failed = outcome.is_some_and(|outcome| !matches!(outcome, WriteOutcome::Confirmed));
        began || failed
    }

    /// `true` once when the writes end, not between the steps of a profile or
    /// of Full Gaming.
    pub(crate) fn write_ended(&mut self, service: &Service) -> bool {
        let writing = service.control().in_flight()
            || service.full_gaming_running()
            || service.applying().is_some();
        std::mem::replace(&mut self.writing, writing) && !writing
    }
}

/// Whether closing the window may hide it. Not while an exit asks its
/// questions there, and not in stuck manual mode: the closing warning has to be
/// seen.
pub(super) fn may_hide(icon_up: bool, keeps_running: bool, closing: bool, phase: Phase) -> bool {
    icon_up && keeps_running && !closing && !matches!(phase, Phase::StuckInManual { .. })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuck_manual_mode_closes_the_usual_way() {
        let stuck = Phase::StuckInManual { fans_at_full: None };

        assert!(may_hide(true, true, false, Phase::On));
        assert!(!may_hide(true, true, false, stuck));
        assert!(!may_hide(false, true, false, Phase::On));
        assert!(!may_hide(true, false, false, Phase::On));
        assert!(!may_hide(true, true, true, Phase::Off));
    }
}
