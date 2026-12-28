//! Which index selects which power mode code, and how that is learned and kept.
//! One index has one code and one code has one index.

use std::collections::BTreeMap;

use alien_core::{Machine, PowerMode, RememberedModes};

use super::CoolingControl;
use super::measured_modes::codes_on_start;
use super::session::State;

#[derive(Debug, Default)]
pub(super) struct KnownModes(BTreeMap<u8, usize>);

impl KnownModes {
    pub(super) fn index_of(&self, code: u8) -> Option<usize> {
        self.0.get(&code).copied()
    }

    pub(super) fn code_at(&self, index: usize) -> Option<u8> {
        let mut entries = self.0.iter();
        entries.find(|&(_, &at)| at == index).map(|(&code, _)| code)
    }

    /// Replaces what was known about either of the two.
    pub(super) fn learn(&mut self, index: usize, code: u8) {
        self.0.retain(|_, &mut at| at != index);
        self.0.insert(code, index);
    }

    pub(super) fn forget(&mut self, code: u8) {
        self.0.remove(&code);
    }

    /// Adds the entries, code by index, that contradict nothing known.
    pub(super) fn fill(&mut self, entries: &BTreeMap<usize, u8>) {
        for (&index, &code) in entries {
            if self.index_of(code).is_none() && self.code_at(index).is_none() {
                self.0.insert(code, index);
            }
        }
    }

    /// The BIOS modes, code by index. Index 0 is manual mode.
    pub(super) fn normal(&self) -> BTreeMap<usize, u8> {
        let kept = self
            .0
            .iter()
            .filter(|&(&code, &index)| index != 0 && PowerMode::is_normal(code));
        kept.map(|(&code, &index)| (index, code)).collect()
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

impl CoolingControl {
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
}

impl State {
    /// A confirmed write: the power state at `index` leads to `code`.
    pub(super) fn learn(&mut self, index: usize, code: u8) {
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
    pub(super) fn seed(&mut self, machine: Option<Machine>, power_states: usize) {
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
}
