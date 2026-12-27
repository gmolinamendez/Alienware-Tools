//! The control session against the mock. The fan loop is a real thread, so
//! what it does is waited for.

use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Instant;

use alien_backend::CoolingControl;
use alien_core::{CurveData, FanCurve, PowerMode, SavedCurve};

use super::config::passes;
// Named so that they win over the ones `super::*` may bring.
use super::*;
use crate::service::control::messages;
use crate::service::processes::Processes;
use crate::service::timing::{QUIT_WAIT, SLEEP_WAIT};
use crate::service::{Control, CurveRefusal, LastWrite, Phase, Setting, WriteOutcome};

const DEADLINE: Duration = Duration::from_secs(20);

type Mock = Arc<MockBackend>;

fn start_writable(cx: &mut TestAppContext) -> Mock {
    let backend = Arc::new(MockBackend::default());
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(shared, cx);
        crate::service::init(None, cx);
    });
    cx.run_until_parked();
    backend
}

/// Started as the only running copy, with control on and a mode to go back to.
fn ready(cx: &mut TestAppContext) -> Mock {
    let backend = start_writable(cx);
    cx.update(crate::service::single_copy_held);
    ask(Request::EnableControl, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);
    backend
}

fn ask(request: Request, cx: &mut TestAppContext) {
    cx.update(|cx| send(request, cx));
    cx.run_until_parked();
}

fn read<T>(cx: &mut TestAppContext, what: impl FnOnce(&Control) -> T) -> T {
    cx.update(|cx| what(state(cx).read(cx).control()))
}

fn until(cx: &mut TestAppContext, true_now: impl Fn(&Control) -> bool) -> Result<(), &'static str> {
    let asked = Instant::now();
    loop {
        pass(Duration::from_millis(200), cx);
        if read(cx, &true_now) {
            return Ok(());
        }
        if asked.elapsed() > DEADLINE {
            return Err("it did not happen");
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn curves(backend: &MockBackend, fans: &[usize]) -> Result<Vec<SavedCurve>, BackendError> {
    let sensor_name = backend.thermal_snapshot()?.temperatures[0].name.clone();
    let curve = |&fan: &usize| SavedCurve {
        fan,
        sensor: 0,
        sensor_name: sensor_name.clone(),
        curve: CurveData::Usable(FanCurve::default()),
    };
    Ok(fans.iter().map(curve).collect())
}

fn mode(backend: &MockBackend) -> Result<Option<u8>, BackendError> {
    Ok(backend.thermal_snapshot()?.power_mode.map(|mode| mode.raw))
}

fn running(cx: &mut TestAppContext) -> Result<Mock, BoxError> {
    let backend = ready(cx);
    ask(Request::ApplyCurves(curves(&backend, &[0, 1])?), cx);
    until(cx, |control| {
        control.last_write().is_some_and(curves_confirmed)
    })?;
    Ok(backend)
}

fn curves_confirmed(write: &LastWrite) -> bool {
    write.setting == Setting::Curves && matches!(write.outcome, WriteOutcome::Confirmed)
}

#[gpui_kit::test]
fn control_is_off_until_asked_and_needs_the_single_copy(cx: &mut TestAppContext) {
    let backend = start_writable(cx);

    ask(Request::ApplyPowerMode { index: 1 }, cx);
    assert_eq!(read(cx, Control::phase), Phase::Off);
    ask(Request::EnableControl, cx);

    assert_eq!(read(cx, Control::phase), Phase::Off);
    assert!(read(cx, |control| control.start_problem().is_some()));
    assert!(matches!(mode(&backend), Ok(Some(0xa0))));
}

#[gpui_kit::test]
fn curves_run_and_turning_control_off_leaves_manual_mode(cx: &mut TestAppContext) {
    passes(curves_run_case(cx));
}

fn curves_run_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    assert_eq!(read(cx, Control::phase), Phase::On);
    assert!(read(cx, Control::curves_running));
    assert_eq!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    // The loop's reading is what the pages see.
    let seen = cx.update(|cx| {
        let snapshot = state(cx).read(cx).telemetry().snapshot();
        snapshot.and_then(|read| read.power_mode.as_ref().map(|mode| mode.raw))
    });
    assert_eq!(seen, Some(PowerMode::MANUAL_RAW));

    ask(Request::DisableControl, cx);

    assert_eq!(read(cx, Control::phase), Phase::Off);
    assert!(!read(cx, Control::curves_running));
    assert!(read(cx, |control| matches!(
        control.disable_result(),
        Some(Ok(_))
    )));
    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    Ok(())
}

#[gpui_kit::test]
fn curves_for_only_some_fans_start_nothing(cx: &mut TestAppContext) {
    passes(some_fans_case(cx));
}

fn some_fans_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);

    ask(Request::ApplyCurves(curves(&backend, &[0])?), cx);

    let outcome = read(cx, |control| {
        control.last_write().map(|w| w.outcome.clone())
    });
    assert!(matches!(
        outcome,
        Some(WriteOutcome::CurvesRefused(CurveRefusal::FansWithoutCurve(
            _
        )))
    ));
    assert!(!read(cx, Control::curves_running));
    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    Ok(())
}

#[gpui_kit::test]
fn a_power_mode_replaces_the_curves_and_control_stays_on(cx: &mut TestAppContext) {
    passes(mode_replaces_curves_case(cx));
}

fn mode_replaces_curves_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    ask(Request::ApplyCurves(curves(&backend, &[0, 1])?), cx);
    assert!(read(cx, Control::curves_running));

    ask(Request::ApplyPowerMode { index: 2 }, cx);

    assert_eq!(read(cx, Control::phase), Phase::On);
    assert!(!read(cx, Control::curves_running));
    assert_eq!(read(cx, Control::return_mode), mode(&backend)?);
    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    Ok(())
}

#[gpui_kit::test]
fn turning_off_wins_over_what_is_still_waiting(cx: &mut TestAppContext) {
    start_writable(cx);
    cx.update(crate::service::single_copy_held);

    cx.update(|cx| {
        send(Request::EnableControl, cx);
        send(Request::ApplyPowerMode { index: 2 }, cx);
        send(Request::DisableControl, cx);
    });
    cx.run_until_parked();

    assert_eq!(read(cx, Control::phase), Phase::Off);
    assert_eq!(read(cx, Control::return_mode), None);
}

#[gpui_kit::test]
fn sleep_ends_control_before_the_handler_returns(cx: &mut TestAppContext) {
    passes(sleep_case(cx));
}

fn sleep_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;

    cx.update(|cx| state(cx).update(cx, |service, cx| service.end_now(SLEEP_WAIT, cx)));

    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    assert_eq!(read(cx, Control::phase), Phase::Off);
    Ok(())
}

#[gpui_kit::test]
fn quitting_waits_for_the_fans_longer_than_sleep_does(cx: &mut TestAppContext) {
    passes(slow_end_case(cx));
}

fn slow_end_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    let slow = SLEEP_WAIT + Duration::from_millis(500);

    cx.update(|cx| {
        state(cx).update(cx, |service, cx| {
            service.keep_session_busy(slow);
            service.end_now(SLEEP_WAIT, cx);
        });
    });
    assert_eq!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    until(cx, |control| control.phase() == Phase::Off)?;

    let backend = running(cx)?;
    cx.update(|cx| {
        state(cx).update(cx, |service, cx| {
            service.keep_session_busy(slow);
            service.end_now(QUIT_WAIT, cx);
        });
    });
    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    Ok(())
}

#[gpui_kit::test]
fn closing_during_a_disable_waits_for_it_and_says_so(cx: &mut TestAppContext) {
    passes(closing_during_disable_case(cx));
}

fn closing_during_disable_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    running(cx)?;
    let window = cx.add_window(|_, _| gpui_kit::Empty);
    cx.update(|cx| send(Request::DisableControl, cx));

    window.update(cx, |_, window, cx| {
        state(cx).update(cx, |service, cx| service.should_close(window, cx))
    })?;

    cx.update(|cx| {
        let service = state(cx);
        let service = service.read(cx);
        assert!(service.closing.turning_off);
        assert!(service.closing_notice().is_some());
    });
    Ok(())
}

/// A mock whose computer runs what the test puts in the list.
fn start_beside(programs: &Arc<Mutex<Vec<String>>>, cx: &mut TestAppContext) -> Mock {
    let backend = Arc::new(MockBackend::default());
    let listed = programs.clone();
    let processes: Processes = Arc::new(move || {
        let listed = listed.lock().unwrap_or_else(PoisonError::into_inner);
        listed.clone()
    });
    cx.update(|cx| {
        crate::backend::init_with_writer(backend.clone(), cx);
        crate::backend::set_processes(processes, cx);
        crate::service::init(None, cx);
    });
    cx.run_until_parked();
    cx.update(crate::service::single_copy_held);
    backend
}

fn run_now(programs: &Mutex<Vec<String>>, names: &[&str]) {
    let mut listed = programs.lock().unwrap_or_else(PoisonError::into_inner);
    *listed = names.iter().map(|&name| name.to_owned()).collect();
}

#[gpui_kit::test]
fn control_is_refused_while_the_old_app_runs(cx: &mut TestAppContext) {
    let programs = Arc::default();
    start_beside(&programs, cx);
    run_now(&programs, &["alienfan-gui.exe"]);

    ask(Request::EnableControl, cx);

    assert_eq!(read(cx, Control::phase), Phase::Off);
    let problem = read(cx, |control| control.start_problem().map(str::to_owned));
    assert!(problem.is_some_and(|problem| problem.contains("old AlienFan app")));

    run_now(&programs, &["other.exe"]);
    ask(Request::EnableControl, cx);
    assert_eq!(read(cx, Control::phase), Phase::On);
}

#[gpui_kit::test]
fn curves_do_not_start_if_the_old_app_started_meanwhile(cx: &mut TestAppContext) {
    passes(old_app_before_curves_case(cx));
}

fn old_app_before_curves_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let programs = Arc::default();
    let backend = start_beside(&programs, cx);
    run_now(&programs, &["other.exe"]);
    ask(Request::EnableControl, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);

    run_now(&programs, &["alien-mon.exe"]);
    ask(Request::ApplyCurves(curves(&backend, &[0, 1])?), cx);

    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    assert!(!read(cx, Control::curves_running));
    assert!(read(cx, |control| matches!(
        control.last_write(),
        Some(LastWrite {
            outcome: WriteOutcome::NotStarted(_),
            ..
        })
    )));
    Ok(())
}

#[gpui_kit::test]
fn an_old_app_that_takes_over_is_named_as_the_reason(cx: &mut TestAppContext) {
    passes(old_app_takes_over_case(cx));
}

fn old_app_takes_over_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let programs = Arc::default();
    let backend = start_beside(&programs, cx);
    run_now(&programs, &["other.exe"]);
    ask(Request::EnableControl, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);
    ask(Request::ApplyCurves(curves(&backend, &[0, 1])?), cx);
    until(cx, |control| {
        control.last_write().is_some_and(curves_confirmed)
    })?;

    run_now(&programs, &["AlienFan-GUI.exe"]);
    let other = CoolingControl::new(backend.clone());
    let (permit, _) = other.enable(false)?;
    other.set_power_mode(&permit, 2)?;

    until(cx, |control| {
        let message = messages::contents(control);
        message.is_some_and(|(text, _)| text.ends_with("may be the reason."))
    })?;
    Ok(())
}

#[gpui_kit::test]
fn nothing_asked_before_a_sleep_starts_after_it(cx: &mut TestAppContext) {
    let backend = start_writable(cx);
    cx.update(crate::service::single_copy_held);

    cx.update(|cx| {
        send(Request::EnableControl, cx);
        state(cx).update(cx, |service, cx| service.end_now(SLEEP_WAIT, cx));
    });
    cx.run_until_parked();

    assert_eq!(read(cx, Control::phase), Phase::Off);
    // The session holds no permit either: a write would otherwise go through.
    ask(Request::ApplyPowerMode { index: 2 }, cx);
    assert!(matches!(mode(&backend), Ok(Some(0xa0))));
}

#[gpui_kit::test]
fn turning_monitoring_off_turns_control_off_first(cx: &mut TestAppContext) {
    passes(monitoring_off_case(cx));
}

fn monitoring_off_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    let mut off = AppConfig::default();
    off.settings.monitoring.enabled = false;

    cx.update(|cx| change_settings(&off, cx));
    cx.run_until_parked();

    assert_eq!(read(cx, Control::phase), Phase::Off);
    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    Ok(())
}

#[gpui_kit::test]
fn curves_asked_for_before_a_sleep_never_start(cx: &mut TestAppContext) {
    passes(curves_before_sleep_case(cx));
}

fn curves_before_sleep_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    let wanted = curves(&backend, &[0, 1])?;

    cx.update(|cx| {
        send(Request::ApplyCurves(wanted), cx);
        state(cx).update(cx, |service, cx| service.end_now(SLEEP_WAIT, cx));
    });
    cx.run_until_parked();

    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    assert_eq!(read(cx, Control::phase), Phase::Off);
    Ok(())
}

#[gpui_kit::test]
fn the_window_closes_only_after_control_is_off(cx: &mut TestAppContext) {
    passes(closing_case(cx));
}

fn closing_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    let window = cx.add_window(|_, _| gpui_kit::Empty);

    let may_close = window.update(cx, |_, window, cx| {
        state(cx).update(cx, |service, cx| service.should_close(window, cx))
    })?;

    assert!(!may_close);
    cx.run_until_parked();
    assert_eq!(read(cx, Control::phase), Phase::Off);
    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    assert!(window.update(cx, |_, _, _| ()).is_err());
    Ok(())
}
