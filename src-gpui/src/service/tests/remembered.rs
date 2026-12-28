//! Power modes kept from one run of the app to the next.

use alien_core::{Machine, Profile, Profiles, RememberedModes};

use super::config::passes;
use super::control::{Mock, ask, curves, mode, read, until};
use super::*;
use crate::service::config::AUTOSAVE_DELAY;

fn started(store: Store, cx: &mut TestAppContext) -> Mock {
    let machine = Machine {
        model: "Test model".to_owned(),
        bios: "1.0".to_owned(),
    };
    let backend = Arc::new(MockBackend::on_machine(machine));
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
