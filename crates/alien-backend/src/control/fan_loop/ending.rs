//! Who holds a session's loop, and how the session is ended.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, MutexGuard};

use super::FanPlan;
use super::runner::{Restore, StartError};
use crate::control::session::State;
use crate::control::{CoolingControl, CoolingPermit, DisableError, DisableReport};

/// Extra tries, at once, when leaving manual mode fails.
const RESTORE_RETRIES: usize = 2;

impl Restore {
    /// Whether the machine may still be in manual mode with its fans low.
    pub(super) fn left_fans_unsafe(&self) -> bool {
        match self {
            Self::Disabled(result) | Self::DisabledAfterPanic(result) => {
                *result
                    == Err(DisableError::StillInManualMode {
                        fans_at_full: false,
                    })
            }
            Self::Panicked => true,
            Self::AlreadyDisabled | Self::StillOn(_) => false,
        }
    }
}

/// Adds the CPU step to how the fans were left. It runs once, when no more fan
/// tries follow, so that a slow `powercfg` delays none of them or a warning.
pub(super) fn finish_disable(control: &CoolingControl, restore: Restore) -> Restore {
    match restore {
        Restore::Disabled(result) => Restore::Disabled(control.finish_disable(result)),
        Restore::DisabledAfterPanic(result) => {
            Restore::DisabledAfterPanic(control.finish_disable(result))
        }
        other => other,
    }
}

/// One more try at a session already revoked, by the loop or from outside.
/// The previous mode is not put back: a mode found by now was chosen later.
pub(super) fn retry_disable(control: &CoolingControl) -> Restore {
    let Some(state) = control.revoke_if(None) else {
        return Restore::AlreadyDisabled;
    };
    catch_unwind(AssertUnwindSafe(|| control.restore(state, false)))
        .map_or(Restore::Panicked, Restore::Disabled)
}

/// A session's one running loop. Dropping it, even by a panic, lets control be
/// enabled again.
pub(crate) struct Claim {
    control: Arc<CoolingControl>,
    session: u64,
    counts: (usize, usize),
}

impl Claim {
    /// The machine's fan and sensor counts, which every plan has to fit.
    pub(super) fn counts(&self) -> (usize, usize) {
        self.counts
    }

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
            counts: (capabilities.fan_count, capabilities.sensor_count),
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
