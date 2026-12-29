//! When a hidden window has to come up: something went wrong that would
//! otherwise be seen by nobody. And when closing may hide it at all.

use crate::choice_panel::gaming_result;
use crate::pages::PageId;
use crate::service::{PartResult, Phase, Service, Setting, WriteOutcome};

#[derive(Debug, Default)]
pub(crate) struct Attention {
    /// What control last had to say in the banner.
    message: Option<String>,
    /// A choice made from the menu whose result has not been seen yet.
    choice_pending: bool,
    /// The service was in the middle of writing.
    writing: bool,
    /// A boost mode write is on record as failed.
    boost_write_failed: bool,
    /// The boost mode failed as part of the latest Full Gaming press.
    gaming_boost_failed: bool,
}

impl Attention {
    /// A choice was sent from the menu.
    pub(crate) fn chose(&mut self) {
        self.choice_pending = true;
    }

    /// Call after every change of the service. `Some` once for each new
    /// message or failed boost mode, and once for a menu choice that was not
    /// confirmed, with the page that says what is wrong.
    pub(crate) fn needed(&mut self, service: &Service) -> Option<PageId> {
        let message = service.control_message();
        let began = message.is_some() && message != self.message;
        self.message = message;
        // Each is asked every time, so that none comes up a second time later.
        let boost = self.boost_failed(service);
        let choice = self.choice_failed(service);
        // The banner and the result of a choice are on Overview.
        boost.or((began || choice).then_some(PageId::Overview))
    }

    /// Once for each boost mode that failed, whatever asked for it. Turning
    /// Full Gaming on reports it with the press, which Overview shows under its
    /// cards, or with the profile that asked, which only Profiles shows.
    /// Everything else is a write of its own, which the Fans page shows whether
    /// "Custom" is open or not.
    fn boost_failed(&mut self, service: &Service) -> Option<PageId> {
        let written = service.control().last_write_of(Setting::CpuBoost);
        let written =
            written.is_some_and(|write| !matches!(write.outcome, WriteOutcome::Confirmed));
        let gaming = service
            .last_full_gaming()
            .filter(|_| !service.full_gaming_running())
            .is_some_and(|last| matches!(last.cpu_boost, PartResult::Failed(_)));
        let new_write = written && !self.boost_write_failed;
        let new_gaming = gaming && !self.gaming_boost_failed;
        self.boost_write_failed = written;
        self.gaming_boost_failed = gaming;
        let written_page = new_write.then_some(PageId::Fans);
        // A press on a card or in the menu forgets the old profile result first.
        let by_profile = service.applying().is_some() || service.last_profile_apply().is_some();
        let pressed_page = if by_profile {
            PageId::Profiles
        } else {
            PageId::Overview
        };
        new_gaming.then_some(pressed_page).or(written_page)
    }

    /// `true` once, when the result of a menu choice is in and it is not good.
    fn choice_failed(&mut self, service: &Service) -> bool {
        let control = service.control();
        if !self.choice_pending || control.in_flight() || service.full_gaming_running() {
            return false;
        }
        // Full Gaming answers part by part. Curves are confirmed by their loop,
        // after the request has ended.
        let gaming = service.last_full_gaming();
        let gaming = gaming.map(|last| gaming_result(last).1);
        let written = control.last_write();
        let written = written.map(|write| matches!(write.outcome, WriteOutcome::Confirmed));
        let worked = gaming.or(written);
        self.choice_pending = worked.is_none();
        worked == Some(false)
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
