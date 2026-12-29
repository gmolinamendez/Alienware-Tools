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
const NO_G_MODE: &str = "This computer does not report G-Mode.";
const BAD_RETURN_SETTING: &str =
    "The G-Mode setting of this computer for turning it off cannot be used.";
const NO_RETURN_MODE: &str = "First apply a power mode in Custom, so there is one to go back to.";
const SLEPT_LEAVING: &str = "Not sent, because the computer went to sleep.";
const UNCONFIRMED: &str = "The computer did not confirm it.";

/// The CPU boost part and the G-Mode part.
pub(in crate::service::control) type Parts = (PartResult, PartResult);

impl Session {
    pub(super) fn full_gaming(&mut self, report: &mut Report) {
        report.full_gaming = Some(self.turn_full_gaming_on());
        report.boost_changed = true;
    }

    fn turn_full_gaming_on(&mut self) -> Parts {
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
            return refused(plain_refusal(error));
        }
        // A boost that fails does not hold G-Mode back: each part is said.
        let boost = part(self.control.set_full_gaming_boost(permit));
        let g_mode = if !self.slept() {
            part(self.control.set_g_mode(permit, true))
        } else {
            PartResult::Skipped(SLEPT.to_owned())
        };
        (boost, g_mode)
    }

    fn slept(&self) -> bool {
        self.asked != self.sleeps.load(Ordering::SeqCst)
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
            Ok(None) => None,
            // Also said, so that it replaces an earlier failure.
            Ok(Some(Readback::Confirmed(_))) => Some(boost_write(WriteOutcome::Confirmed)),
            Ok(Some(_)) => Some(boost_write(WriteOutcome::Unconfirmed)),
            Err(error) => Some(boost_write(failed(error))),
        };
        // powercfg takes a while, and nothing is started after a sleep.
        if self.slept() {
            let slept = WriteOutcome::NotStarted(SLEPT_LEAVING.to_owned());
            return Err(slept);
        }
        Ok(())
    }
}

/// Why G-Mode cannot be turned on, in words for a card.
pub(super) fn plain_refusal(error: BackendError) -> String {
    match error {
        BackendError::Unsupported(_) => NO_G_MODE.to_owned(),
        BackendError::InvalidValue(_) => BAD_RETURN_SETTING.to_owned(),
        BackendError::NoReturnMode => NO_RETURN_MODE.to_owned(),
        other => other.to_string(),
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
