//! Undoing a session's changes. The machine must never be left in manual mode
//! with its fans held low.

use alien_core::{Capabilities, Percent, PowerMode};

use super::session::{State, boosts_match, fan_boosts};
use super::{Action, CoolingControl};
use crate::BackendError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeSource {
    /// The mode from before control was enabled.
    Previous,
    /// The last BIOS mode the user chose.
    ReturnMode,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DisableReport {
    /// The power mode code disabling returned to, if it had to change it.
    pub applied_mode: Option<(u8, ModeSource)>,
}

/// Control is off, but not everything was undone. Call `disable` again.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum DisableError {
    /// Fans were set to full instead of being reset.
    #[error("the machine is still in manual mode (fans at full: {fans_at_full})")]
    StillInManualMode { fans_at_full: bool },
    #[error("not everything was restored (mode: {mode_restored}, fan boost: {boost_reset})")]
    Incomplete {
        mode_restored: bool,
        boost_reset: bool,
    },
}

impl CoolingControl {
    /// Revokes the permit, then returns to a BIOS power mode and resets fan
    /// boost. `restore_previous_mode` is the user's setting. It only decides
    /// between BIOS modes: manual mode is always left.
    pub fn disable(&self, restore_previous_mode: bool) -> Result<DisableReport, DisableError> {
        let mut state = self.revoke();
        let Some(changes) = &state.changes else {
            return Ok(DisableReport::default());
        };
        let capabilities = changes.capabilities;
        let fan_count = capabilities.fan_count;
        let mut boost_changed = changes.boost;
        if !changes.mode && !boost_changed {
            state.changes = None;
            return Ok(DisableReport::default());
        }

        let (mode_restored, applied_mode) = self.restore_mode(&state, restore_previous_mode);

        if is_manual(self.current_mode()) {
            let fans_at_full = self.set_every_fan(fan_count, Percent::MAX);
            if let Some(changes) = &mut state.changes {
                changes.boost = true;
            }
            return Err(DisableError::StillInManualMode { fans_at_full });
        }
        if boost_changed {
            boost_changed = !self.set_every_fan(fan_count, 0);
        }
        if !mode_restored || boost_changed {
            return Err(DisableError::Incomplete {
                mode_restored,
                boost_reset: !boost_changed,
            });
        }
        state.changes = None;
        Ok(DisableReport { applied_mode })
    }

    /// Changes the power mode if it has to. Returns whether that succeeded and
    /// which mode was applied.
    fn restore_mode(
        &self,
        state: &State,
        restore_previous: bool,
    ) -> (bool, Option<(u8, ModeSource)>) {
        let Some(changes) = &state.changes else {
            return (true, None);
        };
        let previous = changes.previous;
        let restores = restore_previous && changes.mode;
        let mut current = self.current_mode();
        let mut applied = None;
        if restores && current == Some(PowerMode::G_MODE_RAW) && previous != PowerMode::G_MODE_RAW {
            current = self.leave_g_mode(changes.capabilities);
            if current == Some(previous) {
                applied = Some((previous, ModeSource::Previous));
            }
        }
        if !(restores && current != Some(previous) || is_manual(current)) {
            return (true, applied);
        }
        let Some((mode, source)) = target(state, previous, restore_previous) else {
            return (false, applied);
        };
        let restored = self.apply_mode(state, current, mode);
        (restored, restored.then_some((mode, source)))
    }

    /// Applies the previous BIOS mode, or else the one the user chose. If that
    /// fails, sets every fan to full.
    pub(super) fn leave_manual_mode(&self, state: &mut State) -> Result<PowerMode, BackendError> {
        let Some(changes) = &state.changes else {
            return Err(BackendError::ControlOff);
        };
        let (previous, fan_count) = (changes.previous, changes.capabilities.fan_count);
        // A previous G-mode is not a way out: the user just asked to leave it.
        let restore_previous = previous != PowerMode::G_MODE_RAW;
        let applied = target(state, previous, restore_previous)
            .filter(|&(mode, _)| mode != PowerMode::G_MODE_RAW)
            .is_some_and(|(mode, _)| self.apply_mode(state, None, mode));
        let reached = applied.then(|| self.backend.settled_snapshot().ok());
        if let Some(mode) = reached.flatten().and_then(|snapshot| snapshot.power_mode)
            && mode.raw != PowerMode::MANUAL_RAW
        {
            return Ok(mode);
        }
        let fans_at_full = self.set_every_fan(fan_count, Percent::MAX);
        if let Some(changes) = &mut state.changes {
            changes.boost = true;
        }
        Err(BackendError::StillInManualMode { fans_at_full })
    }

    fn current_mode(&self) -> Option<u8> {
        let snapshot = self.backend.settled_snapshot().ok()?;
        snapshot.power_mode.map(|mode| mode.raw)
    }

    /// Returns the mode the machine is in afterwards.
    fn leave_g_mode(&self, capabilities: Capabilities) -> Option<u8> {
        // The tool does not check the stored index it applies here.
        if usize::from(self.backend.g_mode_return_index()) < capabilities.power_state_count {
            // A failure shows in the read-back.
            let _ = self.send(Action::GMode(false));
        }
        self.current_mode()
    }

    /// Applies a BIOS mode and confirms it by reading back.
    fn apply_mode(&self, state: &State, current: Option<u8>, mode: u8) -> bool {
        if mode == PowerMode::G_MODE_RAW {
            // A failure shows in the read-back below.
            let _ = self.send(Action::GMode(true));
        } else if current != Some(PowerMode::G_MODE_RAW) {
            // Selecting another mode would not switch G-mode fully off.
            let index = state.known_modes.get(&mode);
            if let Some(&index) = index.filter(|_| current != Some(mode)) {
                let _ = self.send(Action::Power(index));
            }
        }
        self.current_mode() == Some(mode)
    }

    fn set_every_fan(&self, fan_count: usize, boost: u8) -> bool {
        let wanted = vec![boost; fan_count];
        let Ok(written) = self.send(Action::FanBoost(wanted.clone())) else {
            return false;
        };
        let actual = written.after.ok().as_ref().and_then(fan_boosts);
        actual.is_some_and(|actual| boosts_match(&wanted, &actual))
    }
}

/// An unreadable mode is treated as manual.
fn is_manual(mode: Option<u8>) -> bool {
    mode.is_none_or(|mode| mode == PowerMode::MANUAL_RAW)
}

/// The BIOS mode to return to. Manual mode is never a target, and an index is
/// only used if the user's own choice revealed it.
fn target(state: &State, previous: u8, restore_previous: bool) -> Option<(u8, ModeSource)> {
    let reachable = previous == PowerMode::G_MODE_RAW || state.known_modes.contains_key(&previous);
    let previous = (previous != PowerMode::MANUAL_RAW && reachable)
        .then_some((previous, ModeSource::Previous));
    let chosen = state.return_mode.map(|mode| (mode, ModeSource::ReturnMode));
    if restore_previous {
        previous.or(chosen)
    } else {
        chosen.or(previous)
    }
}
