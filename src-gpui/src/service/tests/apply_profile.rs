//! Using a profile, against the mock.

use alien_core::{
    AppConfig, CoolingChoice, CurveData, FanSettings, PowerMode, PowerModes, Profile, Profiles,
};

use super::config::passes;
use super::control::{Mock, ask, curves, curves_confirmed, mode, read, ready, until};
// Named so that they win over the ones `super::*` may bring.
use super::*;
use crate::service::{Forecast, PartForecast, PartResult, ProfileApply};

const NAME: &str = "Work";

/// Control on and both named modes known, ending in Balanced.
fn learned(cx: &mut TestAppContext) -> Mock {
    let backend = ready(cx);
    ask(Request::ApplyPowerMode { index: 3 }, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);
    backend
}

fn keep(fans: FanSettings, cx: &mut TestAppContext) -> Result<(), BoxError> {
    let mut work = Profile::new(NAME);
    work.fans = Some(fans);
    let default = AppConfig::default().profiles;
    let mut list = default.list().to_vec();
    list.push(work);
    let profiles = Profiles::new(list, default.default_name().to_owned())?;
    ask(Request::ChangeProfiles(Box::new(profiles)), cx);
    Ok(())
}

fn cooling(choice: CoolingChoice) -> FanSettings {
    FanSettings::default().with_cooling(Some(choice))
}

fn use_it(cx: &mut TestAppContext) {
    ask(Request::ApplyProfile { name: NAME.into() }, cx);
}

fn forecast(cx: &mut TestAppContext) -> Result<Forecast, String> {
    cx.update(|cx| state(cx).read(cx).profile_forecast(NAME))
}

fn ended(cx: &mut TestAppContext) -> Option<ProfileApply> {
    cx.update(|cx| state(cx).read(cx).last_profile_apply().cloned())
}

/// The curve write is confirmed by the loop's first step.
fn wait_until_ended(cx: &mut TestAppContext) -> Result<ProfileApply, BoxError> {
    until(cx, |control| {
        control.last_write().is_some_and(curves_confirmed)
    })?;
    Ok(ended(cx).ok_or("not ended")?)
}

#[gpui_kit::test]
fn quiet_writes_the_quiet_mode_and_no_curves(cx: &mut TestAppContext) {
    let backend = learned(cx);
    assert!(keep(cooling(CoolingChoice::Quiet), cx).is_ok());

    use_it(cx);

    assert_eq!(mode(&backend).ok().flatten(), Some(163));
    let result = ended(cx).map(|result| (result.power_mode, result.fans));
    assert_eq!(result, Some((PartResult::Done, PartResult::Nothing)));
    assert!(!read(cx, crate::service::Control::curves_running));
}

#[gpui_kit::test]
fn custom_writes_the_mode_and_then_the_shared_curves(cx: &mut TestAppContext) {
    passes(custom_case(cx));
}

fn custom_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = learned(cx);
    ask(Request::ChangeCurves(curves(&backend, &[0, 1])?), cx);
    let modes = PowerModes {
        ac: 163,
        battery: Some(160),
    };
    let fans = FanSettings::new(Some(modes), Vec::new())?;
    keep(fans.with_cooling(Some(CoolingChoice::Custom)), cx)?;
    let said = forecast(cx)?;

    use_it(cx);
    let result = wait_until_ended(cx)?;

    assert!(matches!(said.power_mode, PartForecast::Write(line) if line.contains("battery")));
    assert_eq!(result.power_mode, PartResult::Done);
    assert_eq!(result.fans, PartResult::Done);
    Ok(())
}

#[gpui_kit::test]
fn balanced_stops_the_curves_that_run(cx: &mut TestAppContext) {
    passes(balanced_case(cx));
}

fn balanced_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = learned(cx);
    keep(cooling(CoolingChoice::Balanced), cx)?;
    ask(Request::ApplyCurves(curves(&backend, &[0, 1])?), cx);
    until(cx, |control| {
        control.last_write().is_some_and(curves_confirmed)
    })?;

    use_it(cx);
    until(cx, |control| {
        !control.curves_running() && !control.in_flight()
    })?;

    let result = ended(cx).ok_or("not ended")?;
    assert_eq!(result.power_mode, PartResult::Done);
    assert_eq!(result.fans, PartResult::Done);
    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    Ok(())
}

#[gpui_kit::test]
fn nothing_is_written_without_a_cooling_choice(cx: &mut TestAppContext) {
    let backend = learned(cx);
    assert!(keep(FanSettings::default(), cx).is_ok());
    let before = mode(&backend).ok();

    use_it(cx);

    assert!(forecast(cx).is_err());
    assert!(matches!(
        ended(cx).map(|result| result.power_mode),
        Some(PartResult::Failed(_))
    ));
    assert_eq!(mode(&backend).ok(), before);
}

#[gpui_kit::test]
fn control_off_is_forecast_but_not_written(cx: &mut TestAppContext) {
    let backend = learned(cx);
    assert!(keep(cooling(CoolingChoice::Quiet), cx).is_ok());
    ask(Request::DisableControl, cx);
    let before = mode(&backend).ok();

    let said = forecast(cx);
    use_it(cx);

    assert!(said.is_ok());
    assert_eq!(mode(&backend).ok(), before);
}

#[gpui_kit::test]
fn curves_that_cannot_be_used_leave_the_fans_and_still_set_the_mode(cx: &mut TestAppContext) {
    passes(unusable_case(cx));
}

fn unusable_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = learned(cx);
    let mut unusable = curves(&backend, &[0])?;
    for curve in &mut unusable {
        curve.sensor_name = "Gone".into();
        assert!(matches!(curve.curve, CurveData::Usable(_)));
    }
    let modes = PowerModes {
        ac: 163,
        battery: None,
    };
    let fans = FanSettings::new(Some(modes), unusable)?;
    keep(fans.with_cooling(Some(CoolingChoice::Custom)), cx)?;

    use_it(cx);

    let result = ended(cx).ok_or("not ended")?;
    assert_eq!(result.power_mode, PartResult::Done);
    assert!(matches!(result.fans, PartResult::Skipped(_)));
    assert_eq!(mode(&backend)?, Some(163));
    Ok(())
}
