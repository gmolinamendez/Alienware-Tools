//! Undoing a session's changes. The machine must never be left in manual mode
//! with its fans held low.

use std::sync::MutexGuard;

use alien_core::{Capabilities, Percent, PowerMode};

use super::session::{State, boosts_match, fan_boosts};
use super::{Action, CoolingControl};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeSource {
    /// The mode from before control was enabled.
    Previous,
    /// Another BIOS mode than that one: the return mode, which the user
    /// picked.
    ReturnMode,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisableReport {
    /// The power mode code disabling returned to, if it had to change it.
    pub applied_mode: Option<(u8, ModeSource)>,
    /// Something else changed the CPU boost mode, so it was not put back.
    pub cpu_boost_left: bool,
}

/// Control is off, but the machine needs attention.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DisableError {
    /// This session changed neither the power mode nor the fans, so nothing was
    /// written: another program may be controlling the fans on purpose.
    #[error("manual mode was not set by this session (mode readable: {readable})")]
    ManualModeNotOurs { readable: bool },
    /// G-mode is still on because turning it off could end in manual mode.
    #[error("turn G-mode off with the keyboard key first (fan boost reset: {boost_reset})")]
    GModeNeedsKeyboard { boost_reset: bool },
    /// Fans were set to full instead of being reset.
    #[error("the machine is still in manual mode (fans at full: {fans_at_full})")]
    StillInManualMode { fans_at_full: bool },
    /// Everything else was restored. Nothing retries this by itself: offer the
    /// user "Try again", which calls [`CoolingControl::disable`] once more.
    #[error("the CPU boost mode was not restored")]
    CpuBoostNotRestored,
    #[error("not everything was restored (mode: {mode_restored}, fan boost: {boost_reset})")]
    Incomplete {
        mode_restored: bool,
        boost_reset: bool,
    },
}

enum ModeOutcome {
    /// The mode is as it should be. Holds what was applied to get there.
    Restored(Option<(u8, ModeSource)>),
    Failed,
    NeedsKeyboard,
}

struct FanWrite {
    confirmed: bool,
    /// The power mode code read after the write.
    mode_after: Option<u8>,
}

impl CoolingControl {
    /// Revokes the permit, then returns to a BIOS power mode and resets fan
    /// boost. `restore_previous_mode` is the user's setting. It only decides
    /// between BIOS modes: manual mode this session changed is always left.
    /// The CPU boost mode this session changed is put back after the fans.
    /// After an error that left changes behind, call it again.
    pub fn disable(&self, restore_previous_mode: bool) -> Result<DisableReport, DisableError> {
        let cooling = self.restore(self.revoke(), restore_previous_mode);
        self.finish_disable(cooling)
    }

    /// Undoes the fan and power mode changes of a session that has already
    /// been revoked. [`finish_disable`](Self::finish_disable) has to follow.
    pub(super) fn restore(
        &self,
        mut state: MutexGuard<'_, State>,
        restore_previous_mode: bool,
    ) -> Result<DisableReport, DisableError> {
        self.tell_holding(&state);
        let restored = self.undo(&mut state, restore_previous_mode);
        match restored {
            Ok(_) => self.release(&mut state),
            Err(_) => self.tell_waiting(&state),
        }
        restored
    }

    fn undo(
        &self,
        state: &mut State,
        restore_previous_mode: bool,
    ) -> Result<DisableReport, DisableError> {
        let Some(changes) = &state.changes else {
            return Ok(DisableReport::default());
        };
        let boost_changed = changes.boost;
        if !changes.mode && !boost_changed {
            let mode = self.settled_power_mode().map(|mode| mode.raw);
            if is_manual(mode) {
                let readable = mode.is_some();
                return Err(DisableError::ManualModeNotOurs { readable });
            }
            state.changes = None;
            return Ok(DisableReport::default());
        }

        let outcome = self.restore_mode(state, restore_previous_mode);
        if is_manual(self.current_mode()) {
            let fans_at_full = self.hold_fans_full(state);
            return Err(DisableError::StillInManualMode { fans_at_full });
        }
        let boost_reset = !boost_changed || self.reset_boost(state)?;
        let applied_mode = match outcome {
            ModeOutcome::Restored(applied) if boost_reset => applied,
            ModeOutcome::NeedsKeyboard => {
                return Err(DisableError::GModeNeedsKeyboard { boost_reset });
            }
            outcome => {
                return Err(DisableError::Incomplete {
                    mode_restored: matches!(outcome, ModeOutcome::Restored(_)),
                    boost_reset,
                });
            }
        };
        state.changes = None;
        Ok(DisableReport {
            applied_mode,
            ..DisableReport::default()
        })
    }

    /// Like [`restore`](Self::restore), for when there may be no time for a
    /// read first: the mode to return to is written at once. Use only for a
    /// machine last seen in manual mode. A mode chosen since then is lost.
    pub(super) fn restore_urgently(
        &self,
        mut state: MutexGuard<'_, State>,
        restore_previous_mode: bool,
    ) -> Result<DisableReport, DisableError> {
        let sent = first_target(&state, restore_previous_mode);
        let applied = sent.and_then(|(mode, source, index)| {
            // Nothing was read before this write, so only what the tool
            // announces can show that the index leads elsewhere.
            let after = self.send_power(&mut state, index, mode, None);
            (after == Some(mode)).then_some((mode, source))
        });
        let mut report = self.restore(state, restore_previous_mode)?;
        report.applied_mode = report.applied_mode.or(applied);
        Ok(report)
    }

    /// Another program can switch to manual mode at any moment, so the mode is
    /// read again with the fans at 0.
    fn reset_boost(&self, state: &mut State) -> Result<bool, DisableError> {
        let Some(changes) = &state.changes else {
            return Ok(true);
        };
        let reset = self.set_every_fan(changes.capabilities.fan_count, 0);
        if is_manual(reset.mode_after) {
            let fans_at_full = self.hold_fans_full(state);
            return Err(DisableError::StillInManualMode { fans_at_full });
        }
        Ok(reset.confirmed)
    }

    /// Changes the power mode if it has to.
    fn restore_mode(&self, state: &mut State, restore_previous: bool) -> ModeOutcome {
        let Some(changes) = &state.changes else {
            return ModeOutcome::Restored(None);
        };
        let previous = changes.previous;
        let restores = restore_previous && changes.mode;
        let mut current = self.current_mode();
        let mut applied = None;
        // G-mode that was asked for here goes with control, whatever the
        // setting says, unless it is also the mode to return to.
        let to_leave = restores || changes.g_mode;
        let was_on_before = restores && previous == PowerMode::G_MODE_RAW;
        if to_leave && !was_on_before && current == Some(PowerMode::G_MODE_RAW) {
            let capabilities = changes.capabilities;
            if !self.can_leave_g_mode(state, capabilities) {
                return ModeOutcome::NeedsKeyboard;
            }
            let through_manual = self.hold_for_g_mode_off(state);
            // A failure shows in the read-back.
            let _ = self.send(Action::GMode(false));
            current = self.current_mode();
            // Still on: the restore setting must not turn that into success.
            // An unreadable mode is not that: it counts as manual below.
            if current == Some(PowerMode::G_MODE_RAW) {
                if through_manual {
                    self.release(state);
                }
                return ModeOutcome::Failed;
            }
            if current.is_some() {
                state.forget_g_mode_request();
            }
            if current == Some(previous) {
                applied = Some((previous, ModeSource::Previous));
            }
        }
        if !(restores && current != Some(previous) || is_manual(current)) {
            return ModeOutcome::Restored(applied);
        }
        match target(state, previous, restore_previous) {
            Some((mode, source)) if self.apply_mode(state, current, mode) => {
                ModeOutcome::Restored(Some((mode, source)))
            }
            _ => ModeOutcome::Failed,
        }
    }

    /// The tool does not check the stored index it applies, and index 0 is
    /// manual mode, which needs a mode to go to afterwards.
    pub(super) fn can_leave_g_mode(&self, state: &State, capabilities: Capabilities) -> bool {
        let index = usize::from(self.backend.g_mode_return_index());
        index < capabilities.power_state_count && (index != 0 || after_g_mode(state).is_some())
    }

    /// Sets every fan to full, for a machine that may be in manual mode.
    pub(super) fn hold_fans_full(&self, state: &mut State) -> bool {
        let Some(changes) = &mut state.changes else {
            return false;
        };
        changes.boost = true;
        let fan_count = changes.capabilities.fan_count;
        self.set_every_fan(fan_count, Percent::MAX).confirmed
    }

    pub(super) fn settled_power_mode(&self) -> Option<PowerMode> {
        self.tell_working();
        self.backend.settled_snapshot().ok()?.power_mode
    }

    fn current_mode(&self) -> Option<u8> {
        self.settled_power_mode().map(|mode| mode.raw)
    }

    /// Applies a BIOS mode and confirms it by reading back.
    pub(super) fn apply_mode(&self, state: &mut State, current: Option<u8>, mode: u8) -> bool {
        if mode == PowerMode::G_MODE_RAW {
            // A failure shows in the read-back below.
            let _ = self.send(Action::GMode(true));
        } else if current != Some(PowerMode::G_MODE_RAW) {
            // Selecting another mode would not switch G-mode fully off.
            let index = state.known_modes.index_of(mode);
            if let Some(index) = index.filter(|_| current != Some(mode)) {
                self.send_power(state, index, mode, current);
            }
        }
        self.current_mode() == Some(mode)
    }

    /// Sends the power state thought to lead to `mode`, and returns the mode
    /// read after it. The index is forgotten if the machine shows that it
    /// leads elsewhere: the tool announces another code, or the machine moved
    /// to another normal mode than the one read `before`. A write that did not
    /// land says nothing, and forgetting then could lose the only way out of
    /// manual mode.
    fn send_power(
        &self,
        state: &mut State,
        index: usize,
        mode: u8,
        before: Option<u8>,
    ) -> Option<u8> {
        // A failure shows in the reads that follow.
        let written = self.send(Action::Power(index)).ok()?;
        let announced = written.sent.ok().flatten();
        let after = written.after.ok().and_then(|after| after.power_mode);
        let after = after.map(|mode| mode.raw);
        let moved = before.zip(after).is_some_and(|(before, after)| {
            after != mode && after != before && PowerMode::is_normal(after)
        });
        if moved || announced.is_some_and(|announced| announced != mode) {
            state.forget(mode);
        }
        after
    }

    fn set_every_fan(&self, fan_count: usize, boost: u8) -> FanWrite {
        let wanted = vec![boost; fan_count];
        let Ok(written) = self.send(Action::FanBoost(wanted.clone())) else {
            return FanWrite {
                confirmed: false,
                mode_after: self.current_mode(),
            };
        };
        let after = written.after.ok();
        let actual = after.as_ref().and_then(fan_boosts);
        FanWrite {
            confirmed: actual.is_some_and(|actual| boosts_match(&wanted, &actual)),
            mode_after: after.and_then(|after| after.power_mode.map(|mode| mode.raw)),
        }
    }
}

/// An unreadable mode is treated as manual.
fn is_manual(mode: Option<u8>) -> bool {
    mode.is_none_or(|mode| mode == PowerMode::MANUAL_RAW)
}

/// The BIOS mode to return to. Manual mode is never a target, and an index is
/// only used if it is known: see [`State::known_modes`].
fn target(state: &State, previous: u8, restore_previous: bool) -> Option<(u8, ModeSource)> {
    let before = previous;
    let reachable =
        previous == PowerMode::G_MODE_RAW || state.known_modes.index_of(previous).is_some();
    let previous = (previous != PowerMode::MANUAL_RAW && reachable)
        .then_some((previous, ModeSource::Previous));
    // The return mode may be the one read when control was turned on, which
    // the user did not pick.
    let chosen = state.return_mode.map(|mode| {
        let source = if mode == before {
            ModeSource::Previous
        } else {
            ModeSource::ReturnMode
        };
        (mode, source)
    });
    if restore_previous {
        previous.or(chosen)
    } else {
        chosen.or(previous)
    }
}

/// The BIOS mode a restore would choose and the index that selects it, if the
/// session changed the mode and a single `setpower` can reach it.
fn first_target(state: &State, restore_previous: bool) -> Option<(u8, ModeSource, usize)> {
    let changes = state.changes.as_ref().filter(|changes| changes.mode)?;
    let (mode, source) = target(state, changes.previous, restore_previous)?;
    let index = state.known_modes.index_of(mode);
    let index = index.filter(|_| mode != PowerMode::G_MODE_RAW)?;
    Some((mode, source, index))
}

/// The confirmed BIOS mode to apply after turning G-mode off. A previous
/// G-mode is not one: the point is to leave it.
pub(super) fn after_g_mode(state: &State) -> Option<u8> {
    let previous = state.changes.as_ref()?.previous;
    let (mode, _) = target(state, previous, previous != PowerMode::G_MODE_RAW)?;
    (mode != PowerMode::G_MODE_RAW).then_some(mode)
}
