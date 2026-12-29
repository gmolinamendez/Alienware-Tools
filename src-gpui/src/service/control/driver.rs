//! Carries out control requests off the UI thread, one at a time, and keeps
//! [`Control`](super::Control) up to date from the results and the fan loop.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use alien_backend::{
    BackendError, CoolingControl, DisableError, LoopEvent, LoopExit, LoopReport, Restore,
    ThermalWriter,
};
use alien_core::{CurveData, Machine, SavedCurve};
use gpui_kit::{AppContext as _, Context, Task};

mod boost;

use super::session::{Disabled, Operation, Report, Session, Tuning};
use super::{LastWrite, Setting, WriteOutcome, plan};
use crate::service::Service;
use crate::service::helper::Guardian;
use crate::service::processes::Processes;
use crate::service::timing;

/// How often what a running loop reports is taken in.
const LOOP_REPORTS_EVERY: Duration = Duration::from_millis(200);

const NOT_AVAILABLE: &str = "Cooling control is not available.";
const OTHER_COPY: &str = "Another copy of the app may be running, so control stays off.";
pub(super) const NOT_MONITORING: &str = "Turn monitoring on first.";
const STILL_LOADING: &str = "The settings are still loading.";
const OVERCLOCKING_OFF: &str = "Overclocking controls are off in Settings";

#[derive(Default)]
pub(in crate::service) struct Driver {
    session: Option<Arc<Mutex<Session>>>,
    cooling: Option<Arc<CoolingControl>>,
    /// Held while this is known to be the only running copy.
    single_copy: bool,
    queue: VecDeque<(Operation, u64)>,
    running: bool,
    /// How long the UI thread waits for control to end before a sleep.
    sleep_wait: Duration,
    sleeps: Arc<AtomicU64>,
    events: Option<Receiver<LoopEvent>>,
    /// The result of an end that took longer than the UI thread waited.
    late: Option<Receiver<Report>>,
    machine: Option<Machine>,
    /// Which curves' first step has yet to say how their write went.
    curves_pending: Option<u32>,
    /// Whether the curves last asked for run every fan at full, and the same
    /// for those the loop was last given.
    full_asked: bool,
    full_given: bool,
    /// The loop has yet to leave for a power mode.
    mode_pending: bool,
    pump: Option<Task<()>>,
}

impl Driver {
    pub(in crate::service) fn new(
        backend: Option<Arc<dyn ThermalWriter>>,
        processes: Processes,
        guardian: Option<Guardian>,
    ) -> Self {
        let sleeps = Arc::<AtomicU64>::default();
        // A registry read on the real computer: quick enough for the UI thread.
        let machine = backend.as_ref().and_then(|backend| backend.machine());
        let session =
            backend.map(|backend| Session::new(backend, processes, guardian, sleeps.clone()));
        let cooling = session.as_ref().map(Session::cooling);
        Self {
            session: session.map(|session| Arc::new(Mutex::new(session))),
            cooling,
            sleeps,
            sleep_wait: timing::SLEEP_WAIT,
            machine,
            ..Self::default()
        }
    }

    pub(in crate::service) fn drop_queued_full_gaming(&mut self) {
        self.queue
            .retain(|(operation, _)| !matches!(operation, Operation::FullGaming));
    }

    pub(in crate::service) fn forget_pending_curves(&mut self) {
        self.curves_pending = None;
    }

    /// Whether there is anything to write with.
    pub(in crate::service) fn available(&self) -> bool {
        self.session.is_some()
    }

    /// Only the service's own control writes the boost mode.
    pub(in crate::service) fn cooling(&self) -> Option<&Arc<CoolingControl>> {
        self.cooling.as_ref()
    }

    /// What the saved power modes are kept for, if it can be told.
    pub(super) fn machine(&self) -> Option<&Machine> {
        self.machine.as_ref()
    }
}

fn all_at_full(curves: &[SavedCurve]) -> bool {
    let full = |curve: &SavedCurve| {
        matches!(&curve.curve, CurveData::Usable(curve)
            if curve.points().iter().all(|point| point.boost == 100))
    };
    curves.iter().all(full)
}

fn locked(session: &Mutex<Session>) -> MutexGuard<'_, Session> {
    // A panic inside leaves the guarded types in charge of what is safe.
    session.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Service {
    pub(in crate::service) fn set_single_copy(&mut self) {
        self.driver.single_copy = true;
    }

    /// Whether this is known to be the only running copy. Without that nothing
    /// is written, to fans or lights.
    pub(in crate::service) fn is_single_copy(&self) -> bool {
        self.driver.single_copy
    }

    /// Why control cannot be turned on now. `None` once it is on, so that the
    /// way back is never locked.
    pub fn turn_on_blocked(&self) -> Option<&'static str> {
        let monitoring = self.config.config().settings.monitoring.enabled;
        (self.control.phase() == super::Phase::Off && !monitoring).then_some(NOT_MONITORING)
    }

    /// Why this run of the app can never turn control on, whatever is pressed.
    pub fn cannot_turn_on(&self) -> Option<&'static str> {
        if self.control.phase() != super::Phase::Off {
            None
        } else if self.driver.session.is_none() {
            Some(NOT_AVAILABLE)
        } else {
            (!self.driver.single_copy).then_some(OTHER_COPY)
        }
    }

    pub(in crate::service) fn enable_control(&mut self, cx: &mut Context<Self>) {
        let settings = &self.config.config().settings;
        let problem = if let Some(never) = self.cannot_turn_on() {
            Some(never)
        } else if self.config.loading() {
            // The saved power modes are not there yet.
            Some(STILL_LOADING)
        } else if !settings.monitoring.enabled {
            Some(NOT_MONITORING)
        } else {
            None
        };
        self.control.start_problem = problem.map(str::to_owned);
        if problem.is_none() {
            let overclocking = settings.cooling.overclocking_controls;
            let remembered = self.config.config().remembered_modes.clone();
            let enable = Operation::Enable {
                overclocking,
                remembered,
            };
            self.push(enable, cx);
        }
        cx.notify();
    }

    pub(in crate::service) fn apply_curves(
        &mut self,
        curves: &[SavedCurve],
        cx: &mut Context<Self>,
    ) {
        match plan::plan(curves, self.telemetry.snapshot()) {
            Ok(plan) => {
                self.driver.full_asked = all_at_full(curves);
                self.push(Operation::Curves(plan), cx);
            }
            Err(refusal) => {
                self.control.last_write = Some(curves_write(WriteOutcome::CurvesRefused(refusal)))
            }
        }
        cx.notify();
    }

    /// The setting is checked as it is now, not as control was enabled with.
    pub(in crate::service) fn apply_tuning(&mut self, tuning: Tuning, cx: &mut Context<Self>) {
        if self.config.config().settings.cooling.overclocking_controls {
            self.push(Operation::Tune(tuning), cx);
            return;
        }
        let setting = match tuning {
            Tuning::Tcc(_) => Setting::Tcc,
            Tuning::Xmp(_) => Setting::Xmp,
        };
        self.control.wrote(LastWrite {
            setting,
            outcome: WriteOutcome::NotStarted(OVERCLOCKING_OFF.to_owned()),
        });
        cx.notify();
    }

    /// Disabling drops whatever is still waiting, so that it wins.
    pub(in crate::service) fn push(&mut self, operation: Operation, cx: &mut Context<Self>) {
        // Control going off takes the light confirmation along, whatever turned
        // it off.
        if matches!(operation, Operation::Disable) {
            self.drop_light_writes(cx);
        }
        if self.driver.session.is_none() {
            return;
        }
        if matches!(operation, Operation::Disable) {
            self.driver.queue.clear();
        }
        let asked = self.driver.sleeps.load(Ordering::SeqCst);
        self.driver.queue.push_back((operation, asked));
        self.run_next(cx);
    }

    fn run_next(&mut self, cx: &mut Context<Self>) {
        if self.driver.running {
            return;
        }
        let Some(session) = self.driver.session.clone() else {
            return;
        };
        let Some((operation, asked)) = self.driver.queue.pop_front() else {
            return;
        };
        self.driver.running = true;
        self.control.in_flight = true;
        self.control.busy_with(&operation);
        let settings = &self.config.config().settings.cooling;
        let restore_previous = settings.restore_previous_power_mode;
        let done =
            cx.background_spawn(
                async move { locked(&session).run(operation, asked, restore_previous) },
            );
        cx.spawn(async move |service, cx| {
            let report = done.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| {
                service.driver.running = false;
                service.control.in_flight = false;
                // First, so that it cannot overwrite what came after it.
                service.take_late(cx);
                // Overtaken by a sleep, whose own report stands.
                if asked == service.driver.sleeps.load(Ordering::SeqCst) {
                    service.take_in(report, cx);
                } else {
                    service.control.settle();
                    service.advance_profile(cx);
                }
                service.run_next(cx);
                service.continue_closing(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn take_in(&mut self, report: Report, cx: &mut Context<Self>) {
        let control = &mut self.control;
        control.expect_mode(&report);
        control.enabled = report.enabled;
        control.guarded = report.guarded;
        control.curves_running = report.curves_running;
        let restored = report.disabled.is_some();
        let boost_changed = report.boost_changed;
        // The session can end control on its own, without a request.
        if restored {
            self.drop_light_writes(cx);
        }
        let control = &mut self.control;
        if report.start_problem.is_some() {
            control.start_problem = report.start_problem;
        }
        if let Some(disabled) = report.disabled {
            control.disabled(disabled);
        }
        if report.normal_mode.is_some() {
            control.stuck = None;
        }
        control.old_app_running |= report.old_app_running;
        // Before control was on, the session knows less than `expect_codes`.
        let seeded = report.modes.filter(|modes| modes.seeded);
        let remembered = seeded.and_then(|modes| {
            control.mode_codes = modes.codes;
            control.return_mode = modes.return_mode;
            control.modes_seeded = modes.seeded;
            modes.remembered
        });
        // A new loop, or new curves for the running one.
        if report.plan.is_some() || !report.curves_running {
            control.full_fans = None;
        }
        if report.plan.is_some() {
            self.driver.curves_pending = report.plan;
            self.driver.full_given = self.driver.full_asked;
        }
        if report.leaving {
            self.driver.mode_pending = true;
            control.last_write = None;
        }
        if let Some(write) = report.write {
            // Another setting says nothing about a mode still on its way.
            if matches!(write.setting, Setting::PowerMode | Setting::Curves) {
                self.driver.mode_pending = false;
            }
            if let WriteOutcome::Failed(error) = &write.outcome
                && let BackendError::TccOutOfRange { min, max } = **error
            {
                control.tcc_range = Some((min, max));
            }
            control.wrote(write);
        }
        match report.boost_left {
            // Put back: nothing to announce, only an earlier failure to drop.
            Some(write) if matches!(write.outcome, WriteOutcome::Confirmed) => {
                control.forget_boost_failure();
            }
            Some(write) => control.wrote(write),
            None => {}
        }
        if report.full_gaming.is_some() {
            control.full_gaming = report.full_gaming;
        }
        if report.curves_running || !report.enabled {
            // A loop holds the state, so the question waits; off has none.
            control.g_mode_problem.take_if(|_| !report.enabled);
        } else {
            control.g_mode_problem = report.g_mode_problem;
        }
        if let Some(events) = report.events {
            self.driver.events = Some(events);
            self.watch_loop(cx);
        }
        if !report.curves_running {
            self.driver.events = None;
            self.driver.curves_pending = None;
            self.driver.mode_pending = false;
        }
        self.give_up_on_the_mode();
        self.control.settle();
        self.remember_modes(remembered, cx);
        // Turning control off puts the old values back.
        if restored || boost_changed {
            self.reread_cpu_boost(cx);
        }
        self.advance_profile(cx);
    }

    fn watch_loop(&mut self, cx: &mut Context<Self>) {
        self.driver.pump = Some(cx.spawn(async move |service, cx| {
            loop {
                cx.background_executor().timer(LOOP_REPORTS_EVERY).await;
                let more = service.update(cx, |service, cx| service.take_reports(cx));
                if !more.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    /// Whether there may be more to come.
    fn take_reports(&mut self, cx: &mut Context<Self>) -> bool {
        let events: Vec<LoopEvent> = self
            .driver
            .events
            .as_ref()
            .map(|events| events.try_iter().collect())
            .unwrap_or_default();
        let changed = !events.is_empty();
        for event in events {
            self.take_event(event, cx);
        }
        self.take_late(cx);
        if changed {
            cx.notify();
        }
        self.driver.events.is_some() || self.driver.late.is_some()
    }

    fn take_late(&mut self, cx: &mut Context<Self>) {
        let Some(late) = self.driver.late.as_ref() else {
            return;
        };
        match late.try_recv() {
            Ok(report) => {
                self.driver.late = None;
                self.control.ending = false;
                self.take_in(report, cx);
            }
            Err(TryRecvError::Disconnected) => self.ending_lost(),
            Err(TryRecvError::Empty) => return,
        }
        self.advance_profile(cx);
        cx.notify();
    }

    /// The thread ending control died without a report: nothing says the fans
    /// were given back, so this counts as stuck and offers another try.
    fn ending_lost(&mut self) {
        self.driver.late = None;
        self.control.ending = false;
        self.control.enabled = false;
        self.control.disabled(Err(DisableError::StillInManualMode {
            fans_at_full: false,
        }));
        self.give_up_on_the_mode();
        self.control.settle();
    }

    fn take_event(&mut self, event: LoopEvent, cx: &mut Context<Self>) {
        match event {
            LoopEvent::Tick {
                reading,
                wrote,
                plan,
            } => {
                let asked = self.driver.curves_pending;
                if asked.is_some_and(|asked| plan >= asked) && reading.is_some() {
                    self.driver.curves_pending = None;
                    let outcome = match wrote {
                        Some(false) => WriteOutcome::Unconfirmed,
                        _ => WriteOutcome::Confirmed,
                    };
                    let confirmed = matches!(outcome, WriteOutcome::Confirmed);
                    self.control.full_fans = confirmed.then_some(self.driver.full_given);
                    self.control.last_write = Some(curves_write(outcome));
                }
                self.telemetry.accept_step(reading);
            }
            LoopEvent::StuckInManualMode(restore) => {
                self.drop_light_writes(cx);
                if let Restore::Disabled(result) | Restore::DisabledAfterPanic(result) = restore {
                    self.control.disabled(result);
                } else {
                    self.control.stuck = Some(None);
                }
                self.give_up_on_the_mode();
                self.control.settle();
            }
            LoopEvent::Ended(report) => self.loop_ended(report, cx),
        }
        self.advance_profile(cx);
    }

    fn loop_ended(&mut self, report: LoopReport, cx: &mut Context<Self>) {
        self.control.curves_running = false;
        self.control.full_fans = None;
        self.control.old_app_running = false;
        self.driver.events = None;
        self.driver.curves_pending = None;
        if let Restore::Disabled(result) | Restore::DisabledAfterPanic(result) = report.restore {
            self.drop_light_writes(cx);
            self.control.enabled = false;
            self.control.disabled(result);
            if !matches!(report.exit, LoopExit::Requested(_) | LoopExit::PowerMode(_)) {
                self.control.curves_stopped = Some(report.exit);
            }
        }
        self.push(Operation::Reap, cx);
        self.control.settle();
    }

    /// A change of power mode that left the machine stuck is not confirmed.
    fn give_up_on_the_mode(&mut self) {
        if self.control.stuck.is_some() && std::mem::take(&mut self.driver.mode_pending) {
            self.control.last_write = Some(LastWrite {
                setting: Setting::PowerMode,
                outcome: WriteOutcome::Unconfirmed,
            });
        }
    }

    /// The computer is about to sleep.
    pub(in crate::service) fn sleep(&mut self, cx: &mut Context<Self>) {
        self.end_now(self.driver.sleep_wait, cx);
    }

    /// Ends control now, for sleep and quit. This is the one place where the
    /// UI thread waits, and for no longer than `wait`.
    pub(in crate::service) fn end_now(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.drop_light_writes(cx);
        self.driver.sleeps.fetch_add(1, Ordering::SeqCst);
        self.driver.queue.clear();
        let Some(session) = self.driver.session.clone() else {
            return;
        };
        if !self.control.enabled && !self.driver.running {
            return;
        }
        // Now, while a loop or its start may hold the session or the tool.
        if let Some(cooling) = &self.driver.cooling {
            cooling.sleep_is_coming();
        }
        let asked = self.driver.sleeps.load(Ordering::SeqCst);
        let restore = self
            .config
            .config()
            .settings
            .cooling
            .restore_previous_power_mode;
        // Shown from now on, also if the end outlasts the wait.
        self.control.ending = true;
        self.control.settle();
        let (done, received) = mpsc::channel();
        thread::spawn(move || {
            // Sent before the lock is freed, so that whatever runs next finds
            // it here.
            let mut session = locked(&session);
            let report = session.run(Operation::EndForSleep, asked, restore);
            // Fails only if the app is gone.
            let _ = done.send(report);
        });
        match received.recv_timeout(wait) {
            Ok(report) => {
                self.control.ending = false;
                self.take_in(report, cx);
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.ending_lost();
                self.advance_profile(cx);
            }
            Err(RecvTimeoutError::Timeout) => {
                self.driver.late = Some(received);
                self.watch_loop(cx);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
impl Service {
    pub(in crate::service) fn set_sleep_wait(&mut self, wait: Duration) {
        self.driver.sleep_wait = wait;
    }

    /// Ends control as a sleep would, with a thread that dies unheard.
    pub(in crate::service) fn lose_the_ending(&mut self, cx: &mut Context<Self>) {
        let (_, received) = mpsc::channel();
        self.control.ending = true;
        self.control.settle();
        self.driver.late = Some(received);
        self.watch_loop(cx);
    }

    /// Tells whether the session is free, also from inside a backend call.
    pub(in crate::service) fn session_probe(&self) -> Option<impl Fn() -> bool + Send + use<>> {
        let session = self.driver.session.clone()?;
        Some(move || session.try_lock().is_ok())
    }

    /// Holds the session, as a slow vendor tool would, until the returned
    /// sender is dropped.
    pub(in crate::service) fn hold_session(&self) -> Option<mpsc::Sender<()>> {
        let session = self.driver.session.clone()?;
        let (release, released) = mpsc::channel();
        let (held, holding) = mpsc::channel();
        thread::spawn(move || {
            let _session = locked(&session);
            let _ = held.send(());
            let _ = released.recv();
        });
        let _ = holding.recv();
        Some(release)
    }
}

fn curves_write(outcome: WriteOutcome) -> LastWrite {
    LastWrite {
        setting: Setting::Curves,
        outcome,
    }
}

impl super::Control {
    fn busy_with(&mut self, operation: &Operation) {
        self.phase = match operation {
            Operation::Enable { .. } => super::Phase::Starting,
            Operation::Disable | Operation::EndForSleep => super::Phase::Stopping,
            _ => return,
        };
    }

    /// A success from before says nothing about a computer control has left.
    /// A failure stays, also when it is what ended control.
    fn disabled(&mut self, result: Disabled) {
        // The boost mode is put back too. The guarded values stay as set.
        for write in [&mut self.last_write, &mut self.boost_write] {
            write.take_if(|write| matches!(write.outcome, WriteOutcome::Confirmed));
        }
        // Turning control off put the boost mode back.
        if result.is_ok() {
            self.forget_boost_failure();
        }
        self.stuck = match &result {
            Err(alien_backend::DisableError::StillInManualMode { fans_at_full }) => {
                Some(Some(*fans_at_full))
            }
            _ => None,
        };
        self.disable_result = Some(result);
    }

    /// The phase once nothing is on its way. Stuck outranks everything.
    fn settle(&mut self) {
        self.phase = match self.stuck {
            Some(fans_at_full) => super::Phase::StuckInManual { fans_at_full },
            None if self.ending => super::Phase::Stopping,
            None if self.enabled => super::Phase::On,
            None => super::Phase::Off,
        };
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod disable_tests {
    use super::super::Control;
    use super::*;

    fn after_disable(outcome: WriteOutcome) -> bool {
        let mut control = Control {
            last_write: Some(curves_write(outcome)),
            ..Control::default()
        };
        control.disabled(Ok(Default::default()));
        control.last_write.is_some()
    }

    #[test]
    fn ending_control_forgets_a_success_and_keeps_a_failure() {
        assert!(!after_disable(WriteOutcome::Confirmed));
        assert!(after_disable(WriteOutcome::Unconfirmed));
        assert!(after_disable(WriteOutcome::NotStarted("no".into())));
    }
}
