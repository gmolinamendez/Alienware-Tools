//! Loading and saving through the service.

use super::*;
use crate::service::config::AUTOSAVE_DELAY;

/// GPUI tests return nothing, so the `?` of a case ends up here.
pub(super) fn passes(result: Result<(), BoxError>) {
    assert_eq!(result.map_err(|error| error.to_string()), Ok(()));
}

/// A change of a setting and of the profiles.
fn changed_both(cx: &mut TestAppContext) -> Result<AppConfig, BoxError> {
    let mut config = changed(5);
    let renamed = vec![alien_core::Profile::new("Loud")];
    config.profiles = alien_core::Profiles::new(renamed, "Loud".to_owned())?;
    cx.update(|cx| {
        change_settings(&config, cx);
        change_profiles(&config, cx);
    });
    Ok(config)
}

pub(super) fn changed(dim_level: u8) -> AppConfig {
    let mut config = AppConfig::default();
    config.settings.lighting.dim_level = dim_level;
    config
}

pub(super) fn change_and_save(dim_level: u8, cx: &mut TestAppContext) {
    cx.update(|cx| {
        change_settings(&changed(dim_level), cx);
        send(Request::SaveConfig, cx);
    });
}

#[gpui_kit::test]
fn the_saved_configuration_is_loaded(cx: &mut TestAppContext) {
    passes(the_saved_configuration_is_loaded_case(cx));
}

fn the_saved_configuration_is_loaded_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    folder.store().save(&changed(7))?;

    start(Some(folder.store()), cx);

    cx.update(|cx| {
        let service = state(cx);
        let config = service.read(cx).config();
        assert_eq!(config.config(), &changed(7));
        assert!(!config.loading() && !config.unsaved());
    });
    Ok(())
}

#[gpui_kit::test]
fn nothing_is_saved_until_asked_and_the_newest_wins(cx: &mut TestAppContext) {
    passes(nothing_is_saved_until_asked_and_the_newest_wins_case(cx));
}

fn nothing_is_saved_until_asked_and_the_newest_wins_case(
    cx: &mut TestAppContext,
) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    start(Some(folder.store()), cx);
    cx.update(|cx| change_settings(&changed(1), cx));
    cx.run_until_parked();
    assert_eq!(folder.store().load()?, None);

    // The second save is asked for while the first is still running.
    change_and_save(2, cx);
    change_and_save(3, cx);
    cx.run_until_parked();

    assert_eq!(folder.store().load()?, Some(changed(3)));
    cx.update(|cx| assert!(!state(cx).read(cx).config().unsaved()));
    Ok(())
}

#[gpui_kit::test]
fn a_damaged_file_is_replaced_only_on_request(cx: &mut TestAppContext) {
    passes(a_damaged_file_is_replaced_only_on_request_case(cx));
}

fn a_damaged_file_is_replaced_only_on_request_case(
    cx: &mut TestAppContext,
) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    let file = folder.store().path();
    std::fs::write(&file, "not a settings file")?;
    start(Some(folder.store()), cx);
    cx.update(|cx| assert!(state(cx).read(cx).config().load_problem().is_some()));

    change_and_save(4, cx);
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&file)?, "not a settings file");

    cx.update(|cx| send(Request::KeepOldAndStartNew, cx));
    cx.run_until_parked();

    assert_eq!(folder.store().load()?, Some(changed(4)));
    let kept = folder.0.join("settings.json.kept-1");
    assert_eq!(std::fs::read_to_string(kept)?, "not a settings file");
    cx.update(|cx| assert!(state(cx).read(cx).config().load_problem().is_none()));
    let told = "Your old settings file is kept as settings.json.kept-1.";
    assert_eq!(banner_message(cx).as_deref(), Some(told));

    cx.update(|cx| send(Request::DismissKeptFile, cx));
    cx.run_until_parked();
    assert_eq!(banner_message(cx), None);
    Ok(())
}

fn banner_message(cx: &mut TestAppContext) -> Option<String> {
    cx.update(|cx| {
        let contents = crate::service::banner::contents(state(cx).read(cx).config());
        contents.map(|(message, _)| message)
    })
}

#[gpui_kit::test]
fn a_change_made_while_loading_is_ignored(cx: &mut TestAppContext) {
    passes(a_change_made_while_loading_is_ignored_case(cx));
}

fn a_change_made_while_loading_is_ignored_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    // With a file that loads, the load itself would replace the change.
    std::fs::write(folder.store().path(), "not a settings file")?;
    cx.update(|cx| {
        crate::backend::init(cx);
        super::super::init(Some(folder.store()), cx);
        assert!(state(cx).read(cx).config().loading());
        change_settings(&changed(9), cx);
    });
    cx.run_until_parked();

    cx.update(|cx| {
        let service = state(cx);
        assert_eq!(service.read(cx).config().config(), &AppConfig::default());
    });
    Ok(())
}

#[gpui_kit::test]
fn settings_save_by_themselves_and_profiles_wait(cx: &mut TestAppContext) {
    passes(settings_save_by_themselves_case(cx));
}

fn settings_save_by_themselves_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    start(Some(folder.store()), cx);
    let config = changed_both(cx)?;
    cx.run_until_parked();
    assert_eq!(folder.store().load()?, None);

    pass(AUTOSAVE_DELAY, cx);

    assert_eq!(folder.store().load()?, Some(changed(5)));
    cx.update(|cx| assert!(state(cx).read(cx).config().unsaved()));
    cx.update(|cx| send(Request::SaveConfig, cx));
    cx.run_until_parked();
    assert_eq!(folder.store().load()?, Some(config));
    cx.update(|cx| assert!(!state(cx).read(cx).config().unsaved()));
    Ok(())
}

#[gpui_kit::test]
fn quitting_writes_the_settings_still_waiting(cx: &mut TestAppContext) {
    passes(quitting_case(cx));
}

fn quitting_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    start(Some(folder.store()), cx);
    changed_both(cx)?;

    cx.update(|cx| state(cx).update(cx, |service, _| service.flush()));

    assert_eq!(folder.store().load()?, Some(changed(5)));
    Ok(())
}

/// Each request carries only its own part, so an old copy of the rest cannot
/// come along.
#[gpui_kit::test]
fn a_change_of_one_part_keeps_the_other(cx: &mut TestAppContext) {
    passes(one_part_case(cx));
}

fn one_part_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    start(None, cx);
    let both = changed_both(cx)?;
    let now =
        |cx: &mut TestAppContext| cx.update(|cx| state(cx).read(cx).config().config().clone());

    cx.update(|cx| change_settings(&changed(8), cx));
    assert_eq!(now(cx).profiles, both.profiles);

    cx.update(|cx| change_profiles(&AppConfig::default(), cx));
    assert_eq!(now(cx).settings, changed(8).settings);
    Ok(())
}
