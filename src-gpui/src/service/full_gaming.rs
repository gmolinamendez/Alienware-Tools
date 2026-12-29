//! Full Gaming: G-Mode on, which runs the fans itself, and CPU boost
//! Aggressive while plugged in. Any other choice, or turning control off,
//! leaves it again. Whether it is on is only what is read back: the snapshot
//! reports G-Mode on.
//!
//! Running curves end first, by the change to a normal power mode that stops
//! them anyway. Then the session writes the boost mode and G-Mode.

use gpui_kit::Context;

use super::control::{Operation, Phase, Setting, WriteOutcome};
use super::{PartResult, Request, Service};
use crate::components::simple_choices::BALANCED;
use crate::control_ui::written;

/// The app cannot read the power source, so this is always said.
pub const FULL_GAMING_CPU_NOTE: &str = "The CPU part works only when the computer is plugged in.";

const NO_G_MODE: &str = "This computer does not report G-Mode.";
const NOT_READ: &str = "The computer has not been read yet.";
const NOT_AVAILABLE: &str = "Cooling control is not available.";
const CONTROL_OFF: &str = "Control is off.";
const BUSY: &str = "Wait until the change now being written is done.";
const NO_WAY_BACK: &str = "First apply a power mode in Custom, so the fan curves can be stopped.";
const INTERRUPTED: &str = "Not confirmed, because something else was asked for.";
const NOT_SENT: &str = "Not started, because something else was asked for.";
const NOT_STARTED: &str = "Full Gaming was not started.";
const NOT_REACHED: &str = "Not started, because the fan curves did not stop.";

/// How the latest Full Gaming press went, part by part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullGaming {
    /// Ending the running curves. `Nothing` if none ran.
    pub curves: PartResult,
    pub cpu_boost: PartResult,
    pub g_mode: PartResult,
}

impl FullGaming {
    fn not_started(curves: PartResult, why: String) -> Self {
        let boost_why = match curves {
            PartResult::Failed(_) => NOT_REACHED,
            _ => NOT_STARTED,
        };
        Self {
            curves,
            cpu_boost: PartResult::Skipped(boost_why.to_owned()),
            g_mode: PartResult::Failed(why),
        }
    }
}

/// Which part is on its way.
#[derive(Debug)]
enum Stage {
    Curves,
    /// The boost mode and G-Mode, with how the curves ended.
    Writes(PartResult),
}

#[derive(Debug, Default)]
pub(super) struct FullGamingState {
    stage: Option<Stage>,
    last: Option<FullGaming>,
}

impl Service {
    /// Why Full Gaming is not offered, in plain words. `None` while it is.
    pub fn full_gaming_refusal(&self) -> Option<&str> {
        if !self.driver.available() {
            return Some(NOT_AVAILABLE);
        }
        match self.telemetry.capabilities() {
            None => Some(NOT_READ),
            Some(capabilities) if !capabilities.g_mode => Some(NO_G_MODE),
            Some(_) => self.control.g_mode_problem(),
        }
    }

    /// Full Gaming was asked for and its parts are still on their way.
    pub fn full_gaming_running(&self) -> bool {
        self.full_gaming.stage.is_some()
    }

    /// Until [`ForgetLastWrite`](super::Request).
    pub fn last_full_gaming(&self) -> Option<&FullGaming> {
        self.full_gaming.last.as_ref()
    }

    /// The card. A profile in the middle of its writes is not cut off.
    pub(super) fn press_full_gaming(&mut self, cx: &mut Context<Self>) {
        if self.applying().is_some() {
            let why = BUSY.to_owned();
            let result = FullGaming::not_started(PartResult::Nothing, why);
            self.finish_full_gaming(result, cx);
            return;
        }
        self.apply_full_gaming(cx);
    }

    pub(super) fn apply_full_gaming(&mut self, cx: &mut Context<Self>) {
        if self.full_gaming_running() {
            return;
        }
        self.control.forget_last_write();
        // Parts of a press that was left say nothing about this one.
        self.control.take_full_gaming();
        match self.curves_to_leave() {
            Err(why) => {
                let result = FullGaming::not_started(PartResult::Nothing, why);
                self.finish_full_gaming(result, cx);
            }
            Ok(Some(index)) => {
                self.full_gaming.stage = Some(Stage::Curves);
                self.push(Operation::PowerMode(index), cx);
            }
            Ok(None) => self.write_full_gaming(PartResult::Nothing, cx),
        }
        cx.notify();
    }

    /// The power state that ends the running curves, `None` if none run.
    fn curves_to_leave(&self) -> Result<Option<usize>, String> {
        if let Some(why) = self.full_gaming_refusal() {
            return Err(why.to_owned());
        }
        match self.control.phase() {
            Phase::On if !self.control.in_flight() => {}
            Phase::On => return Err(BUSY.to_owned()),
            _ => return Err(CONTROL_OFF.to_owned()),
        }
        if !self.control.curves_running() {
            return Ok(None);
        }
        let capabilities = self.telemetry.capabilities();
        let count = capabilities.map_or(0, |known| known.power_state_count);
        let state_of =
            |code: u8| (1..count).find(|&index| self.control.mode_code(index) == Some(code));
        let back = self.control.return_mode().and_then(state_of);
        let index = back.or_else(|| state_of(BALANCED));
        index.map(Some).ok_or_else(|| NO_WAY_BACK.to_owned())
    }

    fn write_full_gaming(&mut self, curves: PartResult, cx: &mut Context<Self>) {
        self.control.forget_last_write();
        self.full_gaming.stage = Some(Stage::Writes(curves));
        self.push(Operation::FullGaming, cx);
    }

    fn finish_full_gaming(&mut self, result: FullGaming, cx: &mut Context<Self>) {
        self.full_gaming.stage = None;
        self.full_gaming.last = Some(result);
        cx.notify();
    }

    /// Call after every report of the control session.
    pub(super) fn advance_full_gaming(&mut self, cx: &mut Context<Self>) {
        let ended = self.control.phase() != Phase::On && !self.control.in_flight();
        match &self.full_gaming.stage {
            None => {}
            Some(Stage::Curves) => match self.control.last_write_of(Setting::PowerMode) {
                Some(write) if matches!(write.outcome, WriteOutcome::Confirmed) && !ended => {
                    self.write_full_gaming(PartResult::Done, cx);
                }
                None if !ended => {}
                write => {
                    let why = write.map_or_else(|| CONTROL_OFF.to_owned(), written);
                    let curves = PartResult::Failed(why);
                    let result = FullGaming::not_started(curves, NOT_REACHED.to_owned());
                    self.finish_full_gaming(result, cx);
                }
            },
            Some(Stage::Writes(curves)) => {
                let curves = curves.clone();
                let off = || PartResult::Failed(CONTROL_OFF.to_owned());
                let parts = self.control.take_full_gaming();
                if let Some((cpu_boost, g_mode)) = parts.or_else(|| ended.then(|| (off(), off()))) {
                    let result = FullGaming {
                        curves,
                        cpu_boost,
                        g_mode,
                    };
                    self.finish_full_gaming(result, cx);
                }
            }
        }
    }

    /// A request of the user's own takes over. Its own write leaves G-Mode,
    /// so only the write not yet sent is dropped.
    pub(super) fn interrupt_full_gaming(&mut self, request: &Request) {
        let takes_over = matches!(
            request,
            Request::ApplyPowerMode { .. } | Request::ApplyCurves(_) | Request::DisableControl
        );
        if !takes_over {
            return;
        }
        let Some(stage) = self.full_gaming.stage.take() else {
            return;
        };
        self.driver.drop_queued_full_gaming();
        let unconfirmed = || PartResult::Failed(INTERRUPTED.to_owned());
        let not_sent = || PartResult::Skipped(NOT_SENT.to_owned());
        self.full_gaming.last = Some(match stage {
            Stage::Curves => FullGaming {
                curves: unconfirmed(),
                cpu_boost: not_sent(),
                g_mode: not_sent(),
            },
            Stage::Writes(curves) => FullGaming {
                curves,
                cpu_boost: unconfirmed(),
                g_mode: unconfirmed(),
            },
        });
    }

    pub(super) fn forget_full_gaming(&mut self) {
        self.full_gaming.last = None;
    }
}
