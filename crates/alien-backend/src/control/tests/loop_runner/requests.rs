//! Changing curves, and going to a power mode, while the loop runs.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use super::*;

const DEADLINE: Duration = Duration::from_secs(20);

const QUICK: LoopSettings = LoopSettings {
    interval: Duration::from_millis(1),
    ..SETTINGS
};

/// Both fans on one sensor: 0 reads 50 degrees and 1 reads 60.
fn both_on(sensor: usize) -> Result<FanPlan, &'static str> {
    let follow = || {
        vec![SensorCurve {
            sensor,
            curve: FanCurve::default(),
        }]
    };
    FanPlan::new(vec![follow(), follow()]).ok_or("plan")
}

type Running = (Rig, CoolingPermit, FanLoop, Receiver<LoopEvent>);

fn running() -> Result<Running, Box<dyn std::error::Error>> {
    let (rig, permit) = warm()?;
    let (events, received) = mpsc::channel();
    let control = Arc::clone(&rig.control);
    let running = FanLoop::start(control, &permit, plan()?, QUICK, events)?;
    Ok((rig, permit, running, received))
}

fn until(true_now: impl Fn() -> bool) -> Result<(), &'static str> {
    let asked = Instant::now();
    while !true_now() {
        if asked.elapsed() > DEADLINE {
            return Err("it did not happen");
        }
        thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

#[test]
fn every_step_reports_its_reading() -> TestResult {
    let (_rig, _, running, received) = running()?;

    let first = received.recv_timeout(DEADLINE)?;

    let LoopEvent::Tick { reading, wrote, .. } = first else {
        return Err("not a step".into());
    };
    assert!(reading.is_some());
    assert_eq!(wrote, Some(true));
    drop(running);
    Ok(())
}

#[test]
fn new_curves_are_followed_without_leaving_manual_mode() -> TestResult {
    let (rig, _, mut running, _received) = running()?;

    running.replace(both_on(1)?)?;

    until(|| state_of(&rig) == (0, [60, 60]))?;
    assert!(running.is_running());
    assert!(!rig.writes().iter().any(|write| write == "setfans=0,0"));
    Ok(())
}

#[test]
fn steps_say_which_curves_they_followed() -> TestResult {
    let (_rig, _, mut running, received) = running()?;
    let next_plan = || loop {
        match received.recv_timeout(DEADLINE) {
            Ok(LoopEvent::Tick { plan, .. }) => return Some(plan),
            Ok(_) => {}
            Err(_) => return None,
        }
    };
    assert_eq!(next_plan(), Some(0));

    let sent = running.replace(both_on(1)?)?;

    assert_eq!(sent, 1);
    until(|| next_plan() == Some(sent))?;
    Ok(())
}

#[test]
fn a_lower_curve_waits_out_the_held_steps() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);

    engine.plan = both_on(0)?;
    assert_eq!(engine.tick(), None);
    assert_eq!(engine.tick(), None);

    assert_eq!(state_of(&rig), (0, [50, 60]));
    assert_eq!(engine.tick(), None);
    assert_eq!(state_of(&rig), (0, [50, 50]));
    Ok(())
}

#[test]
fn curves_for_other_hardware_are_refused_and_change_nothing() -> TestResult {
    let (_rig, _, mut running, _received) = running()?;
    let curve = FanCurve::default();
    let one_fan = FanPlan::new(vec![vec![SensorCurve { sensor: 0, curve }]]).ok_or("plan")?;

    let refused = running.replace(one_fan);

    assert!(matches!(refused, Err(StartError::PlanDoesNotFit)));
    assert!(running.is_running());
    Ok(())
}

#[test]
fn new_curves_do_not_end_the_retries_of_a_stuck_loop() -> TestResult {
    let (rig, _, mut running, received) = running()?;
    rig.machine().tool_missing = true;
    until(|| {
        received
            .try_iter()
            .any(|event| matches!(event, LoopEvent::StuckInManualMode(_)))
    })?;

    let refused = running.replace(both_on(1)?);
    assert!(matches!(refused, Err(StartError::Leaving)));
    thread::sleep(Duration::from_millis(200));

    assert!(running.is_running());
    rig.machine().tool_missing = false;
    until(|| !running.is_running())?;
    Ok(())
}

#[test]
fn a_chosen_power_mode_ends_the_curves_and_keeps_control_on() -> TestResult {
    let (rig, permit, running, received) = running()?;

    running.leave_for_power_mode(1)?;
    let report = ended(&received)?;
    assert!(!running.is_running());

    assert_eq!(report.exit, LoopExit::PowerMode(1));
    assert_eq!(report.restore, Restore::StillOn(0xa0));
    assert_eq!(state_of(&rig), (0xa0, [0, 0]));
    assert!(rig.control.set_manual_mode(&permit).is_ok());
    Ok(())
}

/// How the loop says it ended.
fn ended(received: &Receiver<LoopEvent>) -> Result<LoopReport, Box<dyn std::error::Error>> {
    loop {
        if let LoopEvent::Ended(report) = received.recv_timeout(DEADLINE)? {
            return Ok(report);
        }
    }
}

/// A stop for any reason reaches a loop that cannot finish a mode change.
/// `gone` makes the machine refuse to be left in a safe state.
fn stopped_while_leaving(
    gone: impl FnOnce(&mut super::super::Machine),
    stop: StopRequest,
) -> TestResult {
    let (rig, _, running, received) = running()?;
    until(|| state_of(&rig) == (0, [50, 60]))?;
    gone(&mut rig.machine());
    running.leave_for_power_mode(1)?;
    until(|| {
        received
            .try_iter()
            .any(|event| matches!(event, LoopEvent::StuckInManualMode(_)))
    })?;

    let asked = Instant::now();
    let report = running.stop(stop);

    assert!(asked.elapsed() < DEADLINE);
    assert_eq!(report.exit, LoopExit::PowerMode(1));
    assert!(matches!(
        report.restore,
        Restore::Disabled(Err(DisableError::StillInManualMode { .. }))
    ));
    Ok(())
}

#[test]
fn a_stop_ends_a_mode_change_that_cannot_finish() -> TestResult {
    for stop in [StopRequest::User, StopRequest::Sleep] {
        stopped_while_leaving(|machine| machine.tool_missing = true, stop)?;
        let stubborn = |machine: &mut super::super::Machine| {
            machine.refuses_power = true;
            machine.ignores_boost = true;
        };
        stopped_while_leaving(stubborn, stop)?;
    }
    Ok(())
}

#[test]
fn manual_mode_set_by_another_after_the_zeros_turns_control_off() -> TestResult {
    leaving_fails(|machine| machine.interference = Some(("setfans=0,0", 0)))
}

/// Leaves for index 1 on a machine that will not do it.
fn leaving_fails(change: impl FnOnce(&mut super::super::Machine)) -> TestResult {
    let (rig, permit, running, received) = running()?;
    until(|| state_of(&rig) == (0, [50, 60]))?;
    change(&mut rig.machine());

    running.leave_for_power_mode(1)?;
    let report = ended(&received)?;

    assert!(matches!(report.restore, Restore::Disabled(_)));
    assert!(rig.control.set_manual_mode(&permit).is_err());
    Ok(())
}

#[test]
fn a_power_mode_that_is_refused_turns_control_off() -> TestResult {
    leaving_fails(|machine| machine.refuses_power = true)
}

#[test]
fn a_power_mode_that_ends_in_g_mode_turns_control_off() -> TestResult {
    leaving_fails(|machine| machine.power_lands_in_g_mode = true)
}

#[test]
fn boost_that_cannot_be_taken_off_turns_control_off() -> TestResult {
    leaving_fails(|machine| machine.ignores_boost = true)
}
