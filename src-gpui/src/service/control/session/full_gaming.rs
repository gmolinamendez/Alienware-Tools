//! Full Gaming in the session: its two writes, and leaving G-mode before any
//! other choice.

use std::sync::atomic::Ordering;

use alien_backend::{BackendError, StopRequest};
use alien_core::Readback;

use super::{Report, Session, failed};
use crate::service::PartResult;
use crate::service::control::{LastWrite, Setting, WriteOutcome, other_apps};

const BOOST_NOT_TRIED: &str = "Not set, because G-Mode cannot be turned on.";
const SLEPT: &str = "Not turned on, because the computer went to sleep.";
const CURVES_STILL_RUN: &str = "Not turned on, because the fan curves still run.";
const UNCONFIRMED: &str = "The computer did not confirm it.";

/// The CPU boost part and the G-Mode part.
pub(in crate::service::control) type Parts = (PartResult, PartResult);

impl Session {
    pub(super) fn full_gaming(&mut self, asked: u64, report: &mut Report) {
        report.full_gaming = Some(self.turn_full_gaming_on(asked));
        report.boost_changed = true;
    }

    fn turn_full_gaming_on(&mut self, asked: u64) -> Parts {
        let refused = |why: String| {
            let boost = PartResult::Skipped(BOOST_NOT_TRIED.to_owned());
            (boost, PartResult::Failed(why))
        };
        let Some(permit) = &self.permit else {
            return refused(BackendError::ControlOff.to_string());
        };
        if let Some(refusal) = other_apps::refusal(&(self.processes)()) {
            return refused(refusal.to_owned());
        }
        if self.fans.is_some() {
            return refused(CURVES_STILL_RUN.to_owned());
        }
        // Before the boost write, so that nothing changes for a G-Mode that
        // cannot come on.
        if let Err(error) = self.control.check_g_mode(permit) {
            return refused(error.to_string());
        }
        // A boost that fails does not hold G-Mode back: each part is said.
        let boost = part(self.control.set_full_gaming_boost(permit));
        let g_mode = if asked == self.sleeps.load(Ordering::SeqCst) {
            part(self.control.set_g_mode(permit, true))
        } else {
            PartResult::Skipped(SLEPT.to_owned())
        };
        (boost, g_mode)
    }

    /// Before any other choice: G-Mode goes off through its own command, and
    /// the boost mode goes back. An `Err` means the choice is not to be sent.
    pub(super) fn leave_full_gaming(&mut self, report: &mut Report) -> Result<(), WriteOutcome> {
        let Some(permit) = &self.permit else {
            return Ok(());
        };
        if let Err(error) = self.control.leave_g_mode(permit) {
            if matches!(error, BackendError::StillInManualMode { .. }) {
                // Ending control tries the way back again and shows it.
                let restore_previous = true;
                self.disable(StopRequest::User, restore_previous, report);
            }
            return Err(failed(error));
        }
        // The choice goes ahead: a boost that stays is said beside it.
        let put_back = self.control.put_back_full_gaming_boost(permit);
        report.boost_changed = !matches!(put_back, Ok(None));
        report.boost_left = match put_back {
            Ok(None | Some(Readback::Confirmed(_))) => None,
            Ok(Some(_)) => Some(boost_write(WriteOutcome::Unconfirmed)),
            Err(error) => Some(boost_write(failed(error))),
        };
        Ok(())
    }
}

fn boost_write(outcome: WriteOutcome) -> LastWrite {
    LastWrite {
        setting: Setting::CpuBoost,
        outcome,
    }
}

fn part<T>(result: Result<Readback<T>, BackendError>) -> PartResult {
    match result {
        Ok(Readback::Confirmed(_)) => PartResult::Done,
        Ok(_) => PartResult::Failed(UNCONFIRMED.to_owned()),
        Err(error) => PartResult::Failed(error.to_string()),
    }
}
