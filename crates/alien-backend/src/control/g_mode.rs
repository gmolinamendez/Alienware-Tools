//! G-mode. The tool leaves it by applying a stored power mode of its own,
//! which can be manual mode, so where it ended up is checked every time.

use alien_core::{PowerMode, Readback};

use super::restore::after_g_mode;
use super::session::{State, judge, power_mode};
use super::{Action, CoolingControl, CoolingPermit, Written};
use crate::BackendError;

impl CoolingControl {
    /// Returns the power mode that was reached. Turning G-mode off then applies
    /// the previous mode, or else the one the user chose, if either is known.
    /// It never ends in manual mode without an error.
    pub fn set_g_mode(
        &self,
        permit: &CoolingPermit,
        on: bool,
    ) -> Result<Readback<PowerMode>, BackendError> {
        let mut state = self.state();
        let capabilities = state.changes(permit)?.capabilities;
        if !capabilities.g_mode {
            return Err(BackendError::Unsupported("G-mode"));
        }
        // The tool does not check the stored index, and 0 is manual mode.
        let return_index = usize::from(self.backend.g_mode_return_index());
        if on {
            if return_index >= capabilities.power_state_count {
                return Err(BackendError::InvalidValue("stored G-mode return mode"));
            }
            if return_index == 0 && state.return_mode.is_none() {
                self.require_g_mode_off(&state)?;
                return Err(BackendError::NoReturnMode);
            }
        } else if !self.can_leave_g_mode(&state, capabilities) {
            self.require_g_mode_off(&state)?;
            // G-mode is already off, but the command would still apply the index.
            return Err(if return_index == 0 {
                BackendError::NoReturnMode
            } else {
                BackendError::GModeNeedsKeyboard
            });
        }
        // Marked first: what was turned on here is turned off with control.
        state.changes(permit)?.g_mode |= on;
        let through_manual = !on && self.hold_for_g_mode_off(&mut state);
        let written = self.send(Action::GMode(on)).inspect_err(|_| {
            if through_manual {
                self.release(&mut state);
            }
        })?;
        state.changes(permit)?.mode = true;
        if on {
            return judge(written, power_mode, |mode| {
                mode.raw == PowerMode::G_MODE_RAW
            });
        }
        let settled = self.settle_after_g_mode(&mut state, written);
        // Only a machine still in manual mode needs the helper from here.
        let stuck = matches!(settled, Err(BackendError::StillInManualMode { .. }));
        if through_manual && !stuck {
            self.release(&mut state);
        }
        if matches!(&settled, Ok(Readback::Confirmed(mode) | Readback::Differs(mode))
            if mode.raw != PowerMode::G_MODE_RAW)
        {
            state.forget_g_mode_request();
        }
        settled
    }

    /// Call before every command that turns G-mode off. With index 0 stored it
    /// goes by way of manual mode, so the helper is told first, in case the app
    /// does not get to the end of it. `true` if the helper was told.
    pub(super) fn hold_for_g_mode_off(&self, state: &mut State) -> bool {
        let through_manual = self.backend.g_mode_return_index() == 0;
        if through_manual {
            state.manual = true;
            self.tell_holding(state);
        }
        through_manual
    }

    fn settle_after_g_mode(
        &self,
        state: &mut State,
        written: Written,
    ) -> Result<Readback<PowerMode>, BackendError> {
        let mut reached = written.after.ok().as_ref().and_then(power_mode);
        let raw = reached.as_ref().map(|mode| mode.raw);
        if raw == Some(PowerMode::G_MODE_RAW) {
            written.sent?;
            return Ok(reached.map_or(Readback::Unknown, Readback::Differs));
        }
        let wanted = after_g_mode(state);
        if let Some(wanted) = wanted.filter(|&wanted| raw != Some(wanted)) {
            // A failure shows in the read-back.
            self.apply_mode(state, raw, wanted);
            reached = self.settled_power_mode();
        }
        match reached {
            Some(mode) if mode.raw != PowerMode::MANUAL_RAW => {
                Ok(if wanted.is_none_or(|wanted| wanted == mode.raw) {
                    Readback::Confirmed(mode)
                } else {
                    Readback::Differs(mode)
                })
            }
            _ => Err(BackendError::StillInManualMode {
                fans_at_full: self.hold_fans_full(state),
            }),
        }
    }

    /// The tool's other mode commands leave part of G-mode switched on, so it
    /// is only ever left through its own command.
    pub(super) fn require_g_mode_off(&self, state: &State) -> Result<(), BackendError> {
        let mode = self
            .backend
            .settled_snapshot()?
            .power_mode
            .ok_or(BackendError::Unreadable("power mode"))?;
        if mode.raw != PowerMode::G_MODE_RAW {
            return Ok(());
        }
        let changes = state.changes.as_ref().ok_or(BackendError::ControlOff)?;
        let stuck = !self.can_leave_g_mode(state, changes.capabilities);
        Err(if stuck {
            BackendError::GModeNeedsKeyboard
        } else {
            BackendError::GModeOn
        })
    }
}
