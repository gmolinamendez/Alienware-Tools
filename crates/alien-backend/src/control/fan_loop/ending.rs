//! Who holds a session's loop, and how the session is ended.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, MutexGuard};

use super::FanPlan;
use super::runner::{Restore, StartError};
use crate::control::session::State;
use crate::control::{CoolingControl, CoolingPermit, DisableError, DisableReport};

/// Extra tries when leaving manual mode fails.
const RESTORE_RETRIES: usize = 2;

/// A session's one running loop. Dropping it, even by a panic, lets control be
/// enabled again.
pub(crate) struct Claim {
    control: Arc<CoolingControl>,
    session: u64,
}

impl Claim {
    /// Checks the plan and marks the session's loop as running.
    pub(crate) fn take(
        control: &Arc<CoolingControl>,
        permit: &CoolingPermit,
        plan: &FanPlan,
    ) -> Result<Arc<Self>, StartError> {
        let mut state = control.state();
        let capabilities = state.changes(permit)?.capabilities;
        if !plan.fits(capabilities.fan_count, capabilities.sensor_count) {
            return Err(StartError::PlanDoesNotFit);
        }
        if state.looping.is_some() {
            return Err(StartError::AlreadyRunning);
        }
        state.looping = Some(permit.session);
        Ok(Arc::new(Self {
            control: Arc::clone(control),
            session: permit.session,
        }))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut state = self.control.state();
        if state.looping == Some(self.session) {
            state.looping = None;
        }
    }
}

/// Disables control if `session` still holds it. A panic on the way out gets
/// one more try. `urgent` writes the power mode before reading anything.
pub(super) fn disable_session(
    control: &CoolingControl,
    session: u64,
    restore_previous_mode: bool,
    urgent: bool,
) -> Restore {
    let Some(state) = control.revoke_if(Some(session)) else {
        return Restore::AlreadyDisabled;
    };
    let attempt = |state| {
        catch_unwind(AssertUnwindSafe(|| {
            restore_with_retries(control, state, restore_previous_mode, urgent)
        }))
    };
    if let Ok(result) = attempt(state) {
        return Restore::Disabled(result);
    }
    // Nobody can have enabled control meanwhile: the loop still holds it.
    match control.revoke_if(None).map(attempt) {
        Some(Ok(result)) => Restore::DisabledAfterPanic(result),
        _ => Restore::Panicked,
    }
}

/// Tries again if the machine could not be put right.
fn restore_with_retries(
    control: &CoolingControl,
    state: MutexGuard<'_, State>,
    restore_previous_mode: bool,
    urgent: bool,
) -> Result<DisableReport, DisableError> {
    let mut result = if urgent {
        control.restore_urgently(state, restore_previous_mode)
    } else {
        control.restore(state, restore_previous_mode)
    };
    for _ in 0..RESTORE_RETRIES {
        let failed = matches!(
            result,
            Err(DisableError::StillInManualMode { .. } | DisableError::Incomplete { .. })
        );
        let Some(state) = failed.then(|| control.revoke_if(None)).flatten() else {
            break;
        };
        result = control.restore(state, restore_previous_mode);
    }
    result
}
