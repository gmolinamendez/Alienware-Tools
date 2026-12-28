//! Leaving manual mode does not work at once. Every wait has a deadline, so
//! that a broken rule fails the test and does not hang it.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use super::*;

const DEADLINE: Duration = Duration::from_secs(20);

/// The first step runs at once and the rest follow quickly.
const QUICK: LoopSettings = LoopSettings {
    interval: Duration::from_millis(1),
    ..SETTINGS
};

fn within<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, RecvTimeoutError> {
    let (done, result) = mpsc::channel();
    thread::spawn(move || done.send(work()));
    result.recv_timeout(DEADLINE)
}

/// The next event that is not a step's reading.
pub(super) fn next(received: &Receiver<LoopEvent>) -> Result<LoopEvent, RecvTimeoutError> {
    loop {
        match received.recv_timeout(DEADLINE)? {
            LoopEvent::Tick { .. } => {}
            event => return Ok(event),
        }
    }
}

fn stuck(received: &Receiver<LoopEvent>) -> Result<Restore, Box<dyn std::error::Error>> {
    match next(received)? {
        LoopEvent::StuckInManualMode(restore) => Ok(restore),
        other => Err(format!("{other:?}").into()),
    }
}

fn ended(received: &Receiver<LoopEvent>) -> Result<LoopReport, Box<dyn std::error::Error>> {
    match next(received)? {
        LoopEvent::Ended(report) => Ok(report),
        other => Err(format!("{other:?}").into()),
    }
}

/// A running loop whose tool has just gone missing.
type Stuck = (Rig, CoolingPermit, FanLoop, Receiver<LoopEvent>);

fn stuck_loop() -> Result<Stuck, Box<dyn std::error::Error>> {
    let (rig, permit) = warm()?;
    let (events, received) = mpsc::channel();
    let control = Arc::clone(&rig.control);
    let running = FanLoop::start(control, &permit, plan()?, QUICK, events)?;
    rig.machine().tool_missing = true;
    stuck(&received)?;
    Ok((rig, permit, running, received))
}

const UNSAFE: Restore = Restore::Disabled(Err(DisableError::StillInManualMode {
    fans_at_full: false,
}));

#[test]
fn keeps_trying_until_the_tool_recovers() -> TestResult {
    let (rig, _, running, received) = stuck_loop()?;
    assert!(running.is_running());
    let refused = rig.control.enable(false);
    assert!(matches!(refused, Err(EnableError::LoopRunning)));

    rig.machine().tool_missing = false;
    let report = ended(&received)?;

    assert!(matches!(report.restore, Restore::Disabled(Ok(_))));
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    within(move || drop(running))?;
    assert!(rig.control.enable(false).is_ok());
    Ok(())
}

#[test]
fn a_stuck_loop_can_still_be_stopped() -> TestResult {
    let (_rig, _, running, received) = stuck_loop()?;

    let report = within(move || running.stop(StopRequest::User))?;

    assert_eq!(report.restore, UNSAFE);
    assert_eq!(ended(&received)?, report);
    Ok(())
}

#[test]
fn dropping_a_stuck_loop_returns_and_still_reports() -> TestResult {
    let (_rig, _, running, received) = stuck_loop()?;

    within(move || drop(running))?;

    assert_eq!(ended(&received)?.restore, UNSAFE);
    Ok(())
}

#[test]
fn a_stop_that_cannot_leave_gives_up_after_pauses() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    rig.machine().tool_missing = true;
    let pause = Duration::from_millis(30);
    // The sender stays, so only the stop itself limits the tries.
    let (_handle, stopped) = mpsc::channel();
    let started = Instant::now();

    let report = within(move || {
        let exit = LoopExit::Requested(StopRequest::User);
        engine.finish(exit, pause, &stopped, &events())
    })?;

    assert_eq!(report.restore, UNSAFE);
    assert!(started.elapsed() >= pause * 3);
    Ok(())
}

#[test]
fn a_stuck_loop_pauses_and_lets_an_outside_disable_work() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    rig.machine().tool_missing = true;
    let (stop, stopped) = mpsc::channel();
    let (events, received) = mpsc::channel();
    let (done, finished) = mpsc::channel();
    let pause = Duration::from_secs(3600);
    thread::spawn(move || done.send(engine.finish(LoopExit::ReadFailed, pause, &stopped, &events)));
    stuck(&received)?;
    let launched = rig.machine().launches.len();
    thread::sleep(Duration::from_millis(100));
    assert_eq!(rig.machine().launches.len(), launched);
    let refused = rig.control.enable(false);
    assert!(matches!(refused, Err(EnableError::LoopRunning)));

    rig.machine().tool_missing = false;
    rig.control.disable(true)?;
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    stop.send(StopRequest::User.into())?;

    let report = finished.recv_timeout(DEADLINE)?;
    assert!(matches!(report.restore, Restore::Disabled(Ok(_))));
    assert!(rig.control.enable(false).is_ok());
    Ok(())
}

#[test]
fn an_outside_disable_that_failed_is_repaired() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    rig.machine().refuses_power = true;
    assert!(rig.control.disable(true).is_err());
    rig.machine().refuses_power = false;

    assert_eq!(engine.tick(), Some(LoopExit::Revoked));
    let report = finish(engine, LoopExit::Revoked);

    assert!(matches!(report.restore, Restore::Disabled(Ok(_))));
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    Ok(())
}

/// Nothing drives the fans after this: the app has to call disable.
#[test]
fn a_failed_start_gives_up_after_limited_tries() -> TestResult {
    let (rig, permit) = warm()?;
    rig.machine().blind_after_unlock = 1;
    rig.machine().refuses_power = true;
    rig.machine().ignores_boost = true;
    let control = Arc::clone(&rig.control);
    let (events, _received) = mpsc::channel();
    let plan = plan()?;

    let refused = within(move || FanLoop::start(control, &permit, plan, QUICK, events))?;

    assert!(matches!(
        refused,
        Err(StartError::Undone { restore, .. }) if restore == UNSAFE
    ));
    // The user's own choice, then three attempts to return to it.
    let tries = rig.writes().iter().filter(|w| *w == "setpower=2").count();
    assert_eq!(tries, 4);
    rig.machine().refuses_power = false;
    rig.machine().ignores_boost = false;
    rig.control.disable(true)?;
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    Ok(())
}
