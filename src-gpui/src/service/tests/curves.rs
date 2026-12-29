//! Saving the user's own fan curves.

use alien_core::{AppConfig, CoolingChoice, CurveData, FanSettings, Profile, Profiles, SavedCurve};

use super::config::passes;
use super::*;
use crate::service::Phase;
use crate::service::config::AUTOSAVE_DELAY;

fn curves() -> Vec<SavedCurve> {
    vec![SavedCurve {
        fan: 0,
        sensor: 0,
        sensor_name: "CPU".to_owned(),
        curve: CurveData::check(vec![(0, 20), (100, 80)]),
    }]
}

fn saved_curves(folder: &Folder) -> Result<Vec<SavedCurve>, BoxError> {
    let config = folder.store().load()?.ok_or("nothing saved")?;
    Ok(config.shared_fans.curves().to_vec())
}

#[gpui_kit::test]
fn a_changed_curve_is_saved_by_itself_and_nothing_else(cx: &mut TestAppContext) {
    passes(a_changed_curve_is_saved_by_itself_case(cx));
}

fn a_changed_curve_is_saved_by_itself_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    start(Some(folder.store()), cx);
    let profiles = Profiles::new(vec![Profile::new("Loud")], "Loud".to_owned())?;
    cx.update(|cx| {
        send(Request::ChangeProfiles(Box::new(profiles.clone())), cx);
        send(Request::ChangeCurves(curves()), cx);
    });
    cx.run_until_parked();

    pass(AUTOSAVE_DELAY, cx);

    assert_eq!(saved_curves(&folder)?, curves());
    let file = folder.store().load()?.ok_or("nothing saved")?;
    assert_ne!(file.profiles, profiles, "an unsaved edit was written");
    cx.update(|cx| {
        let service = state(cx);
        let service = service.read(cx);
        // Only the profile is left to ask about.
        assert!(service.config().unsaved());
        assert_eq!(service.control().phase(), Phase::Off);
        assert!(service.control().last_write().is_none());
    });
    Ok(())
}

#[gpui_kit::test]
fn a_curve_changed_just_before_quitting_is_saved(cx: &mut TestAppContext) {
    passes(a_curve_changed_just_before_quitting_case(cx));
}

fn a_curve_changed_just_before_quitting_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    start(Some(folder.store()), cx);
    cx.update(|cx| send(Request::ChangeCurves(curves()), cx));

    cx.quit();

    assert_eq!(saved_curves(&folder)?, curves());
    Ok(())
}

#[gpui_kit::test]
fn changing_curves_keeps_the_cooling_choice(cx: &mut TestAppContext) {
    passes(changing_curves_keeps_the_cooling_choice_case(cx));
}

fn changing_curves_keeps_the_cooling_choice_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    let chosen = FanSettings::default().with_cooling(Some(CoolingChoice::Custom));
    folder.store().save(&AppConfig {
        shared_fans: chosen,
        ..AppConfig::default()
    })?;
    start(Some(folder.store()), cx);
    cx.run_until_parked();

    cx.update(|cx| send(Request::ChangeCurves(curves()), cx));
    cx.quit();

    let saved = folder.store().load()?.ok_or("nothing saved")?.shared_fans;
    assert_eq!(saved.curves(), curves());
    assert_eq!(saved.cooling(), Some(CoolingChoice::Custom));
    Ok(())
}
