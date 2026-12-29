//! What a helper process needs to leave manual mode if the app dies or its
//! fan loop hangs, and how it then does so.

use std::collections::BTreeMap;
use std::sync::Arc;

use alien_core::PowerMode;

use super::session::{Changes, State};
use super::{CoolingControl, DisableError, DisableReport};

/// How many reads of an unreadable mode before giving up without a write.
const MODE_READS: u32 = 3;

/// The way back from a manual mode this session set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualHold {
    /// The power mode code from before the first write.
    pub previous: u8,
    pub return_mode: Option<u8>,
    /// Known normal mode codes by the index of the power state.
    pub codes: BTreeMap<usize, u8>,
}

/// Told when manual mode is held and when it no longer is. It is called while
/// the control state is locked, so it must not block.
pub trait ManualWatch: Send + Sync {
    /// Manual mode is held, or about to be set, and the app is at work.
    fn holding(&self, hold: &ManualHold);
    /// Manual mode could not be left. The app is alive and waits for the user,
    /// so only its death calls for help.
    fn waiting(&self, hold: &ManualHold);
    fn released(&self);
    /// A run of the tool is about to start: what was last said still holds,
    /// and the app is not hung. One restore can take longer than the
    /// helper waits.
    fn working(&self);
}

/// What [`CoolingControl::give_back`] found and did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GivenBack {
    /// Nothing was written: the machine is in another mode.
    NotManual,
    /// Nothing was written: the mode or the fans could not be read.
    Unreadable,
    Restored(Result<DisableReport, DisableError>),
}

impl CoolingControl {
    /// Only the first watch is kept.
    pub fn watch(&self, watch: Arc<dyn ManualWatch>) {
        // Refused only if one is set already.
        let _ = self.watch.set(watch);
    }

    /// Leaves a manual mode that another process set, the way
    /// [`disable`](Self::disable) would. Writes only if the machine is in
    /// manual mode now. Never call it on a control that is in use.
    pub fn give_back(&self, hold: &ManualHold, restore_previous_mode: bool) -> GivenBack {
        let mode = (0..MODE_READS).find_map(|_| self.settled_power_mode());
        match mode.map(|mode| mode.raw) {
            None => return GivenBack::Unreadable,
            Some(PowerMode::MANUAL_RAW) => {}
            Some(_) => return GivenBack::NotManual,
        }
        let Ok(capabilities) = self.backend.capabilities() else {
            return GivenBack::Unreadable;
        };
        let mut state = self.state();
        let count = capabilities.power_state_count;
        let usable = hold
            .codes
            .iter()
            .filter(|&(&index, &code)| index != 0 && index < count && PowerMode::is_normal(code));
        let usable = usable.map(|(&index, &code)| (index, code)).collect();
        state.known_modes.fill(&usable);
        state.return_mode = hold
            .return_mode
            .filter(|&code| state.known_modes.index_of(code).is_some());
        state.changes = Some(Changes {
            capabilities,
            tcc_max: None,
            previous: hold.previous,
            mode: true,
            boost: true,
            g_mode: false,
        });
        GivenBack::Restored(self.restore(state, restore_previous_mode))
    }

    pub(super) fn tell_working(&self) {
        if let Some(watch) = self.watch.get() {
            watch.working();
        }
    }

    /// Says that the app is still at work on a manual mode it holds.
    pub(super) fn beat(&self) {
        self.tell_holding(&self.state());
    }

    pub(super) fn tell_holding(&self, state: &State) {
        if let Some((watch, hold)) = self.watch.get().zip(state.manual_hold()) {
            watch.holding(&hold);
        }
    }

    pub(super) fn tell_waiting(&self, state: &State) {
        if let Some((watch, hold)) = self.watch.get().zip(state.manual_hold()) {
            watch.waiting(&hold);
        }
    }

    /// Manual mode, if this session set it, is no longer held.
    pub(super) fn release(&self, state: &mut State) {
        if std::mem::take(&mut state.manual)
            && let Some(watch) = self.watch.get()
        {
            watch.released();
        }
    }
}

impl State {
    fn manual_hold(&self) -> Option<ManualHold> {
        let changes = self.changes.as_ref().filter(|_| self.manual)?;
        Some(ManualHold {
            previous: changes.previous,
            return_mode: self.return_mode,
            codes: self.known_modes.normal(),
        })
    }
}
