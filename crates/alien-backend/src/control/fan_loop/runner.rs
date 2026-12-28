//! The thread around [`LoopState`], and every way it ends.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use alien_core::{PowerMode, Readback, ThermalSnapshot};

use super::ending::{Claim, disable_session, finish_disable};
use super::requests::{Message, next_before};
use super::step::{Decision, LoopState};
use super::{FanPlan, LoopExit};
use crate::BackendError;
use crate::control::{CoolingControl, CoolingPermit, DisableError, DisableReport};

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
    /// Manual mode was left for a chosen power mode, and control is still on.
    /// Holds the mode's code as read back after that write.
    StillOn(u8),
}

/// Sent as it happens, so that the app does not have to poll.
#[derive(Debug, Clone, PartialEq)]
pub enum LoopEvent {
    /// One per step, so that nothing else has to read while the loop does.
    Tick {
        /// `None` if the reading failed.
        reading: Option<ThermalSnapshot>,
        /// Whether the boost written in this step was confirmed. `None` if
        /// nothing was written.
        wrote: Option<bool>,
        /// How many times the curves had been [replaced](FanLoop::replace)
        /// when this step ran.
        plan: u32,
    },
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
    #[error("the fan loop has ended")]
    Ended,
    #[error("the fans are being taken out of manual mode")]
    Leaving,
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

/// How far the loop thread has come.
#[derive(Debug, Default)]
struct Progress {
    /// The curves are no longer followed.
    leaving: AtomicBool,
    /// Raised before [`LoopEvent::Ended`] is sent.
    ended: AtomicBool,
}

/// A running loop. Dropping it stops the loop and waits for manual mode to be
/// left, so drop it before the process exits.
#[derive(Debug)]
pub struct FanLoop {
    messages: Sender<Message>,
    thread: Option<JoinHandle<LoopReport>>,
    progress: Arc<Progress>,
    plans_sent: u32,
    fan_count: usize,
    sensor_count: usize,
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
        let (fan_count, sensor_count) = claim.counts();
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
            let (messages, received) = mpsc::channel();
            let progress = Arc::new(Progress::default());
            let shared = Arc::clone(&progress);
            let thread = thread::Builder::new()
                .name("fan-loop".to_owned())
                .spawn(move || {
                    let mut engine = engine;
                    engine.last_reading = Instant::now();
                    engine.run(settings.interval, &received, &events, &shared)
                })
                .map_err(StartError::Thread)?;
            Ok(Self {
                messages,
                thread: Some(thread),
                progress,
                plans_sent: 0,
                fan_count,
                sensor_count,
            })
        });
        started.map_err(|cause| abandon(&control, session, settings.restore_previous_mode, cause))
    }

    pub fn is_running(&self) -> bool {
        let finished = self.thread.as_ref().is_none_or(JoinHandle::is_finished);
        !finished && !self.progress.ended.load(Ordering::SeqCst)
    }

    /// Follows other curves from the next step on, without leaving manual
    /// mode. What the fans are held at carries over, so they do not dip.
    pub fn replace(&mut self, plan: FanPlan) -> Result<u32, StartError> {
        // A loop on its way out takes no more curves.
        if self.progress.leaving.load(Ordering::SeqCst) {
            return Err(StartError::Leaving);
        }
        if !plan.fits(self.fan_count, self.sensor_count) {
            return Err(StartError::PlanDoesNotFit);
        }
        let sent = self.messages.send(Message::Plan(plan));
        sent.map_err(|_| StartError::Ended)?;
        self.plans_sent = self.plans_sent.saturating_add(1);
        Ok(self.plans_sent)
    }

    /// Asks the loop to leave manual mode for the power state at `index` and
    /// to keep control on. It does not wait: [`LoopEvent::Ended`] reports
    /// [`Restore::StillOn`] once that is done. If the mode cannot be
    /// confirmed, control is disabled as by [`stop`](Self::stop), which can
    /// still be called meanwhile. A loop that is already leaving ignores this.
    pub fn leave_for_power_mode(&self, index: usize) -> Result<(), StartError> {
        let sent = self.messages.send(Message::PowerMode(index));
        sent.map_err(|_| StartError::Ended)
    }

    /// Stops the loop and waits until manual mode is left. If the loop had
    /// already ended, reports why.
    pub fn stop(mut self, request: StopRequest) -> LoopReport {
        self.end(request).unwrap_or(PANICKED)
    }

    fn end(&mut self, request: StopRequest) -> Option<LoopReport> {
        // Fails only if the loop has already ended.
        let _ = self.messages.send(request.into());
        self.thread.take()?.join().ok()
    }
}

impl Drop for FanLoop {
    fn drop(&mut self) {
        self.end(StopRequest::User);
    }
}

const PANICKED: LoopReport = LoopReport {
    exit: LoopExit::Panicked,
    restore: Restore::Panicked,
};

fn enter_manual_mode(control: &CoolingControl, permit: &CoolingPermit) -> Result<(), StartError> {
    match control.set_manual_mode(permit)? {
        Readback::Confirmed(_) => Ok(()),
        // Sent, and left unread for a sleep: the loop starts and leaves.
        _ if control.hurried() => Ok(()),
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
        // Manual mode is not on, whatever the start tried.
        control.release(&mut control.state());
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
        received: &Receiver<Message>,
        events: &Sender<LoopEvent>,
        progress: &Progress,
    ) -> LoopReport {
        let exit = catch_unwind(AssertUnwindSafe(|| self.follow(interval, received, events)))
            .unwrap_or(LoopExit::Panicked);
        progress.leaving.store(true, Ordering::SeqCst);
        let report = self.finish(exit, interval, received, events);
        progress.ended.store(true, Ordering::SeqCst);
        // Fails only if nobody is listening.
        let _ = events.send(LoopEvent::Ended(report.clone()));
        report
    }

    fn follow(
        &mut self,
        interval: Duration,
        received: &Receiver<Message>,
        events: &Sender<LoopEvent>,
    ) -> LoopExit {
        loop {
            let (exit, tick) = self.step_once();
            if let Some(tick) = tick {
                // Fails only if nobody is listening.
                let _ = events.send(tick);
            }
            if let Some(exit) = exit {
                return exit;
            }
            let due = Instant::now() + interval;
            while let Some(message) = next_before(received, due) {
                match message {
                    Message::Stop(request) => return LoopExit::Requested(request),
                    Message::PowerMode(index) => return LoopExit::PowerMode(index),
                    Message::Plan(plan) => {
                        self.plan = plan;
                        self.state.plan_taken();
                    }
                }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn tick(&mut self) -> Option<LoopExit> {
        self.step_once().0
    }

    /// One read, decision and write. Returns why the loop has to end, if it
    /// does, and what to report.
    fn step_once(&mut self) -> (Option<LoopExit>, Option<LoopEvent>) {
        let asleep = Some(LoopExit::Requested(StopRequest::Sleep));
        if !self.control.is_active(&self.permit) {
            return (Some(LoopExit::Revoked), None);
        }
        self.control.beat();
        if self.control.hurried() {
            return (asleep, None);
        }
        let hurried = || self.control.hurried();
        let reading = self.control.backend.loop_snapshot_unless(&hurried).ok();
        if self.control.hurried() {
            return (asleep, None);
        }
        let elapsed = self.last_reading.elapsed();
        self.last_reading = Instant::now();
        let mut wrote = None;
        let exit = match self.state.step(&self.plan, reading.as_ref(), elapsed) {
            Decision::Keep => None,
            Decision::Leave(exit) => Some(exit),
            Decision::Write(boosts) => match self.control.set_fan_boost(&self.permit, &boosts) {
                // Not sent or not read back, so there is nothing to judge.
                _ if self.control.hurried() => return (asleep, None),
                Err(BackendError::ControlOff) => Some(LoopExit::Revoked),
                result => {
                    let confirmed = matches!(result, Ok(Readback::Confirmed(_)));
                    wrote = Some(confirmed);
                    self.state.record_write(confirmed)
                }
            },
        };
        let plan = self.state.plans_taken();
        let tick = LoopEvent::Tick {
            reading,
            wrote,
            plan,
        };
        (exit, Some(tick))
    }
}
