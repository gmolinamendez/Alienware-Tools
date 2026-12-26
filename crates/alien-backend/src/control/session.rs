//! The cooling session: who may write, and every write.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use alien_core::{Capabilities, CpuBoostMode, Percent, PowerMode, Readback, ThermalSnapshot};

use super::permit::new_session;
use super::{
    Action, Command, CoolingPermit, OverclockingConfirmer, TccConfirmation, ThermalWriter, Written,
    XmpConfirmation,
};
use crate::BackendError;

/// What was changed since control was first enabled and still needs undoing.
#[derive(Debug)]
pub(super) struct Changes {
    pub(super) capabilities: Capabilities,
    tcc_max: Option<u8>,
    /// Power mode code from before the first write.
    pub(super) previous: u8,
    pub(super) mode: bool,
    pub(super) boost: bool,
}

#[derive(Debug, Default)]
pub(super) struct State {
    active: Option<u64>,
    pub(super) changes: Option<Changes>,
    /// Power mode code to index, learned only from the user's own choices.
    pub(super) known_modes: BTreeMap<u8, usize>,
    /// The last BIOS mode the user chose and the machine confirmed.
    pub(super) return_mode: Option<u8>,
}

impl State {
    fn changes(&mut self, permit: &CoolingPermit) -> Result<&mut Changes, BackendError> {
        if self.active != Some(permit.session) {
            return Err(BackendError::ControlOff);
        }
        self.changes.as_mut().ok_or(BackendError::ControlOff)
    }

    fn require_return_mode(&self) -> Result<(), BackendError> {
        self.return_mode.map(drop).ok_or(BackendError::NoReturnMode)
    }
}

/// The only way to write thermal and power settings.
///
/// Nothing is written until [`enable`](Self::enable), and enabling writes
/// nothing either. Writes wait for each other and for running reads, so call
/// them off the UI thread. Call [`disable`](Self::disable) before exiting:
/// dropping this value restores nothing.
pub struct CoolingControl {
    pub(super) backend: Arc<dyn ThermalWriter>,
    state: Mutex<State>,
}

impl CoolingControl {
    pub fn new(backend: Arc<dyn ThermalWriter>) -> Self {
        Self {
            backend,
            state: Mutex::default(),
        }
    }

    /// Call only for an explicit user action. `overclocking` is the "Enable
    /// overclocking controls" setting: without it no confirmer exists, so TCC
    /// and XMP cannot be written.
    pub fn enable(
        &self,
        overclocking: bool,
    ) -> Result<(CoolingPermit, Option<OverclockingConfirmer>), BackendError> {
        let mut state = self.state();
        let capabilities = self.backend.capabilities()?;
        if capabilities.fan_count == 0 {
            return Err(BackendError::NoFanDevice);
        }
        let snapshot = self.backend.thermal_snapshot()?;
        let previous = snapshot
            .power_mode
            .ok_or(BackendError::Unreadable("power mode"))?
            .raw;
        // Unfinished changes keep the mode from before them.
        let unfinished = state.changes.take().filter(|old| old.mode || old.boost);
        state.changes = Some(unfinished.unwrap_or(Changes {
            capabilities,
            tcc_max: snapshot.tcc.map(|tcc| tcc.max),
            previous,
            mode: false,
            boost: false,
        }));
        let (permit, confirmer) = new_session(overclocking);
        state.active = Some(permit.session);
        Ok((permit, confirmer))
    }

    pub fn set_manual_mode(
        &self,
        permit: &CoolingPermit,
    ) -> Result<Readback<PowerMode>, BackendError> {
        let mut state = self.state();
        state.changes(permit)?;
        self.require_g_mode_off(&state)?;
        state.require_return_mode()?;
        let written = self.send(Action::Manual)?;
        state.changes(permit)?.mode = true;
        judge(written, power_mode, |mode| {
            mode.raw == PowerMode::MANUAL_RAW
        })
    }

    /// `index` counts the power states the machine reports.
    pub fn set_power_mode(
        &self,
        permit: &CoolingPermit,
        index: usize,
    ) -> Result<Readback<PowerMode>, BackendError> {
        let mut state = self.state();
        if index >= state.changes(permit)?.capabilities.power_state_count {
            return Err(BackendError::InvalidValue("power mode index"));
        }
        self.require_g_mode_off(&state)?;
        // Index 0 is manual mode on most machines.
        if index == 0 {
            state.require_return_mode()?;
        }
        let written = self.send(Action::Power(index))?;
        state.changes(permit)?.mode = true;
        let announced = written.sent.as_ref().ok().copied().flatten();
        let result = judge(written, power_mode, |mode| Some(mode.raw) == announced)?;
        if let Readback::Confirmed(mode) = &result {
            state.known_modes.insert(mode.raw, index);
            if mode.raw != PowerMode::MANUAL_RAW && mode.raw != PowerMode::G_MODE_RAW {
                state.return_mode = Some(mode.raw);
            }
        }
        Ok(result)
    }

    /// Returns the power mode that was reached. Turning G-mode off never ends
    /// in manual mode without an error.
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
        // Turning G-mode off applies this stored index, which the tool does
        // not check, and index 0 is manual mode.
        let return_index = usize::from(self.backend.g_mode_return_index());
        if return_index >= capabilities.power_state_count {
            return Err(BackendError::InvalidValue("stored G-mode return mode"));
        }
        if return_index == 0 && state.return_mode.is_none() {
            self.require_g_mode_off(&state)?;
            return Err(BackendError::NoReturnMode);
        }
        let written = self.send(Action::GMode(on))?;
        state.changes(permit)?.mode = true;
        if on {
            return judge(written, power_mode, |mode| {
                mode.raw == PowerMode::G_MODE_RAW
            });
        }
        // Turning G-mode off applies a stored mode, which can be manual.
        match written.after.ok().as_ref().and_then(power_mode) {
            Some(mode) if mode.raw == PowerMode::G_MODE_RAW => {
                written.sent?;
                Ok(Readback::Differs(mode))
            }
            Some(mode) if mode.raw != PowerMode::MANUAL_RAW => Ok(Readback::Confirmed(mode)),
            _ => self.leave_manual_mode(&mut state).map(Readback::Confirmed),
        }
    }

    /// Takes one value per fan, in fan order.
    pub fn set_fan_boost(
        &self,
        permit: &CoolingPermit,
        boosts: &[Percent],
    ) -> Result<Readback<Vec<u32>>, BackendError> {
        let mut state = self.state();
        if boosts.len() != state.changes(permit)?.capabilities.fan_count {
            return Err(BackendError::InvalidValue("one boost per fan is needed"));
        }
        state.require_return_mode()?;
        let wanted: Vec<u8> = boosts.iter().map(|boost| boost.get()).collect();
        let written = self.send(Action::FanBoost(wanted.clone()))?;
        state.changes(permit)?.boost = true;
        judge(written, fan_boosts, |actual| boosts_match(&wanted, actual))
    }

    /// Windows has no command in the tool to read this back, and disabling
    /// control does not restore it.
    pub fn set_cpu_boost_mode(
        &self,
        permit: &CoolingPermit,
        ac: CpuBoostMode,
        dc: CpuBoostMode,
    ) -> Result<(), BackendError> {
        let mut state = self.state();
        state.changes(permit)?;
        self.send(Action::CpuBoost { ac, dc })?.sent.map(drop)
    }

    /// The tool enforces the lower limit, which cannot be read in advance.
    pub fn set_tcc(
        &self,
        permit: &CoolingPermit,
        confirmation: TccConfirmation,
    ) -> Result<Readback<u8>, BackendError> {
        let TccConfirmation { session, celsius } = confirmation;
        let mut state = self.state();
        let changes = state.changes(permit)?;
        if session != permit.session {
            return Err(BackendError::ControlOff);
        }
        if !changes.capabilities.tcc {
            return Err(BackendError::Unsupported("TCC control"));
        }
        let max = changes.tcc_max.ok_or(BackendError::Unreadable("TCC"))?;
        if celsius == 0 || celsius > max {
            return Err(BackendError::InvalidValue("TCC above the maximum or zero"));
        }
        let written = self.send(Action::Tcc(celsius))?;
        let current = |after: &ThermalSnapshot| after.tcc.map(|tcc| tcc.current);
        judge(written, current, |&actual| actual == celsius)
    }

    pub fn set_xmp(
        &self,
        permit: &CoolingPermit,
        confirmation: XmpConfirmation,
    ) -> Result<Readback<u8>, BackendError> {
        let XmpConfirmation { session, profile } = confirmation;
        let mut state = self.state();
        let changes = state.changes(permit)?;
        if session != permit.session {
            return Err(BackendError::ControlOff);
        }
        if !changes.capabilities.xmp {
            return Err(BackendError::Unsupported("XMP control"));
        }
        let written = self.send(Action::Xmp(profile))?;
        judge(
            written,
            |after| after.xmp_profile,
            |&actual| actual == profile.get(),
        )
    }

    /// The tool's other mode commands leave part of G-mode switched on, so it
    /// is only ever left through its own command.
    fn require_g_mode_off(&self, state: &State) -> Result<(), BackendError> {
        let snapshot = self.backend.settled_snapshot()?;
        let mode = snapshot
            .power_mode
            .ok_or(BackendError::Unreadable("power mode"))?;
        if mode.raw == PowerMode::G_MODE_RAW {
            // With no return mode and stored index 0, turning G-mode off
            // here would end in manual mode.
            let stuck = state.return_mode.is_none() && self.backend.g_mode_return_index() == 0;
            return Err(if stuck {
                BackendError::GModeNeedsKeyboard
            } else {
                BackendError::GModeOn
            });
        }
        Ok(())
    }

    /// Revokes the permit and returns the state for undoing the changes.
    pub(super) fn revoke(&self) -> MutexGuard<'_, State> {
        let mut state = self.state();
        state.active = None;
        state
    }

    pub(super) fn send(&self, action: Action) -> Result<Written, BackendError> {
        self.backend.write(&Command(action))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // The state stays usable for restoring if a holder panicked.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A matching read-back wins even if the tool reported a failure, such as a
/// timeout after the write had landed.
fn judge<T>(
    written: Written,
    read: impl FnOnce(&ThermalSnapshot) -> Option<T>,
    matches: impl FnOnce(&T) -> bool,
) -> Result<Readback<T>, BackendError> {
    match written.after.ok().as_ref().and_then(read) {
        Some(actual) if matches(&actual) => Ok(Readback::Confirmed(actual)),
        actual => {
            written.sent?;
            Ok(actual.map_or(Readback::Unknown, Readback::Differs))
        }
    }
}

fn power_mode(snapshot: &ThermalSnapshot) -> Option<PowerMode> {
    snapshot.power_mode.clone()
}

pub(super) fn fan_boosts(snapshot: &ThermalSnapshot) -> Option<Vec<u32>> {
    snapshot.fans.iter().map(|fan| fan.boost).collect()
}

/// The tool truncates twice when it scales, so it may report one less.
pub(super) fn boosts_match(wanted: &[u8], actual: &[u32]) -> bool {
    wanted.len() == actual.len()
        && wanted.iter().zip(actual).all(|(&wanted, &actual)| {
            let wanted = u32::from(wanted);
            actual == wanted || actual + 1 == wanted
        })
}
