use alien_core::DetectedLight;

use super::*;

fn device(api_version: Option<u8>) -> DetectedDevice {
    let light = |id, power_button| DetectedLight {
        id,
        name: String::new(),
        power_button,
        indicator: false,
    };
    DetectedDevice {
        index: 0,
        name: String::new(),
        vendor_id: 0x187c,
        product_id: 0x0550,
        api_version,
        lights: vec![light(0, false), light(1, true)],
    }
}

#[test]
fn chain_stays_between_1_and_9_actions() {
    let mut chain = ChainDraft::default();
    chain.remove();
    assert_eq!(chain.len(), 1);
    for _ in 0..20 {
        chain.add();
    }
    assert_eq!((chain.len(), chain.selected_index()), (9, 8));
    chain.remove();
    assert_eq!((chain.len(), chain.selected_index()), (8, 7));
}

#[test]
fn the_menu_names_each_step_by_position_and_effect() {
    let mut chain = ChainDraft::default();
    chain.add();
    chain.edit(|action| action.effect = Effect::Pulse);
    assert_eq!(
        chain.menu_entries(),
        ["Step 1 of 2: Colour", "Step 2 of 2: Pulse"]
    );
}

#[test]
fn one_speed_and_length_hold_for_the_whole_chain() {
    let mut chain = ChainDraft::default();
    assert!(!chain.is_timed());
    chain.add();
    chain.set_speed(EffectSpeed(7));
    chain.set_length(EffectLength(3));
    chain.add();

    assert!(chain.is_timed());
    for action in &chain.actions {
        assert_eq!((action.speed.0, action.length.0), (7, 3));
    }
}

#[test]
fn a_refusal_names_the_connected_device_that_refuses() {
    let inventory = |api_version| LightingInventory {
        devices: vec![DetectedDevice {
            name: "Keyboard".to_owned(),
            ..device(api_version)
        }],
        zones: Vec::new(),
        keyboard_not_found: false,
        names_unchecked: false,
    };
    let chain = ChainDraft::default();

    assert_eq!(zone_refusal(&inventory(Some(4)), &chain), None);
    assert_eq!(zone_refusal(&inventory(None), &chain), None);
    assert_eq!(
        zone_refusal(&inventory(Some(6)), &chain).as_deref(),
        Some(
            "Keyboard: single lights cannot be chosen on this device, so it cannot be changed here."
        )
    );
}

#[test]
fn only_connected_power_button_lights_are_offered() {
    let inventory = |api_version| LightingInventory {
        devices: vec![device(api_version)],
        zones: Vec::new(),
        keyboard_not_found: false,
        names_unchecked: false,
    };

    let offered = power_buttons(&inventory(Some(4)));
    assert_eq!(offered.iter().map(|a| a.light).collect::<Vec<_>>(), [1]);
    assert!(power_buttons(&inventory(None)).is_empty());
}

#[test]
fn anything_beyond_one_colour_is_announced_while_effects_are_closed() {
    let mut chain = ChainDraft::default();
    assert_eq!(chain.hidden_effects(), None);

    chain.edit(|action| action.effect = Effect::Pulse);
    assert!(chain.hidden_effects().is_some());

    chain.add();
    let text = chain.hidden_effects().unwrap_or_default();
    assert!(
        text.contains("2 effect steps") && text.contains("step 2"),
        "{text}"
    );
}
