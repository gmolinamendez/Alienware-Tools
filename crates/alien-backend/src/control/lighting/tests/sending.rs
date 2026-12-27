//! What is sent, and what is reported.

use alien_core::{Effect, LightWrite};

use super::*;

#[test]
fn enabling_only_reads_the_status() -> TestResult {
    let (control, script) = control(status("not found", "APIv4"));

    control.enable()?;

    assert_eq!(script.calls(), [["lowlevel", "status"]]);
    Ok(())
}

#[test]
fn an_effect_is_sent_with_the_length_before_the_speed() -> TestResult {
    let (control, script) = control(status("not found", "APIv4"));
    let (permit, chosen) = control.enable()?;
    let actions = [action(Effect::Pulse, 7, 3), action(Effect::Color, 7, 3)];

    let sent = control.apply(&permit, &chosen, ordinary(&chosen, &actions)?)?;

    assert_eq!(
        script.writes(),
        [[
            "lowlevel",
            "settempo=150,7",
            "setaction=0,0,pulse,1,2,3,color,1,2,3"
        ]]
    );
    assert_eq!(sent.to_string(), "Sent, not confirmed.");
    Ok(())
}

#[test]
fn power_button_colours_are_sent_once_as_two_colours() -> TestResult {
    let (control, script) = control(status("not found", "APIv4"));
    let (permit, chosen) = control.enable()?;

    control.apply_power_button(&permit, &chosen, power(&chosen, &[BUTTON], &colours())?)?;

    assert_eq!(script.writes(), [["lowlevel", "setpower=0,2,1,2,3,4,5,6"]]);
    Ok(())
}

#[test]
fn dell_software_is_named_in_the_result() -> TestResult {
    let (control, _) = control(status("ready", "APIv4"));
    let (permit, chosen) = control.enable()?;
    let write = ordinary(&chosen, &[action(Effect::Color, 0, 0)])?;

    let sent = control.apply(&permit, &chosen, write)?;

    assert_eq!(
        sent.to_string(),
        "Sent, not confirmed. Dell's lighting software is loaded, so the change may not show."
    );
    Ok(())
}

#[test]
fn a_skipped_power_button_is_reported() -> TestResult {
    let (control, script) = control(status("not found", "APIv4"));
    let (permit, chosen) = control.enable()?;
    let lights = [light(RING), light(BUTTON)];
    let write = LightWrite::automatic(&chosen, &lights, chain(&[action(Effect::Color, 0, 0)])?)?;

    let sent = control.apply(&permit, &chosen, write)?;

    assert_eq!(sent.skipped_power_buttons, [light(BUTTON)]);
    assert_eq!(
        script.writes(),
        [["lowlevel", "settempo=0,0", "setaction=0,0,color,1,2,3"]]
    );
    Ok(())
}

#[test]
fn nothing_is_written_after_control_is_turned_off() -> TestResult {
    let (control, script) = control(status("not found", "APIv4"));
    let (permit, chosen) = control.enable()?;

    let message = control.disable().to_string();
    let write = ordinary(&chosen, &[action(Effect::Color, 0, 0)])?;
    let result = control.apply(&permit, &chosen, write);

    assert!(matches!(result, Err(LightWriteError::Off)));
    assert_eq!(script.calls().len(), 1);
    assert!(message.contains("cannot be read back or restored"));
    Ok(())
}

#[test]
fn the_power_warning_names_both_stored_colours() -> TestResult {
    let stored = "Plugged in: #010203. On battery: #040506. The device uses these for charging, \
                  sleep and low battery too. This is saved in the device and stays after a restart.";
    let charging = " While charging, the battery colour can look different on this device.";

    assert_eq!(power_button_warning(&chain(&colours())?, Some(3))?, stored);
    assert_eq!(
        power_button_warning(&chain(&colours())?, Some(4))?,
        format!("{stored}{charging}")
    );
    Ok(())
}

#[test]
fn a_write_that_did_not_finish_is_not_reported_as_sent() -> TestResult {
    let complaint = WROTE.replace("Done.", "setaction: Incorrect arguments\nDone.");
    for answer in [None, Some(complaint.as_str())] {
        let (control, script) = control(status("not found", "APIv4"));
        let (permit, chosen) = control.enable()?;
        script.set_write(answer);
        let write = ordinary(&chosen, &[action(Effect::Color, 0, 0)])?;

        let result = control.apply(&permit, &chosen, write);

        let message = result.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(message.contains("may have partly reached"), "{message}");
    }
    Ok(())
}
