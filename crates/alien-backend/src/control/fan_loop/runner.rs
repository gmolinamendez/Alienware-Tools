//! The thread around [`LoopState`], and every way it ends.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use alien_core::{PowerMode, Readback};

use super::step::{Decision, LoopState};
use super::{FanPlan, LoopExit};
use crate::BackendError;
use crate::control::{CoolingControl, CoolingPermit, DisableError, DisableReport};

/// Extra tries when leaving manual mode fails.
const RESTORE_RETRIES: usize = 2;

#[derive(Debug, Clone, Copy)]
pub struct LoopSettings {
    /// The pause after one step ends and before the next starts.
    pub interval: Duration,
    /// The user's setting, passed on to [`CoolingControl::disable`].
    pub restore_previous_mode: bool,
}

/// Why the app asks the loop to end. Each one leaves manual mode. To go on
/// afterwards, enable control and start again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopRequest {
    User,
    /// The machine is about to sleep.
    Sleep,
    /// The user pauses cooling control on battery.
    Battery,
}

/// What became of the session when the loop ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Restore {
    /// The loop disabled control.
    Disabled(Result<DisableReport, DisableError>),
    /// Someone else had already disabled it.
    AlreadyDisabled,
    /// Control was enabled again, which restores nothing. `fans_at_full` is
    /// set when the machine was still in manual mode.
    PermitReplaced { fans_at_full: Option<bool> },
    /// Leaving manual mode itself panicked.
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LoopReport {
    pub exit: LoopExit,
    pub restore: Restore,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("the curves do not match this machine's fans and sensors")]
    PlanDoesNotFit,
    #[error("the interval must not be zero")]
    ZeroInterval,
    #[error("a fan loop is already running")]
    AlreadyRunning,
    #[error("manual mode was not confirmed")]
    ManualNotConfirmed,
    #[error("the fan loop thread could not start")]
    Thread(#[source] std::io::Error),
    /// The start failed with the machine in manual mode, so control was
    /// disabled. `restore` says how that went.
    #[error("{cause}")]
    Undone {
        cause: Box<StartError>,
        restore: Result<DisableReport, DisableError>,
    },
    #[error(transparent)]
    Backend(#[from] BackendError),
}

/// A running loop. Dropping it stops the loop and waits for manual mode to be
/// left, so drop it before the process exits.
#[derive(Debug)]
pub struct FanLoop {
    stop: Sender<StopRequest>,
    thread: Option<JoinHandle<LoopReport>>,
}

impl FanLoop {
    /// Enters manual mode and follows the curves until stopped. Call only for
    /// an explicit user action. It blocks, so call it off the UI thread.
    pub fn start(
        control: Arc<CoolingControl>,
        permit: &CoolingPermit,
        plan: FanPlan,
        settings: LoopSettings,
    ) -> Result<Self, StartError> {
        if settings.interval.is_zero() {
            return Err(StartError::ZeroInterval);
        }
        let session = permit.session;
        claim(&control, permit, &plan)?;
        let engine = Engine {
            control: Arc::clone(&control),
            permit: CoolingPermit { session },
            plan,
            state: LoopState::default(),
            restore_previous_mode: settings.restore_previous_mode,
        };
        let started = enter_manual_mode(&control, permit).and_then(|()| {
            let (stop, stopped) = mpsc::channel();
            let thread = thread::Builder::new()
                .name("fan-loop".to_owned())
                .spawn(move || engine.run(settings.interval, &stopped))
                .map_err(StartError::Thread)?;
            Ok(Self {
                stop,
                thread: Some(thread),
            })
        });
        started.map_err(|cause| abandon(&control, session, settings.restore_previous_mode, cause))
    }

    pub fn is_running(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
    }

    /// Stops the loop and waits until manual mode is left. If the loop had
    /// already ended, reports why.
    pub fn stop(mut self, request: StopRequest) -> LoopReport {
        self.end(request).unwrap_or(LoopReport {
            exit: LoopExit::Panicked,
            restore: Restore::Unknown,
        })
    }

    fn end(&mut self, request: StopRequest) -> Option<LoopReport> {
        // Fails only if the loop has already ended.
        let _ = self.stop.send(request);
        self.thread.take()?.join().ok()
    }
}

impl Drop for FanLoop {
    fn drop(&mut self) {
        self.end(StopRequest::User);
    }
}

/// Checks the plan and takes the one loop a session may have.
fn claim(
    control: &CoolingControl,
    permit: &CoolingPermit,
    plan: &FanPlan,
) -> Result<(), StartError> {
    let mut state = control.state();
    let capabilities = state.changes(permit)?.capabilities;
    if !plan.fits(capabilities.fan_count, capabilities.sensor_count) {
        return Err(StartError::PlanDoesNotFit);
    }
    if state.looping == Some(permit.session) {
        return Err(StartError::AlreadyRunning);
    }
    state.looping = Some(permit.session);
    Ok(())
}

fn enter_manual_mode(control: &CoolingControl, permit: &CoolingPermit) -> Result<(), StartError> {
    match control.set_manual_mode(permit)? {
        Readback::Confirmed(_) => Ok(()),
        _ => Err(StartError::ManualNotConfirmed),
    }
}

/// Undoes a start that failed. A machine that is not in manual mode is left
/// alone, so that the user can correct the cause and try again.
fn abandon(
    control: &CoolingControl,
    session: u64,
    restore_previous_mode: bool,
    cause: StartError,
) -> StartError {
    let mode = control.settled_power_mode().map(|mode| mode.raw);
    let manual = mode.is_none_or(|mode| mode == PowerMode::MANUAL_RAW);
    let restore = manual
        .then(|| disable_session(control, session, restore_previous_mode))
        .flatten();
    release(control, session);
    match restore {
        Some(restore) => StartError::Undone {
            cause: Box::new(cause),
            restore,
        },
        None => cause,
    }
}

/// Disables control if `session` still holds it, trying again if the machine
/// could not be put right.
fn disable_session(
    control: &CoolingControl,
    session: u64,
    restore_previous_mode: bool,
) -> Option<Result<DisableReport, DisableError>> {
    let state = control.revoke_if(Some(session))?;
    let mut result = control.restore(state, restore_previous_mode);
    for _ in 0..RESTORE_RETRIES {
        let failed = matches!(
            result,
            Err(DisableError::StillInManualMode { .. } | DisableError::Incomplete { .. })
        );
        // Another session may have taken over since.
        let Some(state) = failed.then(|| control.revoke_if(None)).flatten() else {
            break;
        };
        result = control.restore(state, restore_previous_mode);
    }
    Some(result)
}

fn release(control: &CoolingControl, session: u64) {
    let mut state = control.state();
    if state.looping == Some(session) {
        state.looping = None;
    }
}

pub(crate) struct Engine {
    pub(crate) control: Arc<CoolingControl>,
    pub(crate) permit: CoolingPermit,
    pub(crate) plan: FanPlan,
    pub(crate) state: LoopState,
    pub(crate) restore_previous_mode: bool,
}

impl Engine {
    fn run(mut self, interval: Duration, stopped: &Receiver<StopRequest>) -> LoopReport {
        let exit = catch_unwind(AssertUnwindSafe(|| {
            loop {
                if let Some(exit) = self.tick() {
                    return exit;
                }
                match stopped.recv_timeout(interval) {
                    Ok(request) => return LoopExit::Requested(request),
                    Err(RecvTimeoutError::Disconnected) => {
                        return LoopExit::Requested(StopRequest::User);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        }));
        self.finish(exit.unwrap_or(LoopExit::Panicked))
    }

    /// One read, decision and write. Returns why the loop has to end, if it does.
    pub(crate) fn tick(&mut self) -> Option<LoopExit> {
        if !self.control.is_active(&self.permit) {
            return Some(LoopExit::Revoked);
        }
        let reading = self.control.backend.settled_snapshot().ok();
        match self.state.step(&self.plan, reading.as_ref()) {
            Decision::Keep => None,
            Decision::Leave(exit) => Some(exit),
            Decision::Write(boosts) => match self.control.set_fan_boost(&self.permit, &boosts) {
                Err(BackendError::ControlOff) => Some(LoopExit::Revoked),
                result => {
                    let confirmed = matches!(result, Ok(Readback::Confirmed(_)));
                    self.state.record_write(confirmed)
                }
            },
        }
    }

    pub(crate) fn finish(self, exit: LoopExit) -> LoopReport {
        let restore = self.leave_manual_mode(exit);
        release(&self.control, self.permit.session);
        LoopReport { exit, restore }
    }

    fn leave_manual_mode(&self, exit: LoopExit) -> Restore {
        // Restoring the previous mode would undo what someone else just chose.
        let chosen_elsewhere = matches!(exit, LoopExit::ModeChanged | LoopExit::GModeOn);
        let restore_previous = self.restore_previous_mode && !chosen_elsewhere;
        match disable_session(&self.control, self.permit.session, restore_previous) {
            Some(result) => Restore::Disabled(result),
            None => self.after_losing_the_session(),
        }
    }

    /// Without a permit the curves are no longer followed. If the session was
    /// replaced, nothing else may be driving the fans.
    fn after_losing_the_session(&self) -> Restore {
        let mut state = self.control.state();
        if state.is_disabled() {
            return Restore::AlreadyDisabled;
        }
        let another_loop = state.looping.is_some_and(|s| s != self.permit.session);
        let mode = self.control.settled_power_mode().map(|mode| mode.raw);
        let manual = mode.is_none_or(|mode| mode == PowerMode::MANUAL_RAW);
        let fans_at_full =
            (manual && !another_loop).then(|| self.control.hold_fans_full(&mut state));
        Restore::PermitReplaced { fans_at_full }
    }
}
