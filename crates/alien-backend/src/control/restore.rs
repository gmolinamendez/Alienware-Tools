//! Undoing a session's changes. The machine must never be left in manual mode
//! with its fans held low.

use alien_core::{Capabilities, Percent, PowerMode};

use super::session::{State, boosts_match, fan_boosts};
use super::{Action, CoolingControl};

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
        let (capabilities, previous) = (changes.capabilities, changes.previous);
        let fan_count = capabilities.fan_count;
        let (mode_changed, mut boost_changed) = (changes.mode, changes.boost);
        if !mode_changed && !boost_changed {
            state.changes = None;
            return Ok(DisableReport::default());
        }

        let mut report = DisableReport::default();
        let mut mode_restored = true;
        let current = self.current_mode();
        let wants_previous = restore_previous_mode && mode_changed && current != Some(previous);
        if wants_previous || is_manual(current) {
            match target(&state, previous, restore_previous_mode) {
                Some((mode, source)) => {
                    mode_restored = self.apply_mode(&state, current, mode, capabilities);
                    report.applied_mode = mode_restored.then_some((mode, source));
                }
                None => mode_restored = false,
            }
        }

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
        Ok(report)
    }

    fn current_mode(&self) -> Option<u8> {
        let snapshot = self.backend.settled_snapshot().ok()?;
        snapshot.power_mode.map(|mode| mode.raw)
    }

    /// Applies a BIOS mode and confirms it by reading back.
    fn apply_mode(
        &self,
        state: &State,
        current: Option<u8>,
        mode: u8,
        capabilities: Capabilities,
    ) -> bool {
        if mode == PowerMode::G_MODE_RAW {
            // A failure shows in the read-back below.
            let _ = self.send(Action::GMode(true));
        } else {
            // The tool does not check the stored index it applies here.
            let stored = usize::from(self.backend.g_mode_return_index());
            if current == Some(PowerMode::G_MODE_RAW) && stored < capabilities.power_state_count {
                let _ = self.send(Action::GMode(false));
            }
            let index = state.known_modes.get(&mode);
            if let Some(&index) = index.filter(|_| self.current_mode() != Some(mode)) {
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
