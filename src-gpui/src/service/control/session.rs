//! The blocking side of cooling control: what each request does to the
//! computer. It runs off the UI thread, one operation at a time, and knows
//! nothing of GPUI.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};

use alien_backend::{
    BackendError, CoolingControl, CoolingPermit, DisableError, DisableReport, FanLoop, FanPlan,
    LoopEvent, LoopReport, LoopSettings, Restore, StartError, StopRequest, ThermalWriter,
};
use alien_core::{PowerMode, Readback};

use super::{LastWrite, Setting, WriteOutcome, other_apps};
use crate::service::processes::Processes;
use crate::service::timing::{LOOP_INTERVAL, MAX_READING_GAP};

pub(super) type Disabled = Result<DisableReport, DisableError>;

#[derive(Debug)]
pub(in crate::service) enum Operation {
    Enable {
        overclocking: bool,
    },
    Disable,
    /// Disable before the computer sleeps or the app quits.
    EndForSleep,
    PowerMode(usize),
    Curves(FanPlan),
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
    pub(super) enabled: bool,
    pub(super) curves_running: bool,
    /// An old app was running when the ended loop was let go of.
    pub(super) old_app_running: bool,
}

pub(super) struct Session {
    control: Arc<CoolingControl>,
    backend: Arc<dyn ThermalWriter>,
    permit: Option<CoolingPermit>,
    fans: Option<FanLoop>,
    processes: Processes,
    /// Raised each time the computer is about to sleep.
    sleeps: Arc<AtomicU64>,
}

impl Session {
    pub(super) fn new(
        backend: Arc<dyn ThermalWriter>,
        processes: Processes,
        sleeps: Arc<AtomicU64>,
    ) -> Self {
        Self {
            control: Arc::new(CoolingControl::new(backend.clone())),
            backend,
            permit: None,
            fans: None,
            processes,
            sleeps,
        }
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
        let stale = asked != self.sleeps.load(Ordering::SeqCst);
        let mut report = Report::default();
        match operation {
            Operation::Disable => self.disable(StopRequest::User, restore_previous, &mut report),
            Operation::EndForSleep => {
                self.disable(StopRequest::Sleep, restore_previous, &mut report);
            }
            Operation::Reap => self.reap(&mut report),
            _ if stale => {}
            Operation::Enable { overclocking } => self.enable(overclocking, &mut report),
            Operation::PowerMode(index) => self.power_mode(index, &mut report),
            Operation::Curves(plan) => self.curves(plan, restore_previous, &mut report),
        }
        report.enabled = self.permit.is_some();
        report.curves_running = self.fans.as_ref().is_some_and(FanLoop::is_running);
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
        match self.control.enable(overclocking) {
            // Nothing sends TCC or XMP yet, so the confirmer is not kept.
            Ok((permit, _)) => self.permit = Some(permit),
            Err(error) => report.start_problem = Some(error.to_string()),
        }
    }

    /// Also the retry after a failed disable, when there is no permit.
    fn disable(&mut self, request: StopRequest, restore_previous: bool, report: &mut Report) {
        self.permit = None;
        let stopped = self.fans.take().map(|fans| fans.stop(request).restore);
        report.disabled = Some(match stopped {
            Some(Restore::Disabled(result) | Restore::DisabledAfterPanic(result)) => result,
            _ => self.control.disable(restore_previous),
        });
    }

    fn reap(&mut self, report: &mut Report) {
        let Some(fans) = self.fans.take_if(|fans| !fans.is_running()) else {
            return;
        };
        self.ended(fans.stop(StopRequest::User), report);
        report.old_app_running = other_apps::old_fan_app_runs(&(self.processes)());
    }

    fn ended(&mut self, ended: LoopReport, report: &mut Report) {
        if let Restore::Disabled(result) | Restore::DisabledAfterPanic(result) = ended.restore {
            self.permit = None;
            report.disabled = Some(result);
        }
    }

    fn power_mode(&mut self, index: usize, report: &mut Report) {
        let outcome = match self.fans.take_if(|fans| fans.is_running()) {
            Some(fans) => self.leave_curves(fans, index, report),
            None => self.set_power_mode(index, report),
        };
        report.write = Some(LastWrite {
            setting: Setting::PowerMode,
            outcome,
        });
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

    fn leave_curves(&mut self, fans: FanLoop, index: usize, report: &mut Report) -> WriteOutcome {
        let ended = fans.leave_for_power_mode(index);
        let stayed_on = ended.restore == Restore::StillOn;
        self.ended(ended, report);
        if !stayed_on {
            return WriteOutcome::Unconfirmed;
        }
        let mode = self.backend.thermal_snapshot().ok();
        report.normal_mode = mode.and_then(|read| read.power_mode).and_then(normal);
        WriteOutcome::Confirmed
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
        let Some(permit) = &self.permit else {
            return Some(failed(BackendError::ControlOff));
        };
        if let Some(fans) = self.fans.as_ref().filter(|fans| fans.is_running()) {
            return fans.replace(plan).err().map(not_started);
        }
        // Again: an old app may have started since control was enabled.
        if let Some(refusal) = other_apps::refusal(&(self.processes)()) {
            return Some(WriteOutcome::NotStarted(refusal.to_owned()));
        }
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
                report.events = Some(received);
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
