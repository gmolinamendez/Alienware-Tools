//! Using a profile: its power mode and then its cooling choice. Everything is
//! checked before the first write, and a confirmed mode is not undone if the
//! fans then fail. Lights, refresh rate, CPU boost, temperature limit and
//! memory profile are not part of it. A Full Gaming profile is the Full
//! Gaming press, with its CPU boost.

mod plan;

use alien_core::SavedCurve;
use gpui_kit::Context;

use super::control::{Operation, Phase, Setting, WriteOutcome};
use super::{Request, Service};
use crate::control_ui::written;
use plan::{Fans, Steps};
pub use plan::{NO_WAY_BACK, NOT_LEARNED};

const CONTROL_OFF: &str = "Control is off.";
const MODE_NOT_CONFIRMED: &str =
    "The power mode was not confirmed, so the fan curves were not started.";
const CURVES_UNKNOWN: &str =
    "The power mode was not confirmed. Check whether the fan curves still run.";
const INTERRUPTED: &str = "Not confirmed, because something else was asked for.";
const NOT_SENT: &str = "Not started, because something else was asked for.";

/// What pressing the button would do to one part of the computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartForecast {
    /// The line for the confirmation dialog.
    Write(String),
    /// Why this part is left as it is.
    Skip(String),
    /// The profile has no such part.
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forecast {
    pub power_mode: PartForecast,
    pub fans: PartForecast,
    /// Only a Full Gaming profile has this part.
    pub cpu_boost: PartForecast,
}

/// How one part went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartResult {
    Done,
    Skipped(String),
    Failed(String),
    /// The profile has no such part.
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileApply {
    pub name: String,
    pub power_mode: PartResult,
    pub fans: PartResult,
    /// Only a Full Gaming profile has this part.
    pub cpu_boost: PartResult,
}

/// Which write of a profile is on its way.
#[derive(Debug)]
enum Waiting {
    /// Full Gaming reports its own parts.
    FullGaming,
    /// The power mode, with what the fans get after it.
    Mode(Fans),
    Curves,
}

#[derive(Debug)]
struct Run {
    /// Filled in as each part ends.
    result: ProfileApply,
    waiting: Waiting,
}

#[derive(Debug, Default)]
pub(super) struct Applying {
    run: Option<Run>,
    last: Option<ProfileApply>,
}

impl Service {
    /// What [`ApplyProfile`](super::Request) would do, also while control is
    /// off. `Err` is the sentence to show beside the locked button.
    pub fn profile_forecast(&self, name: &str) -> Result<Forecast, String> {
        self.profile_steps(name).map(|steps| steps.forecast())
    }

    /// The name of the profile being used right now.
    pub fn applying(&self) -> Option<&str> {
        let run = self.applying.run.as_ref();
        run.map(|run| run.result.name.as_str())
    }

    /// How the latest use of a profile went, until
    /// [`ForgetLastWrite`](super::Request).
    pub fn last_profile_apply(&self) -> Option<&ProfileApply> {
        self.applying.last.as_ref()
    }

    pub(super) fn apply_profile(&mut self, name: String, cx: &mut Context<Self>) {
        if self.applying.run.is_some() {
            return;
        }
        self.control.forget_boost_failure();
        let steps = match self.control.phase() {
            Phase::On => self.profile_steps(&name),
            _ => Err(CONTROL_OFF.to_owned()),
        };
        let Steps { mode, fans } = match steps {
            Ok(steps) => steps,
            Err(why) => {
                self.applying.last = Some(ProfileApply {
                    name,
                    power_mode: PartResult::Failed(why),
                    fans: PartResult::Nothing,
                    cpu_boost: PartResult::Nothing,
                });
                cx.notify();
                return;
            }
        };
        let result = ProfileApply {
            name,
            power_mode: mode.result_without_write(),
            fans: fans.result_without_write(),
            cpu_boost: PartResult::Nothing,
        };
        self.control.forget_last_write();
        if matches!(fans, Fans::FullGaming) {
            let waiting = Waiting::FullGaming;
            self.applying.run = Some(Run { result, waiting });
            self.apply_full_gaming(cx);
            // A refusal has its result already.
            self.advance_profile(cx);
        } else if let Some(index) = mode.index() {
            let waiting = Waiting::Mode(fans);
            self.applying.run = Some(Run { result, waiting });
            self.push(Operation::PowerMode(index), cx);
        } else if let Fans::Start(curves, _) = fans {
            self.start_curves(result, &curves, cx);
        }
        cx.notify();
    }

    fn start_curves(
        &mut self,
        result: ProfileApply,
        curves: &[SavedCurve],
        cx: &mut Context<Self>,
    ) {
        self.control.forget_last_write();
        // A step of the curves before these says nothing about them.
        self.driver.forget_pending_curves();
        let waiting = Waiting::Curves;
        self.applying.run = Some(Run { result, waiting });
        self.apply_curves(curves, cx);
        // Curves refused at once have their result already.
        self.advance_profile(cx);
    }

    /// Call after every report of the control session.
    pub(super) fn advance_profile(&mut self, cx: &mut Context<Self>) {
        self.advance_full_gaming(cx);
        let Some(run) = &self.applying.run else {
            return;
        };
        let setting = match run.waiting {
            Waiting::FullGaming => return self.take_full_gaming_result(cx),
            Waiting::Mode(_) => Setting::PowerMode,
            Waiting::Curves => Setting::Curves,
        };
        let ended = self.control.phase() != Phase::On && !self.control.in_flight();
        let write = self.control.last_write_of(setting);
        if write.is_none() && !ended {
            return;
        }
        let outcome = match write {
            Some(write) if matches!(write.outcome, WriteOutcome::Confirmed) => PartResult::Done,
            Some(write) => PartResult::Failed(written(write)),
            None => PartResult::Failed(CONTROL_OFF.to_owned()),
        };
        let Some(Run {
            mut result,
            waiting,
        }) = self.applying.run.take()
        else {
            return;
        };
        match waiting {
            // Returned above.
            Waiting::FullGaming => {}
            Waiting::Curves => result.fans = outcome,
            Waiting::Mode(fans) => {
                let done = outcome == PartResult::Done;
                result.power_mode = outcome;
                match fans {
                    Fans::Start(curves, _) if done && !ended => {
                        return self.start_curves(result, &curves, cx);
                    }
                    Fans::Stop if done => result.fans = PartResult::Done,
                    Fans::Start(..) => {
                        result.fans = PartResult::Skipped(MODE_NOT_CONFIRMED.to_owned());
                    }
                    Fans::Stop => result.fans = PartResult::Failed(CURVES_UNKNOWN.to_owned()),
                    Fans::Skip(_) | Fans::Nothing | Fans::FullGaming => {}
                }
            }
        }
        self.applying.last = Some(result);
        cx.notify();
    }

    fn take_full_gaming_result(&mut self, cx: &mut Context<Self>) {
        if self.full_gaming_running() {
            return;
        }
        let Some(Run { mut result, .. }) = self.applying.run.take() else {
            return;
        };
        if let Some(full) = self.last_full_gaming() {
            result.cpu_boost = full.cpu_boost.clone();
            result.fans = match &full.curves {
                PartResult::Failed(why) => PartResult::Failed(why.clone()),
                _ => full.g_mode.clone(),
            };
        }
        self.applying.last = Some(result);
        cx.notify();
    }

    /// A request of the user's own takes over: what has not ended is left.
    pub(super) fn interrupt_profile(&mut self, request: &Request) {
        let takes_over = matches!(
            request,
            Request::ApplyPowerMode { .. } | Request::ApplyCurves(_) | Request::DisableControl
        );
        if !takes_over {
            return;
        }
        if let Some(Run {
            mut result,
            waiting,
        }) = self.applying.run.take()
        {
            let unconfirmed = PartResult::Failed(INTERRUPTED.to_owned());
            match waiting {
                Waiting::FullGaming => {
                    result.fans = unconfirmed.clone();
                    result.cpu_boost = unconfirmed;
                }
                Waiting::Curves => result.fans = unconfirmed,
                Waiting::Mode(fans) => {
                    result.power_mode = unconfirmed.clone();
                    match fans {
                        Fans::Start(..) => {
                            result.fans = PartResult::Skipped(NOT_SENT.to_owned());
                        }
                        Fans::Stop => result.fans = unconfirmed,
                        Fans::Skip(_) | Fans::Nothing | Fans::FullGaming => {}
                    }
                }
            }
            self.applying.last = Some(result);
        }
    }

    pub(super) fn forget_profile_apply(&mut self) {
        self.applying.last = None;
    }
}
