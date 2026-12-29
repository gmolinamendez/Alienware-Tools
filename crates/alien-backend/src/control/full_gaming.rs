//! What Full Gaming needs beside [`set_g_mode`](CoolingControl::set_g_mode):
//! asking whether G-mode can be used, leaving it before another choice, and a
//! CPU boost mode for plugged in that is put back on the way out.

use alien_core::{CpuBoost, CpuBoostMode, PowerMode, Readback};

use super::{CoolingControl, CoolingPermit};
use crate::BackendError;

/// The boost mode from before Full Gaming, to put back when leaving it. In
/// memory only: the boost crash record covers a run that never gets there.
#[derive(Debug, Clone)]
pub(super) struct BeforeFullGaming {
    plan: String,
    plugged_in: u32,
}

fn aggressive() -> u32 {
    CpuBoostMode::Aggressive.code().into()
}

impl CoolingControl {
    /// Whether G-mode could be turned on and left again. Reads only.
    pub fn check_g_mode(&self, permit: &CoolingPermit) -> Result<(), BackendError> {
        let mut state = self.state();
        let capabilities = state.changes(permit)?.capabilities;
        if !capabilities.g_mode {
            return Err(BackendError::Unsupported("G-mode"));
        }
        let return_index = usize::from(self.backend.g_mode_return_index());
        if return_index >= capabilities.power_state_count {
            return Err(BackendError::InvalidValue("stored G-mode return mode"));
        }
        if return_index == 0 && state.return_mode.is_none() {
            return Err(BackendError::NoReturnMode);
        }
        Ok(())
    }

    /// Turns G-mode off if it is read as on, whoever turned it on. `false`
    /// means it was off and nothing was sent.
    pub fn leave_g_mode(&self, permit: &CoolingPermit) -> Result<bool, BackendError> {
        self.require_permit(permit)?;
        let mode = self.backend.settled_snapshot()?.power_mode;
        let mode = mode.ok_or(BackendError::Unreadable("power mode"))?;
        if mode.raw != PowerMode::G_MODE_RAW {
            return Ok(false);
        }
        match self.set_g_mode(permit, false)? {
            Readback::Differs(reached) if reached.raw == PowerMode::G_MODE_RAW => {
                Err(BackendError::Rejected)
            }
            _ => Ok(true),
        }
    }

    /// Sets the plugged-in boost mode to Aggressive. The battery value stays.
    pub fn set_full_gaming_boost(
        &self,
        permit: &CoolingPermit,
    ) -> Result<Readback<CpuBoost>, BackendError> {
        let mut memory = self.boost_memory();
        self.require_permit(permit)?;
        let before = self.backend.plan_boost(None)?;
        let wanted = CpuBoost {
            plugged_in: aggressive(),
            on_battery: before.boost.on_battery,
        };
        // Noted first: a write that fails halfway is still put back.
        if before.boost.plugged_in != aggressive() {
            memory.full_gaming = Some(BeforeFullGaming {
                plan: before.plan.clone(),
                plugged_in: before.boost.plugged_in,
            });
        }
        self.write_boost(permit, &mut memory, &before, wanted)
    }

    /// Puts back what [`set_full_gaming_boost`](Self::set_full_gaming_boost)
    /// changed, if the value is still the one it wrote. `None` if there is
    /// nothing to put back.
    pub fn put_back_full_gaming_boost(
        &self,
        permit: &CoolingPermit,
    ) -> Result<Option<Readback<CpuBoost>>, BackendError> {
        let mut memory = self.boost_memory();
        self.require_permit(permit)?;
        let Some(noted) = memory.full_gaming.clone() else {
            return Ok(None);
        };
        let current = self.backend.plan_boost(Some(&noted.plan))?;
        if current.boost.plugged_in != aggressive() {
            memory.full_gaming = None;
            return Ok(None);
        }
        let wanted = CpuBoost {
            plugged_in: noted.plugged_in,
            on_battery: current.boost.on_battery,
        };
        let written = self.write_boost(permit, &mut memory, &current, wanted)?;
        if matches!(written, Readback::Confirmed(_)) {
            memory.full_gaming = None;
        }
        Ok(Some(written))
    }
}
