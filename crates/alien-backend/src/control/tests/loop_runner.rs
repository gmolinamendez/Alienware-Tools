//! The runner and its endings, against the scripted machine. Steps are driven
//! by hand. Where a thread is started, its interval is far longer than the
//! test, so only the first step runs before the stop.

mod boost;
mod requests;
mod stuck;
mod timing;

use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use alien_core::FanCurve;

use super::{G_MODE, Rig, TestResult, boosts, rig};
use crate::control::fan_loop::ending::Claim;
use crate::control::fan_loop::runner::Engine;
use crate::control::fan_loop::step::LoopState;
use crate::control::{
    CoolingPermit, DisableError, EnableError, FanLoop, FanPlan, LoopEvent, LoopExit, LoopReport,
    LoopSettings, ModeSource, Restore, SensorCurve, StartError, StopRequest,
};

const SETTINGS: LoopSettings = LoopSettings {
    interval: Duration::from_secs(3600),
    max_reading_gap: Duration::from_secs(7200),
    restore_previous_mode: true,
};

fn plan() -> Result<FanPlan, &'static str> {
    let follow = |sensor| {
        vec![SensorCurve {
            sensor,
            curve: FanCurve::default(),
        }]
    };
    FanPlan::new(vec![follow(0), follow(1)]).ok_or("plan")
}

/// Two sensors at 50 and 60 degrees, and a BIOS mode already chosen.
fn warm() -> Result<(Rig, CoolingPermit), Box<dyn std::error::Error>> {
    let rig = rig(|machine| machine.temperatures = vec![50, 60]);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    Ok((rig, permit))
}

/// A loop in manual mode whose steps the test runs itself.
fn engine() -> Result<(Rig, Engine), Box<dyn std::error::Error>> {
    let (rig, permit) = warm()?;
    rig.control.set_manual_mode(&permit)?;
    let plan = plan()?;
    let engine = Engine {
        _claim: Claim::take(&rig.control, &permit, &plan)?,
        control: Arc::clone(&rig.control),
        permit,
        plan,
        state: LoopState::new(SETTINGS.max_reading_gap),
        last_reading: std::time::Instant::now(),
        restore_previous_mode: true,
    };
    Ok((rig, engine))
}

fn start(rig: &Rig, permit: &CoolingPermit) -> Result<FanLoop, Box<dyn std::error::Error>> {
    let control = Arc::clone(&rig.control);
    Ok(FanLoop::start(
        control,
        permit,
        plan()?,
        SETTINGS,
        events(),
    )?)
}

/// Nobody listens to these.
fn events() -> mpsc::Sender<LoopEvent> {
    mpsc::channel().0
}

/// Ends a hand-driven loop as if its handle were already gone, so that any
/// further tries are limited.
fn finish(engine: Engine, exit: LoopExit) -> LoopReport {
    let (_, stopped) = mpsc::channel();
    engine.finish(exit, Duration::from_millis(1), &stopped, &events())
}

fn state_of(rig: &Rig) -> (u8, [u32; 2]) {
    let machine = rig.machine();
    (machine.mode, machine.boost)
}

#[test]
fn follows_the_curves_until_told_to_stop() -> TestResult {
    let (rig, permit) = warm()?;

    let report = start(&rig, &permit)?.stop(StopRequest::Sleep);

    assert_eq!(report.exit, LoopExit::Requested(StopRequest::Sleep));
    assert!(matches!(report.restore, Restore::Disabled(Ok(_))));
    assert!(rig.writes().contains(&"setfans=50,60".to_owned()));
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    assert!(rig.control.set_fan_boost(&permit, &boosts([1, 1])).is_err());
    Ok(())
}

#[test]
fn dropping_the_handle_leaves_manual_mode() -> TestResult {
    let (rig, permit) = warm()?;

    drop(start(&rig, &permit)?);

    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    Ok(())
}

#[test]
fn a_panic_in_a_step_leaves_manual_mode() -> TestResult {
    let (rig, permit) = warm()?;
    rig.machine().panics_after_a_boost_write = true;

    let report = start(&rig, &permit)?.stop(StopRequest::User);

    assert_eq!(report.exit, LoopExit::Panicked);
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    assert!(rig.control.enable(false).is_ok());
    Ok(())
}

#[test]
fn starts_only_with_a_plan_that_fits_and_only_once() -> TestResult {
    let (rig, permit) = warm()?;
    let narrow = FanPlan::new(vec![vec![SensorCurve {
        sensor: 0,
        curve: FanCurve::default(),
    }]])
    .ok_or("plan")?;
    let refused = FanLoop::start(
        Arc::clone(&rig.control),
        &permit,
        narrow,
        SETTINGS,
        events(),
    );
    assert!(matches!(refused, Err(StartError::PlanDoesNotFit)));
    assert_eq!(rig.writes(), ["setpower=2"]);

    let running = start(&rig, &permit)?;
    let second = FanLoop::start(
        Arc::clone(&rig.control),
        &permit,
        plan()?,
        SETTINGS,
        events(),
    );

    assert!(matches!(second, Err(StartError::AlreadyRunning)));
    assert!(running.is_running());
    Ok(())
}

#[test]
fn a_refused_start_writes_nothing_and_keeps_control() -> TestResult {
    let (rig, permit) = warm()?;
    rig.machine().mode = G_MODE;

    let refused = FanLoop::start(
        Arc::clone(&rig.control),
        &permit,
        plan()?,
        SETTINGS,
        events(),
    );

    assert!(matches!(refused, Err(StartError::Backend(_))));
    assert_eq!(rig.writes(), ["setpower=2"]);
    rig.machine().mode = 0xa0;
    drop(start(&rig, &permit)?);
    Ok(())
}

#[test]
fn a_start_that_cannot_confirm_manual_mode_is_undone() -> TestResult {
    let (rig, permit) = warm()?;
    // The write lands, but the mode cannot be read back.
    rig.machine().blind_after_unlock = 1;

    let refused = FanLoop::start(
        Arc::clone(&rig.control),
        &permit,
        plan()?,
        SETTINGS,
        events(),
    );

    assert!(matches!(
        refused,
        Err(StartError::Undone {
            restore: Restore::Disabled(Ok(_)),
            ..
        })
    ));
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    Ok(())
}

#[test]
fn an_undone_start_reports_a_restore_that_failed() -> TestResult {
    let (rig, permit) = warm()?;
    rig.machine().blind_after_unlock = 1;
    rig.machine().refuses_power = true;

    let refused = FanLoop::start(
        Arc::clone(&rig.control),
        &permit,
        plan()?,
        SETTINGS,
        events(),
    );

    let held = DisableError::StillInManualMode { fans_at_full: true };
    assert!(matches!(
        refused,
        Err(StartError::Undone { restore: Restore::Disabled(Err(error)), .. }) if error == held
    ));
    let tries = rig.writes().iter().filter(|w| *w == "setpower=2").count();
    assert_eq!(tries, 4);
    assert_eq!(state_of(&rig), (0, [100, 100]));
    Ok(())
}

#[test]
fn leaves_another_programs_mode_as_it_is() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    rig.machine().mode = 0xa3;

    let exit = engine.tick().ok_or("still running")?;
    let report = finish(engine, exit);

    assert_eq!(report.exit, LoopExit::ModeChanged);
    // Neither the previous mode nor the chosen one is put over theirs.
    assert_eq!(state_of(&rig), (0xa3, [0, 0]));
    Ok(())
}

#[test]
fn leaves_g_mode_on() -> TestResult {
    let (rig, mut engine) = engine()?;
    rig.machine().mode = G_MODE;

    let exit = engine.tick().ok_or("still running")?;
    let report = finish(engine, exit);

    assert_eq!(report.exit, LoopExit::GModeOn);
    assert_eq!(rig.machine().mode, G_MODE);
    Ok(())
}

#[test]
fn stops_writing_once_control_is_disabled() -> TestResult {
    let (rig, mut engine) = engine()?;
    rig.control.disable(true)?;
    let written = rig.writes().len();

    assert_eq!(engine.tick(), Some(LoopExit::Revoked));
    let report = finish(engine, LoopExit::Revoked);

    assert_eq!(report.restore, Restore::AlreadyDisabled);
    assert_eq!(rig.writes().len(), written);
    Ok(())
}

#[test]
fn control_cannot_be_enabled_while_a_loop_holds_it() -> TestResult {
    let (rig, engine) = engine()?;
    let refused = rig.control.enable(false);
    assert!(matches!(refused, Err(EnableError::LoopRunning)));

    // Disabled, but the loop has not finished yet.
    rig.control.disable(true)?;
    let refused = rig.control.enable(false);
    assert!(matches!(refused, Err(EnableError::LoopRunning)));

    finish(engine, LoopExit::Revoked);
    assert!(rig.control.enable(false).is_ok());
    Ok(())
}

#[test]
fn a_sleep_stop_writes_the_power_mode_before_reading() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    // With this off, nothing but the first write has to change the mode.
    engine.restore_previous_mode = false;
    rig.machine().launches.clear();

    let report = finish(engine, LoopExit::Requested(StopRequest::Sleep));

    let launches = rig.machine().launches.clone();
    assert_eq!(launches.first().map(String::as_str), Some("setpower=2"));
    let position = |command: &str| launches.iter().position(|l| l.starts_with(command));
    assert!(position("setfans=0,0") > position("rpm"));
    assert_eq!(launches.iter().filter(|l| *l == "setpower=2").count(), 1);
    let Restore::Disabled(Ok(disabled)) = report.restore else {
        return Err("not disabled".into());
    };
    assert_eq!(disabled.applied_mode, Some((0xa1, ModeSource::ReturnMode)));
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    Ok(())
}

#[test]
fn a_sleep_stop_whose_first_write_fails_holds_the_fans_full() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    rig.machine().refuses_power = true;

    let report = finish(engine, LoopExit::Requested(StopRequest::Sleep));

    let held = DisableError::StillInManualMode { fans_at_full: true };
    assert_eq!(report.restore, Restore::Disabled(Err(held)));
    assert_eq!(state_of(&rig), (0, [100, 100]));
    Ok(())
}

#[test]
fn other_stops_and_an_unseen_manual_mode_read_first() -> TestResult {
    for (request, stepped) in [(StopRequest::User, true), (StopRequest::Sleep, false)] {
        let (rig, mut engine) = engine()?;
        if stepped {
            engine.tick();
        }
        rig.machine().launches.clear();

        finish(engine, LoopExit::Requested(request));

        let first = rig.machine().launches.first().cloned();
        assert!(first.is_some_and(|first| first.starts_with("rpm")));
    }
    Ok(())
}

#[test]
fn a_panic_while_leaving_is_tried_again() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    rig.machine().read_panics = 1;

    let report = finish(engine, LoopExit::Requested(StopRequest::User));

    assert!(matches!(report.restore, Restore::DisabledAfterPanic(Ok(_))));
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    assert!(rig.control.enable(false).is_ok());
    Ok(())
}

#[test]
fn leaving_is_tried_again_after_two_panics() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    rig.machine().read_panics = 2;

    let report = finish(engine, LoopExit::Requested(StopRequest::User));

    assert!(matches!(report.restore, Restore::Disabled(Ok(_))));
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    assert!(rig.control.enable(false).is_ok());
    Ok(())
}

#[test]
fn a_panic_entering_manual_mode_is_undone() -> TestResult {
    let (rig, _) = warm()?;
    rig.control.disable(true)?;
    // A new session that has changed nothing before entering manual mode.
    let (permit, _) = rig.control.enable(false)?;
    rig.machine().panics_after_unlock = true;

    let refused = FanLoop::start(
        Arc::clone(&rig.control),
        &permit,
        plan()?,
        SETTINGS,
        events(),
    );

    assert!(matches!(
        refused,
        Err(StartError::Undone {
            restore: Restore::Disabled(Ok(_)),
            ..
        })
    ));
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    assert!(rig.control.enable(false).is_ok());
    Ok(())
}

#[test]
fn repeated_missed_readings_disable_control() -> TestResult {
    let (rig, mut engine) = engine()?;
    rig.machine().temperatures = vec![50, -1];

    assert_eq!(engine.tick(), None);
    assert_eq!(engine.tick(), None);
    let exit = engine.tick().ok_or("still running")?;
    finish(engine, exit);

    assert_eq!(exit, LoopExit::ReadFailed);
    assert_eq!(state_of(&rig), (0xa1, [0, 0]));
    Ok(())
}

#[test]
fn writes_that_never_take_disable_control() -> TestResult {
    let (rig, mut engine) = engine()?;
    rig.machine().ignores_boost = true;

    assert_eq!(engine.tick(), None);
    assert_eq!(engine.tick(), None);

    assert_eq!(engine.tick(), Some(LoopExit::WriteFailed));
    Ok(())
}

#[test]
fn a_failed_restore_is_tried_again_and_reported() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    rig.machine().refuses_power = true;

    let report = finish(engine, LoopExit::Requested(StopRequest::User));

    let held = DisableError::StillInManualMode { fans_at_full: true };
    assert_eq!(report.restore, Restore::Disabled(Err(held)));
    let tries = rig.writes().iter().filter(|w| *w == "setpower=2").count();
    // The user's own choice, then three attempts to return to it.
    assert_eq!(tries, 4);
    assert_eq!(state_of(&rig), (0, [100, 100]));
    Ok(())
}

/// The mode from before control was G-mode, and its index is known, because a
/// power mode write once ended in it. It is still not written first.
#[test]
fn a_sleep_stop_never_applies_g_mode_first() -> TestResult {
    let rig = rig(|machine| {
        machine.temperatures = vec![50, 60];
        machine.mode = G_MODE;
    });
    let (permit, _) = rig.control.enable(false)?;
    rig.machine().mode = 0xa0;
    rig.machine().power_lands_in_g_mode = true;
    rig.control.set_power_mode(&permit, 1)?;
    rig.machine().power_lands_in_g_mode = false;
    rig.machine().mode = 0xa0;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_manual_mode(&permit)?;
    let plan = plan()?;
    let mut engine = Engine {
        _claim: Claim::take(&rig.control, &permit, &plan)?,
        control: Arc::clone(&rig.control),
        permit,
        plan,
        state: LoopState::new(SETTINGS.max_reading_gap),
        last_reading: std::time::Instant::now(),
        restore_previous_mode: true,
    };
    assert_eq!(engine.tick(), None);
    rig.machine().launches.clear();

    finish(engine, LoopExit::Requested(StopRequest::Sleep));

    let launches = rig.machine().launches.clone();
    assert_ne!(launches.first().map(String::as_str), Some("setpower=1"));
    Ok(())
}
