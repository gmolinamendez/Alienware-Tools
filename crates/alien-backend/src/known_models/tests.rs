use alien_core::{
    DeviceId, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightAddress,
    LightWrite, LightingError, Rgb,
};

use super::*;

const MODEL: Option<&str> = Some("Alienware m16 R1");

fn light(id: u8, name: &str) -> DetectedLight {
    DetectedLight {
        id,
        name: name.to_owned(),
        power_button: false,
        indicator: false,
    }
}

fn controller(lights: Vec<DetectedLight>) -> DetectedDevice {
    DetectedDevice {
        index: 0,
        name: "Alienware AW-ELC".to_owned(),
        vendor_id: CONTROLLER.0,
        product_id: CONTROLLER.1,
        api_version: Some(4),
        lights,
    }
}

fn completed(model: Option<&str>, lights: Vec<DetectedLight>) -> LightingInventory {
    let mut inventory = LightingInventory {
        devices: vec![controller(lights)],
        zones: Vec::new(),
        keyboard_not_found: false,
        names_unchecked: false,
    };
    complete(model, &mut inventory);
    inventory
}

fn listed(inventory: &LightingInventory) -> Vec<(u8, &str, bool)> {
    let lights = inventory.devices.iter().flat_map(|device| &device.lights);
    lights
        .map(|light| (light.id, light.name.as_str(), light.power_button))
        .collect()
}

#[test]
fn a_known_model_gets_its_lights_and_a_group_without_the_power_button() {
    // What the old tool's registry gives: one light without a name.
    let inventory = completed(MODEL, vec![light(0, "")]);

    assert_eq!(
        listed(&inventory),
        [
            (0, "Rear ring, bottom", false),
            (1, "Rear ring, top", false),
            (2, "Lid logo", false),
            (3, "Keyboard", false),
            (4, "Power button", true),
        ]
    );
    assert_eq!(inventory.zones.len(), 1);
    assert_eq!(inventory.zones[0].light_count, 4);
    assert!(!inventory.keyboard_not_found);
}

#[test]
fn what_the_user_named_is_kept_and_light_4_becomes_the_power_button() {
    let inventory = completed(MODEL, vec![light(3, "Keys"), light(4, "Mine")]);
    let lights = listed(&inventory);

    assert!(lights.contains(&(3, "Keys", false)));
    assert!(lights.contains(&(4, "Mine", true)));
}

#[test]
fn another_model_gets_nothing_but_the_guard_on_light_4() {
    let inventory = completed(Some("Alienware m18 R1"), vec![light(4, "")]);

    assert_eq!(listed(&inventory), [(4, "", true)]);
    assert!(inventory.zones.is_empty());
    assert!(!inventory.keyboard_not_found);
}

#[test]
fn an_unknown_model_still_guards_light_4() {
    let inventory = completed(None, vec![light(0, ""), light(4, "")]);

    assert_eq!(listed(&inventory), [(0, "", false), (4, "", true)]);
}

#[test]
fn a_per_key_keyboard_has_its_own_mapping() {
    let mut inventory = LightingInventory {
        devices: vec![
            controller(Vec::new()),
            DetectedDevice {
                vendor_id: PER_KEY_KEYBOARD_VENDOR,
                index: 1,
                ..controller(Vec::new())
            },
        ],
        zones: Vec::new(),
        keyboard_not_found: false,
        names_unchecked: false,
    };
    complete(MODEL, &mut inventory);

    assert!(!inventory.keyboard_not_found);
    let controller = &inventory.devices[0].lights;
    assert!(controller.iter().all(|light| light.id != 3));
    assert!(inventory.devices[1].lights.is_empty());
}

#[test]
fn light_4_is_never_an_ordinary_write_and_an_unlisted_light_is_refused() -> Result<(), LightingError>
{
    let inventory = completed(MODEL, vec![light(0, ""), light(4, "")]);
    let address = |light| LightAddress {
        device: DeviceId {
            vendor_id: CONTROLLER.0,
            product_id: CONTROLLER.1,
        },
        light,
    };
    let white = EffectAction {
        effect: Effect::Color,
        speed: EffectSpeed(0),
        length: EffectLength(0),
        colour: Rgb {
            red: 255,
            green: 255,
            blue: 255,
        },
    };
    let chain = EffectChain::new(vec![white])?;

    let write = LightWrite::automatic(&inventory, &[address(4)], chain.clone())?;
    assert!(write.targets().is_empty());
    assert_eq!(write.skipped_power_buttons(), [address(4)]);
    assert_eq!(
        LightWrite::automatic(&inventory, &[address(5)], chain),
        Err(LightingError::UnknownLight(address(5)))
    );
    Ok(())
}

#[test]
fn names_from_the_table_are_marked_unchecked() {
    let named = |id| light(id, "Mine");

    assert!(completed(MODEL, vec![light(0, "")]).names_unchecked);
    // Only the power button is left to name, and that one is certain.
    let all_named = vec![named(0), named(1), named(2), named(3)];
    assert!(!completed(MODEL, all_named).names_unchecked);
    assert!(!completed(None, vec![light(0, "")]).names_unchecked);
}

#[test]
fn an_absent_controller_gets_no_lights_no_group_and_no_keyboard_note() {
    let mut inventory = LightingInventory {
        devices: vec![DetectedDevice {
            api_version: None,
            ..controller(Vec::new())
        }],
        zones: Vec::new(),
        keyboard_not_found: false,
        names_unchecked: false,
    };

    complete(MODEL, &mut inventory);

    assert!(inventory.devices[0].lights.is_empty());
    assert!(inventory.zones.is_empty());
    assert!(!inventory.keyboard_not_found && !inventory.names_unchecked);
}
