//! Using a profile, against the mock.

use std::sync::atomic::{AtomicBool, Ordering};

use alien_core::{
    AppConfig, CoolingChoice, CurveData, FanSettings, PowerMode, PowerModes, Profile, Profiles,
};

use super::config::passes;
use super::control::{Mock, ask, curves, curves_confirmed, mode, read, ready, sleep, until};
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
fn custom_replaces_running_curves_after_the_mode(cx: &mut TestAppContext) {
    passes(replace_case(cx));
}

fn replace_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = learned(cx);
    ask(Request::ChangeCurves(curves(&backend, &[0, 1])?), cx);
    let modes = PowerModes {
        ac: 163,
        battery: None,
    };
    let fans = FanSettings::new(Some(modes), Vec::new())?;
    keep(fans.with_cooling(Some(CoolingChoice::Custom)), cx)?;
    ask(Request::ApplyCurves(curves(&backend, &[0, 1])?), cx);
    until(cx, |control| {
        control.last_write().is_some_and(curves_confirmed)
    })?;

    use_it(cx);
    let result = wait_until_ended(cx)?;

    assert_eq!(result.power_mode, PartResult::Done);
    assert_eq!(result.fans, PartResult::Done);
    assert!(read(cx, crate::service::Control::curves_running));
    Ok(())
}

#[gpui_kit::test]
fn maximum_runs_every_fan_at_full(cx: &mut TestAppContext) {
    passes(maximum_case(cx));
}

fn maximum_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    learned(cx);
    keep(cooling(CoolingChoice::Maximum), cx)?;

    use_it(cx);
    let result = wait_until_ended(cx)?;

    assert_eq!(result.fans, PartResult::Done);
    assert!(read(cx, crate::service::Control::fans_at_full));
    Ok(())
}

#[gpui_kit::test]
fn a_saved_curve_takes_no_place_from_one_still_in_it(cx: &mut TestAppContext) {
    passes(same_place_case(cx));
}

fn same_place_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = learned(cx);
    let mut saved = curves(&backend, &[0, 1])?;
    // Left from when the first sensor stood elsewhere.
    let mut stale = saved[0].clone();
    stale.sensor = 7;
    saved.insert(0, stale);
    let fans = FanSettings::new(None, saved)?;
    keep(fans.with_cooling(Some(CoolingChoice::Custom)), cx)?;

    use_it(cx);

    assert_eq!(wait_until_ended(cx)?.fans, PartResult::Done);
    Ok(())
}

#[gpui_kit::test]
fn a_sleep_between_the_mode_and_the_curves_starts_nothing(cx: &mut TestAppContext) {
    let backend = learned(cx);
    assert!(keep(cooling(CoolingChoice::Maximum), cx).is_ok());

    cx.update(|cx| {
        send(Request::ApplyProfile { name: NAME.into() }, cx);
        sleep(cx);
    });
    cx.run_until_parked();

    assert!(cx.update(|cx| state(cx).read(cx).applying().is_none()));
    assert!(!read(cx, crate::service::Control::curves_running));
    assert_ne!(mode(&backend).ok().flatten(), Some(PowerMode::MANUAL_RAW));
}

#[gpui_kit::test]
fn turning_control_off_meanwhile_is_not_called_done_or_skipped(cx: &mut TestAppContext) {
    learned(cx);
    assert!(keep(cooling(CoolingChoice::Quiet), cx).is_ok());

    cx.update(|cx| {
        send(Request::ApplyProfile { name: NAME.into() }, cx);
        send(Request::DisableControl, cx);
    });
    cx.run_until_parked();

    let result = ended(cx).map(|result| result.power_mode);
    assert!(matches!(result, Some(PartResult::Failed(_))));
}

#[gpui_kit::test]
fn a_mode_that_is_not_written_starts_no_curves(cx: &mut TestAppContext) {
    passes(refused_mode_case(cx));
}

fn refused_mode_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let old_app = Arc::new(AtomicBool::new(false));
    let runs = old_app.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(Arc::new(MockBackend::default()), cx);
        let processes = move || match runs.load(Ordering::SeqCst) {
            true => vec!["alienfan-gui.exe".to_owned()],
            // An empty list would mean they could not be checked.
            false => vec!["other.exe".to_owned()],
        };
        crate::backend::set_processes(Arc::new(processes), cx);
        crate::service::init(None, cx);
        crate::service::single_copy_held(cx);
    });
    cx.run_until_parked();
    ask(Request::EnableControl, cx);
    for index in [3, 1] {
        ask(Request::ApplyPowerMode { index }, cx);
    }
    keep(cooling(CoolingChoice::Maximum), cx)?;
    let modes = PowerModes {
        ac: 163,
        battery: None,
    };
    let fans = FanSettings::new(Some(modes), Vec::new())?;
    keep(fans.with_cooling(Some(CoolingChoice::Maximum)), cx)?;
    old_app.store(true, Ordering::SeqCst);

    use_it(cx);

    let result = ended(cx).ok_or("not ended")?;
    assert!(matches!(result.power_mode, PartResult::Failed(_)));
    assert!(matches!(result.fans, PartResult::Skipped(_)));
    assert!(!read(cx, crate::service::Control::curves_running));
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
    assert!(matches!(result.fans, PartResult::Skipped(_)), "{result:?}");
    assert_eq!(mode(&backend)?, Some(163));
    Ok(())
}

#[gpui_kit::test]
fn a_kept_g_mode_or_manual_mode_is_said_plainly(cx: &mut TestAppContext) {
    passes(kept_modes_case(cx));
}

fn kept_modes_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let _backend = learned(cx);
    for (code, words) in [
        (PowerMode::G_MODE_RAW, "keeps G-Mode"),
        (PowerMode::MANUAL_RAW, "keeps manual fan mode"),
    ] {
        let modes = PowerModes {
            ac: code,
            battery: None,
        };
        let fans = FanSettings::new(Some(modes), Vec::new())?;
        keep(fans.with_cooling(Some(CoolingChoice::Maximum)), cx)?;

        let said = forecast(cx)?.power_mode;

        assert!(
            matches!(&said, PartForecast::Skip(why) if why.contains(words)),
            "{said:?}"
        );
    }
    Ok(())
}
