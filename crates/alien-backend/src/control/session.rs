//! The cooling session: who may write, and every write.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use alien_core::{
    Capabilities, Machine, Percent, PowerMode, Readback, RememberedModes, ThermalSnapshot,
};

use super::cpu_boost::BoostMemory;
use super::known_modes::KnownModes;
use super::measured_modes::codes_on_start;
use super::permit::new_session;
use super::{
    Action, Command, CoolingPermit, OverclockingConfirmer, TccConfirmation, ThermalWriter, Written,
    XmpConfirmation,
};
use crate::BackendError;

#[derive(Debug, thiserror::Error)]
pub enum EnableError {
    /// Stop the loop, or disable control and let the loop end, then try again.
    #[error("a fan loop is running or still finishing")]
    LoopRunning,
    #[error(transparent)]
    Backend(#[from] BackendError),
}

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
    /// Learned from confirmed writes, in this run or an earlier one, or
    /// measured for this model. Modes are never tried to learn them.
    pub(super) known_modes: KnownModes,
    /// What an earlier run saved, until the first enable has looked at it.
    recalled: Option<RememberedModes>,
    /// Set by the first enable: the machine, if it can be told, and how many
    /// power states it has.
    seeded: Option<(Option<Machine>, usize)>,
    /// The normal BIOS mode to go back to. Always one with a known index.
    pub(super) return_mode: Option<u8>,
    /// The session whose fan loop is running.
    pub(super) looping: Option<u64>,
}

impl State {
    pub(super) fn changes(&mut self, permit: &CoolingPermit) -> Result<&mut Changes, BackendError> {
        if self.active != Some(permit.session) {
            return Err(BackendError::ControlOff);
        }
        self.changes.as_mut().ok_or(BackendError::ControlOff)
    }

    /// A confirmed write: the power state at `index` leads to `code`.
    fn learn(&mut self, index: usize, code: u8) {
        self.known_modes.learn(index, code);
        self.keep_return_mode_reachable();
    }

    /// The index saved for `code` was seen to lead elsewhere.
    pub(super) fn forget(&mut self, code: u8) {
        self.known_modes.forget(code);
        self.keep_return_mode_reachable();
    }

    fn keep_return_mode_reachable(&mut self) {
        let known = &self.known_modes;
        self.return_mode = self
            .return_mode
            .filter(|&code| known.index_of(code).is_some());
    }

    /// Takes up what was saved or measured for `machine`. Only once, so that
    /// an entry forgotten since does not come back.
    fn seed(&mut self, machine: Option<Machine>, power_states: usize) {
        if self.seeded.is_some() {
            return;
        }
        if let Some(machine) = &machine {
            let saved = self.recalled.take();
            let codes = codes_on_start(machine, power_states, saved.as_ref());
            self.known_modes.fill(&codes);
        }
        self.seeded = Some((machine, power_states));
    }

    fn require_return_mode(&self) -> Result<(), BackendError> {
        self.return_mode.map(drop).ok_or(BackendError::NoReturnMode)
    }
}

/// The power modes the app knows, for the pages and the settings file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownState {
    /// Normal mode code by the index of the power state.
    pub codes: BTreeMap<usize, u8>,
    pub return_mode: Option<u8>,
    /// Control was enabled before, so `codes` holds all that is known.
    pub seeded: bool,
    /// What to save. `None` before the first enable, or if the machine cannot
    /// be told.
    pub remembered: Option<RememberedModes>,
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
    /// Apart from the session state, so that a slow `powercfg` holds up no
    /// fan write. Lock order: this one, then `state`, never the reverse.
    pub(super) cpu_boost: Mutex<BoostMemory>,
}

impl CoolingControl {
    pub fn new(backend: Arc<dyn ThermalWriter>) -> Self {
        Self {
            backend,
            state: Mutex::default(),
            cpu_boost: Mutex::default(),
        }
    }

    /// Gives what an earlier run saved. It is used from the first
    /// [`enable`](Self::enable) on, and only on the same model, BIOS and
    /// number of power states. Writes nothing.
    pub fn recall(&self, modes: Option<RememberedModes>) {
        self.state().recalled = modes;
    }

    /// Waits for a running write.
    pub fn known_state(&self) -> KnownState {
        let state = self.state();
        let seeded = state.seeded.as_ref();
        let power_states = seeded.map_or(0, |&(_, count)| count);
        let codes = state.known_modes.normal();
        let remembered = seeded.and_then(|(machine, count)| {
            let machine = machine.clone()?;
            Some(RememberedModes::new(machine, *count, codes.clone()))
        });
        // Entries the settings file would refuse are not shown either.
        let codes = codes
            .into_iter()
            .filter(|&(index, _)| index < power_states)
            .collect();
        KnownState {
            codes,
            return_mode: state.return_mode,
            seeded: seeded.is_some(),
            remembered,
        }
    }

    /// Call only for an explicit user action. `overclocking` is the "Enable
    /// overclocking controls" setting: without it no confirmer exists, so TCC
    /// and XMP cannot be written.
    pub fn enable(
        &self,
        overclocking: bool,
    ) -> Result<(CoolingPermit, Option<OverclockingConfirmer>), EnableError> {
        let mut state = self.state();
        if state.looping.is_some() {
            return Err(EnableError::LoopRunning);
        }
        let capabilities = self.backend.capabilities()?;
        if capabilities.fan_count == 0 {
            return Err(BackendError::NoFanDevice.into());
        }
        let snapshot = self.backend.thermal_snapshot()?;
        let previous = snapshot
            .power_mode
            .ok_or(BackendError::Unreadable("power mode"))?
            .raw;
        // Unfinished changes keep the mode from before them.
        let unfinished = state.changes.take().filter(|old| old.mode || old.boost);
        state.seed(self.backend.machine(), capabilities.power_state_count);
        // A normal mode with a known index is a way back from the start.
        let present = PowerMode::is_normal(previous)
            && state
                .known_modes
                .index_of(previous)
                .is_some_and(|at| at != 0);
        if present {
            state.return_mode = Some(previous);
        }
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
        // Marked first, so that a panic during the write is still undone.
        let changes = state.changes(permit)?;
        let marked = std::mem::replace(&mut changes.mode, true);
        let written = self
            .send(Action::Manual)
            .inspect_err(|_| changes.mode = marked)?;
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
        let expected = state.known_modes.code_at(index);
        let written = self.send(Action::Power(index))?;
        state.changes(permit)?.mode = true;
        let announced = written.sent.as_ref().ok().copied().flatten();
        if let Some(expected) = expected
            && announced.is_some_and(|announced| announced != expected)
        {
            state.forget(expected);
        }
        let result = judge(written, power_mode, |mode| Some(mode.raw) == announced)?;
        if let Readback::Confirmed(mode) = &result {
            state.learn(index, mode.raw);
            if PowerMode::is_normal(mode.raw) {
                state.return_mode = Some(mode.raw);
            }
        }
        Ok(result)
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
        // Marked first: the fans may be written even if this never returns.
        let changes = state.changes(permit)?;
        let marked = std::mem::replace(&mut changes.boost, true);
        let sent = self.send(Action::FanBoost(wanted.clone()));
        let written = sent.inspect_err(|_| changes.boost = marked)?;
        judge(written, fan_boosts, |actual| boosts_match(&wanted, actual))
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

    /// Revokes the permit and returns the state for undoing the changes.
    pub(super) fn revoke(&self) -> MutexGuard<'_, State> {
        let mut state = self.state();
        state.active = None;
        state
    }

    /// Like [`revoke`](Self::revoke), but only while `session` holds control,
    /// or nobody does when `session` is `None`.
    pub(super) fn revoke_if(&self, session: Option<u64>) -> Option<MutexGuard<'_, State>> {
        let mut state = self.state();
        if state.active != session {
            return None;
        }
        state.active = None;
        Some(state)
    }

    /// Whether a revoked session still has changes that were never undone.
    pub(super) fn has_leftover_changes(&self) -> bool {
        let state = self.state();
        state.active.is_none() && state.changes.is_some()
    }

    /// Whether any session holds control.
    pub(super) fn has_session(&self) -> bool {
        self.state().active.is_some()
    }

    pub(super) fn is_active(&self, permit: &CoolingPermit) -> bool {
        self.state().active == Some(permit.session)
    }

    pub(super) fn send(&self, action: Action) -> Result<Written, BackendError> {
        self.backend.write(&Command(action))
    }

    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        // The state stays usable for restoring if a holder panicked.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A matching read-back wins even if the tool reported a failure, such as a
/// timeout after the write had landed.
pub(super) fn judge<T>(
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

pub(super) fn power_mode(snapshot: &ThermalSnapshot) -> Option<PowerMode> {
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
