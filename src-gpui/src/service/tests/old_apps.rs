//! Control beside the old apps, which set fans too.

use std::sync::{Mutex, PoisonError};

use alien_backend::CoolingControl;
use alien_core::PowerMode;

use super::config::passes;
use super::control::{Mock, ask, curves, curves_confirmed, mode, read, until};
// Named so that they win over the ones `super::*` may bring.
use super::*;
use crate::service::control::messages;
use crate::service::processes::Processes;
use crate::service::{Control, LastWrite, Phase, WriteOutcome};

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
