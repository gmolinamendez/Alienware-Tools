//! Power modes kept from one run of the app to the next.

use alien_core::{CurveData, Machine, Profile, Profiles, RememberedModes};

use crate::service::control::Control;

use super::config::passes;
use super::control::{Mock, ask, curves, mode, read, until};
use super::*;
use crate::service::config::AUTOSAVE_DELAY;

fn started(store: Store, cx: &mut TestAppContext) -> Mock {
    let machine = Machine {
        model: "Test model".to_owned(),
        bios: "1.0".to_owned(),
    };
    started_as(MockBackend::on_machine(machine), store, cx)
}

fn started_as(mock: MockBackend, store: Store, cx: &mut TestAppContext) -> Mock {
    let backend = Arc::new(mock);
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(shared, cx);
        crate::service::init(Some(store), cx);
    });
    cx.run_until_parked();
    cx.update(crate::service::single_copy_held);
    backend
}

fn way_back_known(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| state(cx).read(cx).way_back_known())
}

#[gpui_kit::test]
fn a_learned_mode_is_saved_and_used_at_the_next_start(cx: &mut TestAppContext) {
    passes(a_learned_mode_is_saved_and_used_case(cx));
}

fn a_learned_mode_is_saved_and_used_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    let backend = started(folder.store(), cx);
    // Nothing is known, so nothing is offered.
    assert!(!way_back_known(cx));
    let edited = AppConfig {
        profiles: Profiles::new(vec![Profile::new("Loud")], "Loud".to_owned())?,
        ..AppConfig::default()
    };
    cx.update(|cx| change_profiles(&edited, cx));

    ask(Request::EnableControl, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);
    pass(AUTOSAVE_DELAY, cx);

    let saved = folder.store().load()?.ok_or("nothing saved")?;
    let kept = saved.remembered_modes.ok_or("no modes saved")?;
    assert_eq!(kept.codes().get(&1), mode(&backend)?.as_ref());
    // Unsaved profile edits stay unsaved.
    assert_eq!(saved.profiles, Profiles::default());

    // The next run.
    ask(Request::DisableControl, cx);
    started(folder.store(), cx);
    assert!(way_back_known(cx));
    // Not from a reading that is old: here monitoring is off.
    let mut unwatched = super::config::changed(0);
    unwatched.settings.monitoring.enabled = false;
    cx.update(|cx| change_settings(&unwatched, cx));
    assert!(!way_back_known(cx));
    cx.update(|cx| change_settings(&AppConfig::default(), cx));
    ask(Request::EnableControl, cx);

    let known = read(cx, |control| (control.return_mode(), control.mode_code(1)));
    assert_eq!(known, (mode(&backend)?, mode(&backend)?));
    Ok(())
}

#[gpui_kit::test]
fn a_saved_mode_seen_to_be_wrong_is_removed_from_the_file(cx: &mut TestAppContext) {
    passes(a_saved_mode_seen_to_be_wrong_case(cx));
}

fn a_saved_mode_seen_to_be_wrong_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    // The mock starts in `a0`, and its third power state leads to `a1`.
    let machine = Machine {
        model: "Test model".to_owned(),
        bios: "1.0".to_owned(),
    };
    let stale = AppConfig {
        remembered_modes: Some(RememberedModes::new(machine, 4, [(2, 0xa0)])),
        ..AppConfig::default()
    };
    folder.store().save(&stale)?;
    let backend = started(folder.store(), cx);

    ask(Request::EnableControl, cx);
    ask(Request::ApplyCurves(curves(&backend, &[0, 1])?), cx);
    until(cx, |control| control.curves_running())?;
    ask(Request::DisableControl, cx);
    until(cx, |control| control.disable_result().is_some())?;
    pass(AUTOSAVE_DELAY, cx);

    let saved = folder.store().load()?.ok_or("nothing saved")?;
    let kept = saved.remembered_modes.ok_or("no modes saved")?;
    assert_eq!(kept.codes().len(), 0);
    Ok(())
}

/// The owner's PC at the first start: no settings file and control off.
#[gpui_kit::test]
fn the_measured_machine_has_its_modes_from_the_first_start(cx: &mut TestAppContext) {
    passes(the_measured_machine_case(cx));
}

fn the_measured_machine_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    let backend = started_as(MockBackend::like_the_m16_r1(), folder.store(), cx);

    assert!(way_back_known(cx));
    let codes = |control: &Control| [1, 4].map(|index| control.mode_code(index));
    assert_eq!(read(cx, codes), [Some(0xa0), Some(0xa3)]);

    ask(Request::EnableControl, cx);
    // Before any write, so it comes from the table and the present reading.
    assert_eq!(read(cx, Control::return_mode), Some(0xa0));
    // Quiet, then Balanced, then Maximum fans.
    for (index, code) in [(4, 0xa3), (1, 0xa0)] {
        ask(Request::ApplyPowerMode { index }, cx);
        assert_eq!(mode(&backend)?, Some(code));
    }
    let mut full = curves(&backend, &[0, 1, 2, 3])?;
    for curve in &mut full {
        curve.curve = CurveData::check(vec![(0, 100), (100, 100)]);
    }
    ask(Request::ApplyCurves(full), cx);
    until(cx, |control| control.fans_at_full())?;
    ask(Request::DisableControl, cx);
    until(cx, |control| control.disable_result().is_some())?;
    assert_eq!(mode(&backend)?, Some(0xa0));
    Ok(())
}

/// A refused or empty operation must not take the codes away.
#[gpui_kit::test]
fn the_codes_stay_when_control_never_came_on(cx: &mut TestAppContext) {
    passes(the_codes_stay_case(cx));
}

fn the_codes_stay_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    started_as(MockBackend::like_the_m16_r1(), folder.store(), cx);

    ask(Request::DisableControl, cx);

    assert_eq!(read(cx, |control| control.mode_code(4)), Some(0xa3));
    assert!(way_back_known(cx));
    Ok(())
}
