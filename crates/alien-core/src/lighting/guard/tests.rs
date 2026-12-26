use super::*;
use crate::{
    DetectedDevice, DetectedLight, DeviceId, Effect, EffectAction, EffectLength, EffectSpeed, Rgb,
};

const DEVICE: DeviceId = DeviceId {
    vendor_id: 0x187c,
    product_id: 0x0550,
};
const RING: LightAddress = LightAddress {
    device: DEVICE,
    light: 0,
};
const POWER: LightAddress = LightAddress {
    device: DEVICE,
    light: 1,
};

fn inventory(api_version: Option<u8>) -> LightingInventory {
    let light = |id, power_button| DetectedLight {
        id,
        name: String::new(),
        power_button,
        indicator: false,
    };
    LightingInventory {
        devices: vec![DetectedDevice {
            index: 0,
            name: String::new(),
            vendor_id: DEVICE.vendor_id,
            product_id: DEVICE.product_id,
            api_version,
            lights: vec![light(RING.light, false), light(POWER.light, true)],
        }],
        zones: Vec::new(),
    }
}

fn chain(length: usize) -> Result<EffectChain, LightingError> {
    let action = EffectAction {
        effect: Effect::Color,
        colour: Rgb {
            red: 255,
            green: 0,
            blue: 0,
        },
        speed: EffectSpeed(5),
        length: EffectLength(5),
    };
    EffectChain::new(vec![action; length])
}

fn automatic(selection: LightSelection<'_>, length: usize) -> Result<LightWrite, LightingError> {
    LightWrite::automatic(&inventory(Some(4)), selection, chain(length)?)
}

fn confirmed(
    selection: LightSelection<'_>,
    length: usize,
    named: &[LightAddress],
) -> Result<LightWrite, LightingError> {
    let confirmation = PowerButtonConfirmation::for_lights(named.to_vec());
    LightWrite::confirmed(&inventory(Some(4)), selection, chain(length)?, confirmation)
}

#[test]
fn automatic_write_skips_and_reports_the_power_button() -> Result<(), LightingError> {
    let write = automatic(LightSelection::Zone(&[RING, POWER]), 2)?;
    assert_eq!(write.targets(), [RING]);
    assert_eq!(write.skipped_power_buttons(), [POWER]);
    Ok(())
}

#[test]
fn confirmed_write_includes_the_named_power_button() -> Result<(), LightingError> {
    let write = confirmed(LightSelection::Zone(&[RING, POWER]), 2, &[POWER])?;
    assert_eq!(write.targets(), [RING, POWER]);
    assert_eq!(write.skipped_power_buttons(), []);
    Ok(())
}

#[test]
fn confirmation_of_another_light_does_not_cover_the_power_button() -> Result<(), LightingError> {
    let write = confirmed(LightSelection::Lights(&[POWER]), 2, &[RING])?;
    assert_eq!(write.targets(), []);
    assert_eq!(write.skipped_power_buttons(), [POWER]);
    Ok(())
}

#[test]
fn power_button_zone_takes_exactly_2_actions() {
    let zone = LightSelection::Zone(&[RING, POWER]);
    for length in [1, 3] {
        let refused = Err(LightingError::PowerButtonChainLength(length));
        assert_eq!(automatic(zone, length), refused);
    }
}

#[test]
fn power_button_outside_a_zone_takes_exactly_2_actions_when_written() {
    let lights = LightSelection::Lights(&[RING, POWER]);
    assert_eq!(
        confirmed(lights, 1, &[POWER]),
        Err(LightingError::PowerButtonChainLength(1))
    );
    assert!(automatic(lights, 1).is_ok());
}

#[test]
fn unknown_light_is_refused() {
    let unknown = LightAddress {
        device: DEVICE,
        light: 9,
    };
    assert_eq!(
        automatic(LightSelection::Lights(&[RING, unknown]), 1),
        Err(LightingError::UnknownLight(unknown))
    );
}

#[test]
fn disconnected_device_is_refused() -> Result<(), LightingError> {
    let selection = LightSelection::Lights(&[RING]);
    assert_eq!(
        LightWrite::automatic(&inventory(None), selection, chain(1)?),
        Err(LightingError::DeviceNotConnected(DEVICE))
    );
    Ok(())
}

#[test]
fn flag_on_either_of_two_identical_devices_counts() -> Result<(), LightingError> {
    let mut inventory = inventory(Some(4));
    let mut twin = inventory.devices[0].clone();
    twin.lights[1].power_button = false;
    inventory.devices.push(twin);

    let write = LightWrite::automatic(&inventory, LightSelection::Lights(&[POWER]), chain(1)?)?;
    assert_eq!(write.skipped_power_buttons(), [POWER]);
    Ok(())
}
