use super::*;
use alien_core::Readback;

#[test]
fn g_mode_needs_a_usable_stored_mode() -> TestResult {
    let manual_stage = rig(|machine| machine.stage = 0);
    let bad_stage = rig(|machine| machine.stage = 9);
    let (first, _) = manual_stage.control.enable(false)?;
    let (second, _) = bad_stage.control.enable(false)?;

    let without_return_mode = manual_stage.control.set_g_mode(&first, true);
    let out_of_range = bad_stage.control.set_g_mode(&second, true);

    assert!(matches!(
        without_return_mode,
        Err(BackendError::NoReturnMode)
    ));
    assert!(matches!(out_of_range, Err(BackendError::InvalidValue(_))));
    assert!(manual_stage.writes().is_empty() && bad_stage.writes().is_empty());
    Ok(())
}

#[test]
fn restores_a_previous_g_mode_with_the_g_mode_command() -> TestResult {
    let rig = rig(|machine| machine.mode = G_MODE);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_g_mode(&permit, false)?;

    rig.control.disable(true)?;

    assert_eq!(rig.writes(), ["setgmode=0", "setgmode=1"]);
    Ok(())
}

/// Turns G-mode on from the first BIOS mode, then disables control.
fn disable_from_g_mode(rig: &Rig) -> Result<Result<DisableReport, DisableError>, BackendError> {
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_g_mode(&permit, true)?;
    Ok(rig.control.disable(true))
}

#[test]
fn disabling_turns_g_mode_off_with_its_own_command() -> TestResult {
    let rig = rig(|_| {});

    let report = disable_from_g_mode(&rig)??;

    assert_eq!(report.applied_mode, Some((0xa0, ModeSource::Previous)));
    assert_eq!(rig.writes(), ["setgmode=1", "setgmode=0"]);
    Ok(())
}

#[test]
fn g_mode_landing_elsewhere_ends_in_the_return_mode() -> TestResult {
    let rig = rig(|machine| machine.stage = 2);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_g_mode(&permit, true)?;

    let report = rig.control.disable(true)?;

    assert_eq!(report.applied_mode, Some((0xa1, ModeSource::ReturnMode)));
    assert_eq!(rig.writes(), ["setpower=2", "setgmode=1", "setgmode=0"]);
    Ok(())
}

#[test]
fn g_mode_landing_elsewhere_without_a_return_mode_is_reported() -> TestResult {
    let rig = rig(|machine| machine.stage = 2);

    let result = disable_from_g_mode(&rig)?;

    assert!(matches!(result, Err(DisableError::Incomplete { .. })));
    assert_eq!(rig.writes(), ["setgmode=1", "setgmode=0"]);
    assert_eq!(rig.machine().mode, 0xa1);
    Ok(())
}

#[test]
fn refuses_other_mode_writes_while_g_mode_is_on() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_g_mode(&permit, true)?;

    let power = rig.control.set_power_mode(&permit, 1);
    let manual = rig.control.set_manual_mode(&permit);

    assert!(matches!(power, Err(BackendError::GModeOn)));
    assert!(matches!(manual, Err(BackendError::GModeOn)));
    assert_eq!(rig.writes(), ["setpower=2", "setgmode=1"]);
    Ok(())
}

#[test]
fn turning_g_mode_off_into_manual_mode_applies_the_return_mode() -> TestResult {
    let rig = rig(|machine| machine.stage = 0);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_g_mode(&permit, true)?;

    let reached = rig.control.set_g_mode(&permit, false)?;

    assert!(matches!(reached, Readback::Confirmed(mode) if mode.raw == 0xa1));
    assert_eq!(
        rig.writes(),
        ["setpower=2", "setgmode=1", "setgmode=0", "setpower=2"]
    );
    Ok(())
}

#[test]
fn a_failed_exit_from_manual_mode_after_g_mode_sets_the_fans_to_full() -> TestResult {
    let rig = rig(|machine| machine.stage = 0);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_g_mode(&permit, true)?;
    rig.machine().refuses_power = true;

    let result = rig.control.set_g_mode(&permit, false);

    assert!(matches!(
        result,
        Err(BackendError::StillInManualMode { fans_at_full: true })
    ));
    assert_eq!(rig.machine().boost, [100, 100]);
    assert!(!rig.writes().contains(&"setfans=0,0".to_owned()));
    Ok(())
}

#[test]
fn g_mode_that_cannot_be_left_safely_asks_for_the_keyboard_key() -> TestResult {
    let rig = rig(|machine| {
        machine.mode = G_MODE;
        machine.stage = 0;
    });
    let (permit, _) = rig.control.enable(false)?;

    let results = [
        rig.control.set_g_mode(&permit, false).map(drop),
        rig.control.set_power_mode(&permit, 1).map(drop),
        rig.control.set_manual_mode(&permit).map(drop),
    ];

    for result in results {
        assert!(matches!(result, Err(BackendError::GModeNeedsKeyboard)));
    }
    assert!(rig.writes().is_empty());
    Ok(())
}

#[test]
fn turning_off_g_mode_that_is_already_off_still_leaves_manual_mode() -> TestResult {
    let rig = rig(|machine| machine.stage = 0);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;

    let reached = rig.control.set_g_mode(&permit, false)?;

    assert!(matches!(reached, Readback::Confirmed(mode) if mode.raw == 0xa1));
    assert_eq!(rig.writes(), ["setpower=2", "setgmode=0", "setpower=2"]);
    Ok(())
}

#[test]
fn turning_off_g_mode_applies_the_known_previous_mode_over_the_stored_one() -> TestResult {
    let rig = rig(|machine| machine.stage = 2);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 1)?;
    rig.control.set_g_mode(&permit, true)?;

    let reached = rig.control.set_g_mode(&permit, false)?;

    assert!(matches!(reached, Readback::Confirmed(mode) if mode.raw == 0xa0));
    assert_eq!(
        rig.writes(),
        ["setpower=1", "setgmode=1", "setgmode=0", "setpower=1"]
    );
    Ok(())
}

/// G-mode is switched on by the keyboard in a session with no confirmed mode.
fn disable_with_stored_stage(stage: usize) -> TestResult {
    let rig = rig(|machine| machine.stage = stage);
    let (permit, _) = rig.control.enable(false)?;
    rig.machine().refuses_power = true;
    assert!(rig.control.set_power_mode(&permit, 1).is_err());
    rig.machine().mode = G_MODE;

    let result = rig.control.disable(true);

    let expected = DisableError::GModeNeedsKeyboard { boost_reset: true };
    assert_eq!(result, Err(expected));
    assert_eq!(rig.writes(), ["setpower=1"]);
    Ok(())
}

#[test]
fn disable_keeps_g_mode_on_when_leaving_it_would_end_in_manual_mode() -> TestResult {
    disable_with_stored_stage(0)
}

#[test]
fn disable_never_sends_g_mode_off_with_a_stored_index_out_of_range() -> TestResult {
    disable_with_stored_stage(9)
}

#[test]
fn g_mode_is_not_a_return_mode() -> TestResult {
    let rig = rig(|machine| machine.power_lands_in_g_mode = true);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;

    let boost = rig.control.set_fan_boost(&permit, &boosts([50, 50]));

    assert!(matches!(boost, Err(BackendError::NoReturnMode)));
    Ok(())
}

/// G-mode is on and the stored index is out of range.
fn every_call_asks_for_the_keyboard(confirmed_mode: bool) -> TestResult {
    let rig = rig(|machine| machine.stage = 9);
    let (permit, _) = rig.control.enable(false)?;
    if confirmed_mode {
        rig.control.set_power_mode(&permit, 2)?;
    }
    let sent_before = rig.writes();
    rig.machine().mode = G_MODE;

    let results = [
        rig.control.set_g_mode(&permit, false).map(drop),
        rig.control.set_power_mode(&permit, 1).map(drop),
        rig.control.set_manual_mode(&permit).map(drop),
    ];

    for result in results {
        assert!(matches!(result, Err(BackendError::GModeNeedsKeyboard)));
    }
    assert_eq!(rig.writes(), sent_before);
    Ok(())
}

#[test]
fn a_stored_index_out_of_range_asks_for_the_keyboard_key() -> TestResult {
    every_call_asks_for_the_keyboard(false)
}

#[test]
fn a_confirmed_mode_does_not_allow_an_index_out_of_range() -> TestResult {
    every_call_asks_for_the_keyboard(true)
}
