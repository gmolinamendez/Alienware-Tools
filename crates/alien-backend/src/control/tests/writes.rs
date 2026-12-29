use super::*;
use alien_core::{Readback, XmpProfile};
use std::path::Path;
use std::sync::Arc;

#[test]
fn enabling_writes_nothing_and_manual_control_needs_a_return_mode() -> TestResult {
    let rig = rig(|_| {});
    let (permit, confirmer) = rig.control.enable(false)?;

    let manual = rig.control.set_manual_mode(&permit);
    let boost = rig.control.set_fan_boost(&permit, &boosts([50, 50]));
    let first_index = rig.control.set_power_mode(&permit, 0);

    assert!(confirmer.is_none());
    assert!(matches!(manual, Err(BackendError::NoReturnMode)));
    assert!(matches!(boost, Err(BackendError::NoReturnMode)));
    assert!(matches!(first_index, Err(BackendError::NoReturnMode)));
    assert!(rig.writes().is_empty());
    Ok(())
}

#[test]
fn sends_nothing_for_invalid_input_or_a_permit_that_does_not_apply() -> TestResult {
    let first = rig(|_| {});
    let other = rig(|_| {});
    let (permit, confirmer) = first.control.enable(true)?;
    let confirmer = confirmer.ok_or("no confirmer")?;
    let (foreign, _) = other.control.enable(true)?;

    let results = [
        first.control.set_power_mode(&permit, 3).map(drop),
        first
            .control
            .set_fan_boost(&permit, &boosts([50, 50])[..1])
            .map(drop),
        first
            .control
            .set_tcc(&permit, confirmer.confirm_tcc(101))
            .map(drop),
    ];
    let refused = first.control.set_manual_mode(&foreign);
    let stale = confirmer.confirm_tcc(90);
    first.control.disable(true)?;
    let (renewed, _) = first.control.enable(true)?;
    let outdated = first.control.set_tcc(&renewed, stale);

    for result in results {
        assert!(matches!(result, Err(BackendError::InvalidValue(_))));
    }
    assert!(matches!(refused, Err(BackendError::ControlOff)));
    assert!(matches!(outdated, Err(BackendError::ControlOff)));
    assert!(first.writes().is_empty());
    Ok(())
}

#[test]
fn reports_what_the_machine_says_after_guarded_writes() -> TestResult {
    let rig = rig(|_| {});
    let (permit, confirmer) = rig.control.enable(true)?;
    let confirmer = confirmer.ok_or("no confirmer")?;
    let profile = XmpProfile::new(1).ok_or("no profile")?;

    let accepted = rig.control.set_tcc(&permit, confirmer.confirm_tcc(90))?;
    let too_low = rig.control.set_tcc(&permit, confirmer.confirm_tcc(70));
    let locked = rig.control.set_xmp(&permit, confirmer.confirm_xmp(profile));

    assert_eq!(accepted, Readback::Confirmed(90));
    assert!(matches!(
        too_low,
        Err(BackendError::TccOutOfRange { min: 85, max: 100 })
    ));
    assert!(matches!(locked, Err(BackendError::Rejected)));
    assert_eq!(rig.writes(), ["settcc=90", "settcc=70", "setxmp=1"]);
    Ok(())
}

#[test]
fn refuses_to_enable_without_a_readable_power_mode() {
    let run_fan = |_: &Path, args: &[&str]| {
        let mut text = "Supported hardware (1) detected, 1 fans, 0 sensors, 1 power states.\n\
                        Fan 0 RPM: 1\nFan 0 Max. RPM: 1\nFan 0 boost: 0\nFan 0 boost: 0\n\
                        Power mode error.\nG-mode is On\n";
        if args.is_empty() {
            text = text.split('\n').next().unwrap_or_default();
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: text.into(),
            stderr: Vec::new(),
        })
    };
    let run_rgb = |_: &Path, _: &[&str]| Err(ProcessError::StillRunning);
    let backend = CliBackend::with_runners(
        "fan".into(),
        "rgb".into(),
        Box::new(run_fan),
        Box::new(run_rgb),
        || false,
        cpu_boost::power_cfg(Arc::default()),
    );

    let result = CoolingControl::new(Arc::new(backend)).enable(false);

    assert!(matches!(
        result,
        Err(EnableError::Backend(BackendError::Unreadable(_)))
    ));
}

#[test]
fn the_mock_keeps_what_was_written() -> TestResult {
    let backend = Arc::new(MockBackend::default());
    let control = CoolingControl::new(backend.clone());
    let (permit, _) = control.enable(false)?;
    control.set_power_mode(&permit, 2)?;
    control.set_manual_mode(&permit)?;
    control.set_fan_boost(&permit, &boosts([70, 80]))?;

    let manual = backend.settled_snapshot()?;
    control.disable(true)?;
    let restored = backend.settled_snapshot()?;

    assert_eq!(manual.is_manual_mode(), Some(true));
    assert_eq!(manual.fans.first().and_then(|fan| fan.boost), Some(70));
    assert_eq!(restored.is_manual_mode(), Some(false));
    assert_eq!(restored.fans.first().and_then(|fan| fan.boost), Some(0));
    Ok(())
}

#[test]
fn a_mode_that_does_not_read_back_is_not_a_return_mode() -> TestResult {
    let rig = rig(|machine| machine.interference = Some(("setpower=2", 0xa0)));
    let (permit, _) = rig.control.enable(false)?;

    let picked = rig.control.set_power_mode(&permit, 2)?;
    let manual = rig.control.set_manual_mode(&permit);

    assert!(matches!(picked, Readback::Differs(_)));
    assert!(matches!(manual, Err(BackendError::NoReturnMode)));
    Ok(())
}

#[test]
fn manual_mode_is_not_a_return_mode() -> TestResult {
    let rig = rig(|machine| machine.mode = 0xa1);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 1)?;
    rig.control.set_power_mode(&permit, 0)?;

    let report = rig.control.disable(false)?;

    assert_eq!(report.applied_mode, Some((0xa0, ModeSource::ReturnMode)));
    Ok(())
}

#[test]
fn an_xmp_confirmation_from_an_earlier_session_is_refused() -> TestResult {
    let rig = rig(|_| {});
    let (_, confirmer) = rig.control.enable(true)?;
    let profile = XmpProfile::new(1).ok_or("no profile")?;
    let stale = confirmer.ok_or("no confirmer")?.confirm_xmp(profile);
    let (renewed, _) = rig.control.enable(true)?;

    let result = rig.control.set_xmp(&renewed, stale);

    assert!(matches!(result, Err(BackendError::ControlOff)));
    assert!(rig.writes().is_empty());
    Ok(())
}

#[test]
fn a_tcc_limit_of_zero_is_refused() -> TestResult {
    let rig = rig(|_| {});
    let (permit, confirmer) = rig.control.enable(true)?;
    let zero = confirmer.ok_or("no confirmer")?.confirm_tcc(0);

    let result = rig.control.set_tcc(&permit, zero);

    assert!(matches!(result, Err(BackendError::InvalidValue(_))));
    assert!(rig.writes().is_empty());
    Ok(())
}

#[test]
fn features_the_banner_does_not_list_are_unsupported() -> TestResult {
    let rig = rig(|machine| machine.bare = true);
    let (permit, confirmer) = rig.control.enable(true)?;
    let confirmer = confirmer.ok_or("no confirmer")?;
    let profile = XmpProfile::new(1).ok_or("no profile")?;

    let results = [
        rig.control.set_g_mode(&permit, true).map(drop),
        rig.control
            .set_tcc(&permit, confirmer.confirm_tcc(90))
            .map(drop),
        rig.control
            .set_xmp(&permit, confirmer.confirm_xmp(profile))
            .map(drop),
    ];

    for result in results {
        assert!(matches!(result, Err(BackendError::Unsupported(_))));
    }
    assert!(rig.writes().is_empty());
    Ok(())
}

#[test]
fn a_guarded_value_is_not_written_once_a_sleep_is_coming() -> TestResult {
    let rig = rig(|_| {});
    let (permit, confirmer) = rig.control.enable(true)?;
    let confirmer = confirmer.ok_or("no confirmer")?;
    let before = rig.writes();
    rig.control.sleep_is_coming();

    let limit = rig.control.set_tcc(&permit, confirmer.confirm_tcc(90));
    let profile = XmpProfile::new(1).ok_or("no profile")?;
    let memory = rig.control.set_xmp(&permit, confirmer.confirm_xmp(profile));

    assert!(limit.is_err() && memory.is_err());
    assert_eq!(rig.writes(), before);
    Ok(())
}
