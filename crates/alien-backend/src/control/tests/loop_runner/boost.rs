//! The CPU boost mode waits until the fan tries are over.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use super::*;
use crate::control::tests::cpu_boost::set;

const DEADLINE: Duration = Duration::from_secs(20);
const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

const QUICK: LoopSettings = LoopSettings {
    interval: Duration::from_millis(1),
    ..SETTINGS
};

/// The next event that is not a step's reading.
fn next(received: &Receiver<LoopEvent>) -> Result<LoopEvent, RecvTimeoutError> {
    loop {
        match received.recv_timeout(DEADLINE)? {
            LoopEvent::Tick { .. } => {}
            event => return Ok(event),
        }
    }
}

/// A loop that changed the boost mode and can no longer leave manual mode.
/// `recovers` says whether the tool comes back before the stop.
fn stuck_then_stopped(recovers: bool) -> Result<(Rig, LoopReport), Box<dyn std::error::Error>> {
    let (rig, permit) = warm()?;
    set(&rig, &permit)?;
    let (events, received) = mpsc::channel();
    let control = Arc::clone(&rig.control);
    let running = FanLoop::start(control, &permit, plan()?, QUICK, events)?;
    // A restore that fails is kept, so an early one would be run again.
    rig.plans().fails = Some("/qh");
    rig.machine().tool_missing = true;
    let first = next(&received)?;
    assert!(matches!(first, LoopEvent::StuckInManualMode(_)));
    rig.plans().runs = 0;
    thread::sleep(Duration::from_millis(100));
    assert_eq!(rig.plans().runs, 0, "powercfg ran between fan tries");

    rig.plans().fails = None;
    let report = if recovers {
        // Between two tries: a tool that comes back in the middle of one can
        // leave manual mode on with the fans at full, which ends the loop too.
        let between = rig.control.state();
        rig.machine().tool_missing = false;
        drop(between);
        match next(&received)? {
            LoopEvent::Ended(report) => report,
            other => return Err(format!("{other:?}").into()),
        }
    } else {
        running.stop(StopRequest::User)
    };
    Ok((rig, report))
}

#[test]
fn is_restored_once_manual_mode_is_left() -> TestResult {
    let (rig, report) = stuck_then_stopped(true)?;

    assert!(
        matches!(report.restore, Restore::Disabled(Ok(_))),
        "{:?}",
        report.restore
    );
    assert_eq!(rig.values(BALANCED), [5, 2]);
    Ok(())
}

#[test]
fn is_restored_when_the_loop_gives_up_on_the_fans() -> TestResult {
    let (rig, report) = stuck_then_stopped(false)?;

    assert!(matches!(
        report.restore,
        Restore::Disabled(Err(DisableError::StillInManualMode { .. }))
    ));
    assert_eq!(rig.values(BALANCED), [5, 2]);
    Ok(())
}

#[test]
fn is_restored_when_a_failed_start_is_undone() -> TestResult {
    let (rig, permit) = warm()?;
    set(&rig, &permit)?;
    rig.machine().blind_after_unlock = 1;

    let refused = FanLoop::start(
        Arc::clone(&rig.control),
        &permit,
        plan()?,
        SETTINGS,
        events(),
    );

    assert!(matches!(refused, Err(StartError::Undone { .. })));
    assert_eq!(rig.values(BALANCED), [5, 2]);
    Ok(())
}
