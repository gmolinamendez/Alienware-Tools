//! G-mode on a machine whose stored index is 0, so that the tool turns it off
//! by way of manual mode.

use super::watch::Told;
use super::*;

/// In the second BIOS mode, then G-mode on, with the helper listening.
fn in_g_mode(rig: &Rig) -> Result<(CoolingPermit, Arc<Told>), BackendError> {
    let told = Arc::new(Told::default());
    rig.control.watch(told.clone());
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_g_mode(&permit, true)?;
    Ok((permit, told))
}

fn helper_heard(told: &Told) -> Vec<&'static str> {
    told.said().iter().map(|&(what, _)| what).collect()
}

#[test]
fn leaving_tells_the_helper_and_ends_in_a_normal_mode() -> TestResult {
    let rig = rig(|machine| machine.stage = 0);
    let (permit, told) = in_g_mode(&rig)?;

    let left = rig.control.leave_g_mode(&permit)?;

    assert!(left);
    assert_eq!(rig.machine().mode, 0xa1);
    assert_eq!(helper_heard(&told), ["holding", "released"]);
    Ok(())
}

#[test]
fn control_off_ends_in_a_normal_mode_whatever_the_setting_says() -> TestResult {
    let rig = rig(|machine| machine.stage = 0);
    let (_permit, told) = in_g_mode(&rig)?;

    rig.control.disable(false)?;

    assert_eq!(rig.machine().mode, 0xa1);
    assert_eq!(helper_heard(&told), ["holding", "released"]);
    Ok(())
}

#[test]
fn one_failed_read_after_leaving_still_ends_in_the_return_mode() -> TestResult {
    let rig = rig(|machine| {
        machine.stage = 0;
        machine.blind_after_g_mode_off = 1;
    });
    let (_permit, told) = in_g_mode(&rig)?;

    rig.control.disable(false)?;

    assert_eq!(rig.machine().mode, 0xa1);
    assert_eq!(helper_heard(&told), ["holding", "released"]);
    Ok(())
}

#[test]
fn nothing_is_sent_to_leave_a_g_mode_that_is_off() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;

    let left = rig.control.leave_g_mode(&permit)?;

    assert!(!left);
    assert!(rig.writes().is_empty());
    Ok(())
}

#[test]
fn a_g_mode_that_stays_on_is_not_reported_as_left() -> TestResult {
    for restore_previous in [true, false] {
        let rig = rig(|machine| {
            machine.stage = 0;
            machine.g_mode_stays_on = true;
        });
        let (permit, told) = in_g_mode(&rig)?;

        let left = rig.control.leave_g_mode(&permit);
        assert!(left.is_err());
        assert_eq!(helper_heard(&told), ["holding", "released"]);
        let result = rig.control.disable(restore_previous);

        assert!(
            matches!(result, Err(DisableError::Incomplete { .. })),
            "{restore_previous}: {result:?}"
        );
    }
    Ok(())
}

/// A new session has no mode to go to afterwards, so only the key is safe.
#[test]
fn a_g_mode_found_on_is_left_alone_without_a_way_back() -> TestResult {
    let rig = rig(|machine| {
        machine.stage = 0;
        machine.mode = G_MODE;
    });
    let (permit, _) = rig.control.enable(false)?;

    let left = rig.control.leave_g_mode(&permit);

    assert!(matches!(left, Err(BackendError::GModeNeedsKeyboard)));
    assert!(rig.writes().is_empty());
    Ok(())
}
