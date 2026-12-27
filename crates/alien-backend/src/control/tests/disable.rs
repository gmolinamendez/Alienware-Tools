use super::*;
use alien_core::Readback;
use std::thread;
use std::time::Duration;

#[test]
fn disable_sends_only_indexes_the_user_picked_and_restores_the_mode_first() -> TestResult {
    let rig = rig(|_| {});
    let permit = rig.in_manual_mode()?;
    let applied = rig.control.set_fan_boost(&permit, &boosts([50, 60]))?;

    let report = rig.control.disable(true)?;

    assert_eq!(applied, Readback::Confirmed(vec![50, 60]));
    // The index of the previous mode is unknown, so the chosen one is used.
    assert_eq!(report.applied_mode, Some((0xa1, ModeSource::ReturnMode)));
    assert_eq!(
        rig.writes(),
        [
            "setpower=2",
            "unlock",
            "setfans=50,60",
            "setpower=2",
            "setfans=0,0"
        ]
    );
    let after = rig.control.set_manual_mode(&permit);
    assert!(matches!(after, Err(BackendError::ControlOff)));
    Ok(())
}

#[test]
fn restores_the_previous_mode_once_its_index_is_known() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 1)?;
    rig.control.set_power_mode(&permit, 2)?;

    let report = rig.control.disable(true)?;

    assert_eq!(report.applied_mode, Some((0xa0, ModeSource::Previous)));
    assert_eq!(rig.writes(), ["setpower=1", "setpower=2", "setpower=1"]);
    Ok(())
}

#[test]
fn leaves_manual_mode_even_when_restoring_is_off() -> TestResult {
    let rig = rig(|_| {});
    rig.in_manual_mode()?;

    rig.control.disable(false)?;

    assert_eq!(rig.machine().mode, 0xa1);
    Ok(())
}

#[test]
fn leaves_a_bios_mode_alone_when_restoring_is_off() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;

    let report = rig.control.disable(false)?;

    assert_eq!(report.applied_mode, None);
    assert_eq!(rig.writes(), ["setpower=2"]);
    Ok(())
}

#[test]
fn a_failed_restore_sets_the_fans_to_full_and_can_be_retried() -> TestResult {
    let rig = rig(|_| {});
    let permit = rig.in_manual_mode()?;
    rig.control.set_fan_boost(&permit, &boosts([40, 40]))?;
    rig.machine().refuses_power = true;

    let failed = rig.control.disable(true);

    assert_eq!(
        failed,
        Err(DisableError::StillInManualMode { fans_at_full: true })
    );
    assert_eq!(rig.machine().boost, [100, 100]);
    assert!(!rig.writes().contains(&"setfans=0,0".to_owned()));

    rig.machine().refuses_power = false;
    rig.control.disable(true)?;

    assert_eq!(rig.machine().mode, 0xa1);
    assert_eq!(rig.machine().boost, [0, 0]);
    Ok(())
}

#[test]
fn trusts_the_read_back_over_a_timeout() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;

    rig.machine().times_out = Some(true);
    let landed = rig.control.set_manual_mode(&permit)?;
    rig.machine().times_out = Some(false);
    let lost = rig.control.set_fan_boost(&permit, &boosts([30, 30]));
    rig.control.disable(false)?;

    assert!(matches!(landed, Readback::Confirmed(_)));
    assert!(matches!(lost, Err(BackendError::Process(_))));
    assert_eq!(rig.machine().mode, 0xa1);
    Ok(())
}

#[test]
fn disable_waits_for_a_running_read_and_a_process_still_exiting() -> TestResult {
    let rig = rig(|_| {});
    rig.in_manual_mode()?;
    rig.machine().busy_once = true;
    let poll = rig.backend.fans.lock();

    let disabled = thread::scope(|scope| {
        let disabling = scope.spawn(|| rig.control.disable(true));
        thread::sleep(Duration::from_millis(100));
        drop(poll);
        disabling.join()
    });

    assert!(matches!(disabled, Ok(Ok(_))));
    assert_eq!(rig.machine().mode, 0xa1);
    Ok(())
}

#[test]
fn disabling_without_changes_reports_manual_mode_and_writes_nothing() -> TestResult {
    let rig = rig(|machine| machine.mode = 0);
    rig.control.enable(false)?;

    let first = rig.control.disable(true);
    let again = rig.control.disable(true);

    let expected = Err(DisableError::ManualModeNotOurs { readable: true });
    assert_eq!((&first, &again), (&expected, &expected));
    assert!(rig.writes().is_empty());
    Ok(())
}

#[test]
fn manual_mode_appearing_during_the_boost_reset_sets_the_fans_to_full() -> TestResult {
    let rig = rig(|_| {});
    let permit = rig.in_manual_mode()?;
    rig.control.set_fan_boost(&permit, &boosts([40, 40]))?;
    rig.machine().interference = Some(("setfans=0,0", 0));

    let result = rig.control.disable(true);

    let expected = DisableError::StillInManualMode { fans_at_full: true };
    assert_eq!(result, Err(expected));
    assert_eq!(rig.machine().boost, [100, 100]);

    rig.machine().interference = None;
    rig.control.disable(true)?;
    assert_eq!(rig.machine().boost, [0, 0]);
    Ok(())
}

#[test]
fn a_boost_write_that_was_never_sent_leaves_nothing_to_undo() -> TestResult {
    let rig = rig(|_| {});
    let (first, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&first, 2)?;
    rig.control.disable(true)?;
    // Another program holds manual mode when control is enabled again.
    rig.machine().mode = 0;
    let (permit, _) = rig.control.enable(false)?;
    // The adapter knows the machine already, so only the write finds no tool.
    rig.backend.thermal_snapshot()?;
    rig.machine().tool_missing = true;
    let refused = rig.control.set_fan_boost(&permit, &boosts([50, 50]));
    rig.machine().tool_missing = false;
    let written = rig.writes().len();

    assert!(matches!(refused, Err(BackendError::Unavailable)));
    let report = rig.control.disable(true);
    assert_eq!(
        report,
        Err(DisableError::ManualModeNotOurs { readable: true })
    );
    assert_eq!(rig.writes().len(), written);
    Ok(())
}
