//! A sleep that begins while the tool is running: the next run has to be the
//! way out of manual mode, from every point of a step and of a start.

use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use alien_core::FanCurve;

use super::{Rig, TestResult, rig};
use crate::ReadBackend;
use crate::control::fan_loop::ending::Claim;
use crate::control::fan_loop::runner::Engine;
use crate::control::fan_loop::step::LoopState;
use crate::control::{
    CoolingPermit, FanLoop, FanPlan, LoopExit, LoopSettings, SensorCurve, StartError, StopRequest,
};

const SETTINGS: LoopSettings = LoopSettings {
    interval: Duration::from_secs(3600),
    max_reading_gap: Duration::from_secs(7200),
    restore_previous_mode: true,
};
const ASLEEP: LoopExit = LoopExit::Requested(StopRequest::Sleep);

fn plan() -> Result<FanPlan, &'static str> {
    let follow = |sensor| {
        vec![SensorCurve {
            sensor,
            curve: FanCurve::default(),
        }]
    };
    FanPlan::new(vec![follow(0), follow(1)]).ok_or("plan")
}

fn warm() -> Result<(Rig, CoolingPermit), Box<dyn std::error::Error>> {
    let rig = rig(|machine| machine.temperatures = vec![50, 60]);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    Ok((rig, permit))
}

fn arm(rig: &Rig, run: usize) {
    let mut machine = rig.machine();
    machine.launches.clear();
    machine.sleep_during_run = Some((run, Arc::clone(&rig.control)));
}

/// The run that was going when the sleep began is followed by `setpower`, and
/// the machine ends out of manual mode with the fans handed back.
fn assert_left_at_once(rig: &Rig, run: usize) {
    let machine = rig.machine();
    let next = machine.launches.get(run).map(String::as_str);
    assert_eq!(
        next,
        Some("setpower=2"),
        "run {run}: {:?}",
        machine.launches
    );
    assert_eq!((machine.mode, machine.boost), (0xa1, [0, 0]), "run {run}");
}

/// A step is a read, a fan write and its read-back. `probed` is false after a
/// failed read, when a probe comes first.
fn during_a_step(probed: bool, run: usize) -> TestResult {
    let (rig, permit) = warm()?;
    rig.control.set_manual_mode(&permit)?;
    let plan = plan()?;
    let mut engine = Engine {
        _claim: Claim::take(&rig.control, &permit, &plan)?,
        control: Arc::clone(&rig.control),
        permit,
        plan,
        state: LoopState::new(SETTINGS.max_reading_gap),
        last_reading: Instant::now(),
        restore_previous_mode: true,
    };
    if !probed {
        rig.machine().tool_missing = true;
        assert!(rig.backend.thermal_snapshot().is_err());
        rig.machine().tool_missing = false;
    }
    arm(&rig, run);

    assert_eq!(engine.tick(), Some(ASLEEP), "run {run}");
    let (_, stopped) = mpsc::channel();
    engine.finish(
        ASLEEP,
        Duration::from_millis(1),
        &stopped,
        &mpsc::channel().0,
    );

    assert_left_at_once(&rig, run);
    Ok(())
}

#[test]
fn a_sleep_during_any_run_of_a_step_leaves_next() -> TestResult {
    for run in 1..=3 {
        during_a_step(true, run)?;
    }
    Ok(())
}

#[test]
fn a_sleep_during_any_run_of_a_step_that_probes_leaves_next() -> TestResult {
    for run in 1..=4 {
        during_a_step(false, run)?;
    }
    Ok(())
}

/// A start is a G-mode check, the switch to manual mode and its read-back, and
/// then the first step.
#[test]
fn a_sleep_once_manual_mode_is_asked_for_leaves_next() -> TestResult {
    for run in 2..=6 {
        let (rig, permit) = warm()?;
        arm(&rig, run);
        let control = Arc::clone(&rig.control);
        let running = FanLoop::start(control, &permit, plan()?, SETTINGS, mpsc::channel().0)?;

        let asked = Instant::now();
        while running.is_running() {
            assert!(asked.elapsed() < Duration::from_secs(20), "run {run}");
            thread::sleep(Duration::from_millis(5));
        }
        running.stop(StopRequest::Sleep);

        assert_left_at_once(&rig, run);
    }
    Ok(())
}

#[test]
fn a_sleep_before_manual_mode_is_asked_for_leaves_it_alone() -> TestResult {
    let (rig, permit) = warm()?;
    arm(&rig, 1);
    let control = Arc::clone(&rig.control);

    let started = FanLoop::start(control, &permit, plan()?, SETTINGS, mpsc::channel().0);

    assert!(matches!(started, Err(StartError::Backend(_))));
    let machine = rig.machine();
    assert!(!machine.launches.iter().any(|run| run == "unlock"));
    assert_eq!(machine.mode, 0xa1);
    Ok(())
}

#[test]
fn enabling_again_after_the_sleep_lets_a_loop_run() -> TestResult {
    let (rig, _) = warm()?;
    rig.control.sleep_is_coming();
    rig.control.disable(true)?;

    // The permit from before the sleep is spent.
    let (permit, _) = rig.control.enable(false)?;
    let running = FanLoop::start(
        Arc::clone(&rig.control),
        &permit,
        plan()?,
        SETTINGS,
        mpsc::channel().0,
    )?;

    assert!(running.is_running());
    let report = running.stop(StopRequest::User);
    assert_eq!(report.exit, LoopExit::Requested(StopRequest::User));
    Ok(())
}
