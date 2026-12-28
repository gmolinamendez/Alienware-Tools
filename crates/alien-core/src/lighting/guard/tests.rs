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
        keyboard_not_found: false,
        names_unchecked: false,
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

fn automatic(lights: &[LightAddress], length: usize) -> Result<LightWrite, LightingError> {
    LightWrite::automatic(&inventory(Some(4)), lights, chain(length)?)
}

fn confirmed(
    lights: &[LightAddress],
    length: usize,
    named: &[LightAddress],
) -> Result<LightWrite, LightingError> {
    let confirmation = PowerButtonConfirmation::new(named.to_vec(), chain(length)?)?;
    LightWrite::confirmed(&inventory(Some(4)), lights, chain(length)?, confirmation)
}

#[test]
fn automatic_write_skips_and_reports_the_power_button() -> Result<(), LightingError> {
    for length in [1, 2, 3] {
        let write = automatic(&[RING, POWER], length)?;
        assert_eq!(write.targets(), [RING]);
        assert_eq!(write.power_buttons(), []);
        assert_eq!(write.skipped_power_buttons(), [POWER]);
    }
    Ok(())
}

#[test]
fn confirmed_write_lists_the_named_power_button_apart() -> Result<(), LightingError> {
    let write = confirmed(&[RING, POWER], 2, &[POWER])?;
    assert_eq!(write.targets(), [RING]);
    assert_eq!(write.power_buttons(), [POWER]);
    assert_eq!(write.skipped_power_buttons(), []);
    Ok(())
}

#[test]
fn confirmation_of_another_light_does_not_cover_the_power_button() -> Result<(), LightingError> {
    let write = confirmed(&[POWER], 2, &[RING])?;
    assert_eq!(write.power_buttons(), []);
    assert_eq!(write.skipped_power_buttons(), [POWER]);
    Ok(())
}

#[test]
fn only_a_2_action_chain_can_be_confirmed() -> Result<(), LightingError> {
    for length in [1, 3] {
        let refused = PowerButtonConfirmation::new(vec![POWER], chain(length)?);
        assert_eq!(
            refused.map(drop),
            Err(LightingError::PowerButtonChainLength(length))
        );
    }
    Ok(())
}

#[test]
fn a_changed_chain_is_not_covered_by_the_confirmation() -> Result<(), LightingError> {
    let agreed = chain(2)?;
    let mut actions = agreed.actions().to_vec();
    for action in &mut actions {
        action.colour.blue = 255;
    }
    let changed = EffectChain::new(actions)?;
    let confirmation = PowerButtonConfirmation::new(vec![POWER], agreed)?;

    let write = LightWrite::confirmed(&inventory(Some(4)), &[POWER], changed, confirmation);

    assert_eq!(write, Err(LightingError::ChainNotConfirmed));
    Ok(())
}

#[test]
fn unknown_light_is_refused() {
    let unknown = LightAddress {
        device: DEVICE,
        light: 9,
    };
    assert_eq!(
        automatic(&[RING, unknown], 1),
        Err(LightingError::UnknownLight(unknown))
    );
}

#[test]
fn disconnected_device_is_refused() -> Result<(), LightingError> {
    assert_eq!(
        LightWrite::automatic(&inventory(None), &[RING], chain(1)?),
        Err(LightingError::DeviceNotConnected(DEVICE))
    );
    Ok(())
}

#[test]
fn flag_on_either_of_two_identical_devices_counts() -> Result<(), LightingError> {
    let mut inventory = inventory(Some(4));
    let mut twins = inventory.devices.clone();
    for light in twins.iter_mut().flat_map(|twin| &mut twin.lights) {
        light.power_button = false;
    }
    inventory.devices.append(&mut twins);

    let write = LightWrite::automatic(&inventory, &[POWER], chain(1)?)?;
    assert_eq!(write.skipped_power_buttons(), [POWER]);
    Ok(())
}
