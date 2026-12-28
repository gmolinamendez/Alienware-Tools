//! What must never reach the tool.

use alien_core::{Effect, LightWrite};

use super::*;

/// Enables control and tries one ordinary write.
fn try_effects(api: &str, actions: &[EffectAction]) -> Result<bool, Box<dyn std::error::Error>> {
    let (control, script) = control(status("not found", api));
    let (permit, chosen) = control.enable()?;
    // What a page is told beforehand is what a write does.
    let version = api.trim_start_matches("APIv").parse()?;
    let refusal = effect_refusal(&chain(actions)?, Some(version));
    let result = control.apply(&permit, &chosen, ordinary(&chosen, actions)?);
    assert_eq!(result.is_ok(), script.writes().len() == 1, "{result:?}");
    assert_eq!(refusal.is_none(), result.is_ok(), "{api} {actions:?}");
    Ok(result.is_ok())
}

#[test]
fn changed_or_absent_devices_stop_the_write() -> TestResult {
    let (control, script) = control(status("not found", "APIv4"));
    let (permit, chosen) = control.enable()?;
    let colour = [action(Effect::Color, 0, 0)];

    script.set_status(status("not found", "APIv5"));
    let changed = control.apply(&permit, &chosen, ordinary(&chosen, &colour)?);

    script.set_status(status("not found", "APIv4").replace(
        "0 zones:",
        "Device #1 - Gone, VID#6268, PID#9, Inactive, 0 lights (inactive)\n0 zones:",
    ));
    let (permit, chosen) = control.enable()?;
    let gone = control.apply(&permit, &chosen, ordinary(&chosen, &colour)?);

    for (result, part) in [(changed, "changed since"), (gone, "not connected")] {
        let message = result.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(message.contains(part), "{message}");
    }
    assert!(script.writes().is_empty());
    Ok(())
}

#[test]
fn two_devices_with_one_identity_are_refused() -> TestResult {
    let twins = status("not found", "APIv4").replace(
        "0 zones:",
        "Device #1 - Twin, VID#6268, PID#1360, APIv4, 1 lights\n  \
         Light ID#0 - Rear Ring\n0 zones:",
    );
    let (control, script) = control(twins);
    let (permit, chosen) = control.enable()?;

    let write = ordinary(&chosen, &[action(Effect::Color, 0, 0)])?;
    let result = control.apply(&permit, &chosen, write);

    assert!(matches!(result, Err(LightWriteError::Refused(_))));
    assert!(script.writes().is_empty());
    Ok(())
}

#[test]
fn a_write_built_from_older_flags_is_refused() -> TestResult {
    let (control, script) = control(status("not found", "APIv4"));
    let (permit, chosen) = control.enable()?;
    let mut old = chosen.clone();
    for light in old.devices.iter_mut().flat_map(|d| &mut d.lights) {
        light.power_button = false;
    }
    let lights = [light(BUTTON)];
    let write = LightWrite::automatic(&old, &lights, chain(&[action(Effect::Color, 0, 0)])?)?;

    let result = control.apply(&permit, &chosen, write);

    assert!(matches!(result, Err(LightWriteError::Refused(_))));
    assert!(script.writes().is_empty());
    Ok(())
}

#[test]
fn ordinary_and_power_writes_do_not_mix() -> TestResult {
    let (control, script) = control(status("not found", "APIv4"));
    let (permit, chosen) = control.enable()?;

    let as_ordinary = control.apply(&permit, &chosen, power(&chosen, &[BUTTON], &colours())?);
    let mixed = power(&chosen, &[RING, BUTTON], &colours())?;
    let as_power = control.apply_power_button(&permit, &chosen, mixed);
    // A chain this device takes, so that only the button can refuse it.
    let pulses = [action(Effect::Pulse, 0, 0); 2];
    let mixed = power(&chosen, &[RING, BUTTON], &pulses)?;
    let button_as_ordinary = control.apply(&permit, &chosen, mixed);
    let only_button = LightWrite::automatic(&chosen, &[light(BUTTON)], chain(&colours())?)?;
    let nothing_left = control.apply(&permit, &chosen, only_button);

    let results = [as_ordinary, as_power, button_as_ordinary, nothing_left];
    for result in results {
        assert!(matches!(result, Err(LightWriteError::Refused(_))));
    }
    assert!(script.writes().is_empty());
    Ok(())
}

#[test]
fn a_timing_the_tool_cannot_send_is_refused() -> TestResult {
    let pulse = action(Effect::Pulse, 7, 5);
    assert!(try_effects("APIv4", &[pulse, pulse])?);
    assert!(!try_effects("APIv4", &[action(Effect::Pulse, 7, 6)])?);
    assert!(!try_effects(
        "APIv4",
        &[pulse, action(Effect::Pulse, 8, 5)]
    )?);
    assert!(!try_effects(
        "APIv4",
        &[pulse, action(Effect::Pulse, 7, 4)]
    )?);
    Ok(())
}

#[test]
fn a_chain_the_device_would_cut_is_refused() -> TestResult {
    let colour = action(Effect::Color, 0, 0);
    let pulse = action(Effect::Pulse, 0, 0);
    let morph = action(Effect::Morph, 0, 0);
    let breath = action(Effect::Breath, 0, 0);
    let spectrum = action(Effect::Spectrum, 0, 0);
    let rainbow = action(Effect::Rainbow, 0, 0);
    let timed = action(Effect::Pulse, 1, 1);
    let timed_colour = action(Effect::Color, 1, 1);
    let cases: [(&str, &[EffectAction], bool); 26] = [
        ("APIv4", &[colour], true),
        ("APIv4", &[timed_colour], false),
        ("APIv4", &[colour, pulse], false),
        ("APIv4", &[pulse, colour, morph], true),
        ("APIv4", &[pulse, pulse, pulse, pulse], false),
        ("APIv4", &[pulse; 8], false),
        ("APIv5", &[colour], true),
        ("APIv5", &[timed_colour], false),
        ("APIv5", &[pulse], false),
        ("APIv3", &[colour], false),
        ("APIv3", &[pulse, pulse], true),
        ("APIv3", &[breath], true),
        ("APIv3", &[breath, breath], false),
        ("APIv3", &[spectrum], false),
        ("APIv3", &[rainbow], false),
        ("APIv3", &[pulse, pulse, pulse], false),
        ("APIv2", &[pulse], false),
        ("APIv6", &[colour], false),
        ("APIv7", &[breath, breath, breath], true),
        ("APIv7", &[timed], false),
        ("APIv8", &[breath, breath], true),
        ("APIv8", &[breath, breath, breath], false),
        ("APIv8", &[colour, colour], false),
        ("APIv8", &[pulse, morph], false),
        ("APIv9", &[colour], false),
        ("APIv0", &[colour], false),
    ];
    for (api, actions, sent) in cases {
        assert_eq!(try_effects(api, actions)?, sent, "{api} {actions:?}");
    }
    Ok(())
}

#[test]
fn the_power_button_takes_plain_colours_on_old_protocols_only() -> TestResult {
    let [plugged_in, _] = colours();
    for actions in [
        [plugged_in, action(Effect::Pulse, 0, 0)],
        [plugged_in, action(Effect::Color, 1, 0)],
        [action(Effect::Color, 0, 1), plugged_in],
    ] {
        assert!(power_button_warning(&chain(&actions)?, Some(4)).is_err());
        let (control, script) = control(status("not found", "APIv4"));
        let (permit, chosen) = control.enable()?;
        let write = power(&chosen, &[BUTTON], &actions)?;
        assert!(control.apply_power_button(&permit, &chosen, write).is_err());
        assert!(script.writes().is_empty());
    }

    assert_eq!(power_button_refusal(Some(4)), None);
    for (api, version) in [("APIv2", 2), ("APIv5", 5)] {
        assert!(power_button_refusal(Some(version)).is_some());
        let (control, script) = control(status("not found", api));
        let (permit, chosen) = control.enable()?;
        let write = power(&chosen, &[BUTTON], &colours())?;
        assert!(control.apply_power_button(&permit, &chosen, write).is_err());
        assert!(script.writes().is_empty());
    }
    Ok(())
}
