//! The blocking side of cooling control: what each request does to the
//! computer. It runs off the UI thread, one operation at a time, and knows
//! nothing of GPUI.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};

use alien_backend::{
    BackendError, CoolingControl, CoolingPermit, DisableError, DisableReport, FanLoop, FanPlan,
    KnownState, LoopEvent, LoopReport, LoopSettings, OverclockingConfirmer, Restore, StartError,
    StopRequest, ThermalWriter,
};
use alien_core::{PowerMode, Readback, RememberedModes};

mod full_gaming;
mod tuning;

use super::{LastWrite, Setting, WriteOutcome, other_apps};
use crate::service::helper::Guardian;
use crate::service::processes::Processes;
use crate::service::timing::{LOOP_INTERVAL, MAX_READING_GAP};

pub(in crate::service) use tuning::Tuning;

const CHANGING: &str = "The power mode is still changing.";
/// The first of the tool's power states.
const MANUAL_INDEX: usize = 0;
/// Nothing watches the fans in manual mode unless curves run.
const NO_PLAIN_MANUAL: &str = "Manual mode is used only by fan curves.";

pub(super) type Disabled = Result<DisableReport, DisableError>;

#[derive(Debug)]
pub(in crate::service) enum Operation {
    Enable {
        overclocking: bool,
        /// What the settings file holds.
        remembered: Option<RememberedModes>,
    },
    Disable,
    /// Disable before the computer sleeps or the app quits.
    EndForSleep,
    PowerMode(usize),
    Curves(FanPlan),
    Tune(Tuning),
    /// The writes of Full Gaming. Curves have been left before.
    FullGaming,
    /// The loop has ended by itself: let go of it.
    Reap,
}

/// What an operation did, and where the session stands after it.
#[derive(Debug, Default)]
pub(super) struct Report {
    /// Why enabling failed.
    pub(super) start_problem: Option<String>,
    pub(super) disabled: Option<Disabled>,
    pub(super) write: Option<LastWrite>,
    /// What a newly started loop reports.
    pub(super) events: Option<Receiver<LoopEvent>>,
    /// The normal power mode this operation confirmed.
    pub(super) normal_mode: Option<u8>,
    /// The power modes known after it. `None` while a loop holds the fans.
    pub(super) modes: Option<KnownState>,
    pub(super) enabled: bool,
    /// Control was enabled with overclocking controls on.
    pub(super) guarded: bool,
    /// A loop is held, running or waiting to be reaped.
    pub(super) curves_running: bool,
    /// An old app was running when the ended loop was let go of.
    pub(super) old_app_running: bool,
    /// Which curves the loop was just given: ticks of this plan or a later one
    /// say how they went.
    pub(super) plan: Option<u32>,
    /// The loop was asked to leave for a power mode and has not yet.
    pub(super) leaving: bool,
    /// How the writes of Full Gaming went.
    pub(super) full_gaming: Option<full_gaming::Parts>,
    /// A boost mode that could not be put back on leaving Full Gaming.
    pub(super) boost_left: Option<LastWrite>,
    /// A boost mode was written, or may have been.
    pub(super) boost_changed: bool,
    /// Why G-Mode could not be turned on, asked while control is on.
    pub(super) g_mode_problem: Option<String>,
}

pub(super) struct Session {
    control: Arc<CoolingControl>,
    /// Shared only with a CPU boost write, which the control checks again.
    permit: Option<Arc<CoolingPermit>>,
    /// Kept with the permit, if overclocking controls were on.
    confirmer: Option<OverclockingConfirmer>,
    fans: Option<FanLoop>,
    processes: Processes,
    /// The helper process, on real hardware.
    guardian: Option<Guardian>,
    /// The loop was asked to leave for a power mode.
    leaving: bool,
    /// Raised each time the computer is about to sleep.
    sleeps: Arc<AtomicU64>,
    /// The sleep count when the running operation was asked for.
    asked: u64,
}

impl Session {
    pub(super) fn new(
        backend: Arc<dyn ThermalWriter>,
        processes: Processes,
        guardian: Option<Guardian>,
        sleeps: Arc<AtomicU64>,
    ) -> Self {
        let control = Arc::new(CoolingControl::new(backend));
        if let Some(guardian) = &guardian {
            control.watch(guardian.watch());
        }
        Self {
            control,
            guardian,
            permit: None,
            confirmer: None,
            fans: None,
            processes,
            leaving: false,
            sleeps,
            asked: 0,
        }
    }

    /// For the sign that a sleep is coming, which cannot wait for the session.
    pub(super) fn cooling(&self) -> Arc<CoolingControl> {
        Arc::clone(&self.control)
    }

    /// `asked` is the sleep count when the user asked. A request from before a
    /// sleep is dropped: nothing starts after the computer wakes by itself.
    /// Disabling is never dropped.
    pub(super) fn run(
        &mut self,
        operation: Operation,
        asked: u64,
        restore_previous: bool,
    ) -> Report {
        self.asked = asked;
        let stale = asked != self.sleeps.load(Ordering::SeqCst);
        if let Some(guardian) = &self.guardian {
            guardian.restores_previous(restore_previous);
        }
        let mut report = Report::default();
        match operation {
            Operation::Disable => self.disable(StopRequest::User, restore_previous, &mut report),
            Operation::EndForSleep => {
                self.disable(StopRequest::Sleep, restore_previous, &mut report);
            }
            Operation::Reap => self.reap(&mut report),
            _ if stale => {}
            Operation::Enable {
                overclocking,
                remembered,
            } => {
                self.control.recall(remembered);
                self.enable(overclocking, &mut report);
            }
            Operation::PowerMode(index) => self.power_mode(index, &mut report),
            Operation::Curves(plan) => self.curves(plan, restore_previous, &mut report),
            Operation::Tune(tuning) => self.tune(tuning, &mut report),
            Operation::FullGaming => self.full_gaming(&mut report),
        }
        report.enabled = self.permit.is_some();
        report.guarded = self.confirmer.is_some();
        report.curves_running = self.fans.is_some();
        if self.permit.is_none()
            && self.fans.is_none()
            && let Some(guardian) = &mut self.guardian
        {
            guardian.control_ended();
        }
        // A running loop may hold the state for as long as a write takes.
        report.modes = self.fans.is_none().then(|| self.control.known_state());
        if let Some(permit) = self.permit.as_ref().filter(|_| self.fans.is_none()) {
            let problem = self.control.check_g_mode(permit).err();
            report.g_mode_problem = problem.map(full_gaming::plain_refusal);
        }
        report
    }

    fn enable(&mut self, overclocking: bool, report: &mut Report) {
        if self.permit.is_some() {
            return;
        }
        if let Some(refusal) = other_apps::refusal(&(self.processes)()) {
            report.start_problem = Some(refusal.to_owned());
            return;
        }
        // First, so that no helper of an earlier copy writes beside this one.
        if let Some(guardian) = &mut self.guardian
            && let Err(problem) = guardian.control_begins()
        {
            report.start_problem = Some(problem.to_owned());
            return;
        }
        match self.control.enable(overclocking) {
            Ok((permit, confirmer)) => {
                self.permit = Some(Arc::new(permit));
                self.confirmer = confirmer;
            }
            Err(error) => report.start_problem = Some(error.to_string()),
        }
    }

    /// Also the retry after a failed disable, when there is no permit.
    fn disable(&mut self, request: StopRequest, restore_previous: bool, report: &mut Report) {
        self.let_go();
        self.leaving = false;
        let stopped = self.fans.take().map(|fans| fans.stop(request).restore);
        report.disabled = Some(match stopped {
            Some(Restore::Disabled(result) | Restore::DisabledAfterPanic(result)) => result,
            _ => self.disable_without_loop(restore_previous),
        });
    }

    fn let_go(&mut self) {
        self.permit = None;
        self.confirmer = None;
    }

    /// A panic on the way leaves the machine's state unknown, which counts as
    /// manual.
    fn disable_without_loop(&self, restore_previous: bool) -> Disabled {
        let disabled = catch_unwind(AssertUnwindSafe(|| self.control.disable(restore_previous)));
        disabled.unwrap_or(Err(DisableError::StillInManualMode {
            fans_at_full: false,
        }))
    }

    fn reap(&mut self, report: &mut Report) {
        let Some(fans) = self.fans.take_if(|fans| !fans.is_running()) else {
            return;
        };
        let ended = fans.stop(StopRequest::User);
        if std::mem::take(&mut self.leaving) {
            self.left_curves(&ended, report);
        }
        self.ended(ended, report);
        report.old_app_running = other_apps::old_fan_app_runs(&(self.processes)());
    }

    fn ended(&mut self, ended: LoopReport, report: &mut Report) {
        if let Restore::StillOn(mode) = ended.restore {
            report.normal_mode = Some(mode);
        }
        if let Restore::Disabled(result) | Restore::DisabledAfterPanic(result) = ended.restore {
            self.let_go();
            report.disabled = Some(result);
        }
    }

    fn power_mode(&mut self, index: usize, report: &mut Report) {
        if index == MANUAL_INDEX {
            let refused = WriteOutcome::NotStarted(NO_PLAIN_MANUAL.to_owned());
            report.write = Some(power_write(refused));
            return;
        }
        // Manual mode is ours only while curves run, and a normal mode is the
        // way back from it: never held back.
        let curves = self.fans.as_ref().is_some_and(FanLoop::is_running);
        if self.permit.is_some()
            && !curves
            && let Some(refused) = self.held_back()
        {
            report.write = Some(power_write(refused));
            return;
        }
        let outcome = match self.fans.as_ref().filter(|fans| fans.is_running()) {
            Some(_) if self.leaving => not_now(),
            Some(fans) => match fans.leave_for_power_mode(index) {
                // How it went is known once the loop has ended.
                Ok(()) => {
                    self.leaving = true;
                    report.leaving = true;
                    return;
                }
                Err(error) => not_started(error),
            },
            None => match self.leave_full_gaming(report) {
                Ok(()) => self.set_power_mode(index, report),
                Err(outcome) => outcome,
            },
        };
        report.write = Some(power_write(outcome));
    }

    /// Why nothing new may be written beside the programs now running.
    fn held_back(&self) -> Option<WriteOutcome> {
        let refusal = other_apps::refusal(&(self.processes)())?;
        Some(WriteOutcome::NotStarted(refusal.to_owned()))
    }

    fn set_power_mode(&mut self, index: usize, report: &mut Report) -> WriteOutcome {
        let Some(permit) = &self.permit else {
            return failed(BackendError::ControlOff);
        };
        match self.control.set_power_mode(permit, index) {
            Ok(Readback::Confirmed(mode)) => {
                report.normal_mode = normal(mode);
                WriteOutcome::Confirmed
            }
            Ok(Readback::Differs(mode)) => WriteOutcome::Differs(mode.raw),
            Ok(Readback::Unknown) => WriteOutcome::Unconfirmed,
            Err(error) => failed(error),
        }
    }

    fn left_curves(&mut self, ended: &LoopReport, report: &mut Report) {
        let outcome = match ended.restore {
            Restore::StillOn(_) => WriteOutcome::Confirmed,
            _ => WriteOutcome::Unconfirmed,
        };
        report.write = Some(power_write(outcome));
    }

    fn curves(&mut self, plan: FanPlan, restore_previous: bool, report: &mut Report) {
        let outcome = self.follow(plan, restore_previous, report);
        report.write = outcome.map(|outcome| LastWrite {
            setting: Setting::Curves,
            outcome,
        });
    }

    /// `None` once the curves are on their way: the first step says how the
    /// write went.
    fn follow(
        &mut self,
        plan: FanPlan,
        restore_previous: bool,
        report: &mut Report,
    ) -> Option<WriteOutcome> {
        if self.permit.is_none() {
            return Some(failed(BackendError::ControlOff));
        }
        // Again: an old app may have started since control was enabled.
        if let Some(refused) = self.held_back() {
            return Some(refused);
        }
        // Again too: a helper that died meanwhile is replaced.
        if let Some(guardian) = &mut self.guardian
            && let Err(problem) = guardian.control_begins()
        {
            return Some(WriteOutcome::NotStarted(problem.to_owned()));
        }
        if let Some(fans) = self.fans.as_mut().filter(|fans| fans.is_running()) {
            if self.leaving {
                return Some(not_now());
            }
            return match fans.replace(plan) {
                Ok(plan) => {
                    report.plan = Some(plan);
                    None
                }
                Err(error) => Some(not_started(error)),
            };
        }
        if let Err(outcome) = self.leave_full_gaming(report) {
            return Some(outcome);
        }
        let permit = self.permit.as_ref()?;
        let settings = LoopSettings {
            interval: LOOP_INTERVAL,
            max_reading_gap: MAX_READING_GAP,
            restore_previous_mode: restore_previous,
        };
        let (events, received) = mpsc::channel();
        let control = Arc::clone(&self.control);
        match FanLoop::start(control, permit, plan, settings, events) {
            Ok(fans) => {
                self.fans = Some(fans);
                self.leaving = false;
                report.events = Some(received);
                report.plan = Some(0);
                None
            }
            Err(StartError::Undone { cause, restore }) => {
                let exit = alien_backend::LoopExit::Requested(StopRequest::User);
                self.ended(LoopReport { exit, restore }, report);
                Some(not_started(*cause))
            }
            Err(error) => Some(not_started(error)),
        }
    }
}

fn power_write(outcome: WriteOutcome) -> LastWrite {
    LastWrite {
        setting: Setting::PowerMode,
        outcome,
    }
}

fn not_now() -> WriteOutcome {
    WriteOutcome::NotStarted(CHANGING.to_owned())
}

fn failed(error: BackendError) -> WriteOutcome {
    WriteOutcome::Failed(Arc::new(error))
}

fn not_started(error: StartError) -> WriteOutcome {
    match error {
        StartError::Backend(error) => failed(error),
        other => WriteOutcome::NotStarted(other.to_string()),
    }
}

/// The code of a mode the app can go back to.
fn normal(mode: PowerMode) -> Option<u8> {
    let usable = mode.raw != PowerMode::MANUAL_RAW && mode.raw != PowerMode::G_MODE_RAW;
    usable.then_some(mode.raw)
}

#[cfg(test)]
mod tests {
    use alien_backend::ThermalWriter;

    use super::*;
    use crate::service::options::Tools;

    /// Otherwise every start on hardware is refused. Nothing is run.
    #[test]
    fn the_reading_gap_fits_the_real_backend() {
        let tools = Tools {
            fan: "C:\\none\\alienfan-cli.exe".into(),
            lights: "C:\\none\\alienrgb-cli.exe".into(),
        };

        let longest_read = crate::backend::hardware(tools).max_read_time();

        assert!(LOOP_INTERVAL + longest_read < MAX_READING_GAP);
    }
}
