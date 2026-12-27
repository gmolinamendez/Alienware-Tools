//! The thread around [`LoopState`], and every way it ends.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use alien_core::{PowerMode, Readback};

use super::ending::{Claim, disable_session, finish_disable, retry_disable};
use super::step::{Decision, LoopState};
use super::{FanPlan, LoopExit};
use crate::BackendError;
use crate::control::{CoolingControl, CoolingPermit, DisableError, DisableReport};

/// Tries after a stop was asked for, so that closing cannot hang.
const CLOSING_TRIES: u8 = 3;
const CLOSING_PAUSE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy)]
pub struct LoopSettings {
    /// The pause after one step ends and before the next starts.
    pub interval: Duration,
    /// The longest time without a good reading before manual mode is left.
    /// It must exceed the interval plus the backend's longest read.
    pub max_reading_gap: Duration,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restore {
    /// The loop disabled control.
    Disabled(Result<DisableReport, DisableError>),
    /// Someone else had already disabled it.
    AlreadyDisabled,
    /// Leaving manual mode panicked, and this is how the second try went.
    DisabledAfterPanic(Result<DisableReport, DisableError>),
    /// Both tries panicked. Call [`CoolingControl::disable`].
    Panicked,
}

/// Sent as it happens, so that the app does not have to poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoopEvent {
    /// Leaving manual mode has not worked, and the fans may be low. The loop
    /// keeps trying until it works or it is told to stop.
    StuckInManualMode(Restore),
    /// The loop has let go of the session.
    Ended(LoopReport),
}

#[derive(Debug, Clone, PartialEq, Eq)]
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
    #[error("the reading limit is too short for the interval and the longest read")]
    ReadingGapTooShort,
    #[error("a fan loop is already running")]
    AlreadyRunning,
    #[error("manual mode was not confirmed")]
    ManualNotConfirmed,
    #[error("entering manual mode panicked")]
    Panicked,
    #[error("the fan loop thread could not start")]
    Thread(#[source] std::io::Error),
    /// The start failed with the machine in manual mode, so control was
    /// disabled. `restore` says how that went.
    #[error("{cause}")]
    Undone {
        cause: Box<StartError>,
        restore: Restore,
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
        events: Sender<LoopEvent>,
    ) -> Result<Self, StartError> {
        if settings.interval.is_zero() {
            return Err(StartError::ZeroInterval);
        }
        let longest_wait = settings
            .interval
            .saturating_add(control.backend.max_read_time());
        if longest_wait >= settings.max_reading_gap {
            return Err(StartError::ReadingGapTooShort);
        }
        let session = permit.session;
        // Held here too, so that a failed start is undone before it is freed.
        let claim = Claim::take(&control, permit, &plan)?;
        let engine = Engine {
            _claim: Arc::clone(&claim),
            control: Arc::clone(&control),
            permit: CoolingPermit { session },
            plan,
            state: LoopState::new(settings.max_reading_gap),
            last_reading: Instant::now(),
            restore_previous_mode: settings.restore_previous_mode,
        };
        let entered = catch_unwind(AssertUnwindSafe(|| enter_manual_mode(&control, permit)));
        let entered = entered.unwrap_or(Err(StartError::Panicked));
        let started = entered.and_then(|()| {
            let (stop, stopped) = mpsc::channel();
            let thread = thread::Builder::new()
                .name("fan-loop".to_owned())
                .spawn(move || {
                    let mut engine = engine;
                    engine.last_reading = Instant::now();
                    engine.run(settings.interval, &stopped, &events)
                })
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
            restore: Restore::Panicked,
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
    // A read that panics leaves the mode unknown, which counts as manual.
    let mode = catch_unwind(AssertUnwindSafe(|| control.settled_power_mode()));
    let mode = mode.ok().flatten().map(|mode| mode.raw);
    if mode.is_some_and(|mode| mode != PowerMode::MANUAL_RAW) {
        return cause;
    }
    match disable_session(control, session, restore_previous_mode, false) {
        Restore::AlreadyDisabled => cause,
        restore => StartError::Undone {
            cause: Box::new(cause),
            restore: finish_disable(control, restore),
        },
    }
}

pub(crate) struct Engine {
    /// Held only so that dropping the engine frees it.
    pub(crate) _claim: Arc<Claim>,
    pub(crate) control: Arc<CoolingControl>,
    pub(crate) permit: CoolingPermit,
    pub(crate) plan: FanPlan,
    pub(crate) state: LoopState,
    pub(crate) last_reading: Instant,
    pub(crate) restore_previous_mode: bool,
}

impl Engine {
    fn run(
        mut self,
        interval: Duration,
        stopped: &Receiver<StopRequest>,
        events: &Sender<LoopEvent>,
    ) -> LoopReport {
        let exit = catch_unwind(AssertUnwindSafe(|| self.follow(interval, stopped)))
            .unwrap_or(LoopExit::Panicked);
        let report = self.finish(exit, interval, stopped, events);
        // Fails only if nobody is listening.
        let _ = events.send(LoopEvent::Ended(report.clone()));
        report
    }

    fn follow(&mut self, interval: Duration, stopped: &Receiver<StopRequest>) -> LoopExit {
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
    }

    /// One read, decision and write. Returns why the loop has to end, if it does.
    pub(crate) fn tick(&mut self) -> Option<LoopExit> {
        if !self.control.is_active(&self.permit) {
            return Some(LoopExit::Revoked);
        }
        let reading = self.control.backend.loop_snapshot().ok();
        let elapsed = self.last_reading.elapsed();
        self.last_reading = Instant::now();
        match self.state.step(&self.plan, reading.as_ref(), elapsed) {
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

    /// Leaves manual mode. Dropping the engine then frees the claim.
    pub(crate) fn finish(
        self,
        exit: LoopExit,
        pause: Duration,
        stopped: &Receiver<StopRequest>,
        events: &Sender<LoopEvent>,
    ) -> LoopReport {
        let mut restore = self.leave_manual_mode(exit);
        // A disable from outside may have failed.
        if restore == Restore::AlreadyDisabled && self.control.has_leftover_changes() {
            restore = retry_disable(&self.control);
        }
        let closing = matches!(exit, LoopExit::Requested(_));
        let restore = self.keep_trying(restore, closing, pause, stopped, events);
        let restore = finish_disable(&self.control, restore);
        LoopReport { exit, restore }
    }

    /// Goes on until the fans are safe. Once a stop has been asked for, or
    /// the handle is gone, only a few more times.
    fn keep_trying(
        &self,
        mut restore: Restore,
        closing: bool,
        pause: Duration,
        stopped: &Receiver<StopRequest>,
        events: &Sender<LoopEvent>,
    ) -> Restore {
        if restore.left_fans_unsafe() {
            let _ = events.send(LoopEvent::StuckInManualMode(restore.clone()));
        }
        let mut tries_left = closing.then_some(CLOSING_TRIES);
        while restore.left_fans_unsafe() && tries_left != Some(0) {
            if let Some(left) = &mut tries_left {
                *left -= 1;
                thread::sleep(pause.min(CLOSING_PAUSE));
            } else if stopped.recv_timeout(pause) != Err(RecvTimeoutError::Timeout) {
                tries_left = Some(CLOSING_TRIES);
                continue;
            }
            restore = retry_disable(&self.control);
        }
        restore
    }

    fn leave_manual_mode(&self, exit: LoopExit) -> Restore {
        // Restoring the previous mode would undo what someone else just chose.
        let chosen_elsewhere = matches!(exit, LoopExit::ModeChanged | LoopExit::GModeOn);
        let restore_previous = self.restore_previous_mode && !chosen_elsewhere;
        // Windows may suspend before a slower stop has written anything.
        let urgent =
            exit == LoopExit::Requested(StopRequest::Sleep) && self.state.saw_manual_mode();
        disable_session(&self.control, self.permit.session, restore_previous, urgent)
    }
}
