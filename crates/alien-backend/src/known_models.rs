//! Lights of known models that the registry may not list, so that the status
//! read does not report them. Source: `alienrgb-gui/Mappings/devices.csv`,
//! section "Alienware m16R1". That list comes from units with a per-key
//! keyboard. On a one-zone unit the owner confirmed the lid logo and the rear
//! ring. Ring bottom and ring top were not told apart. The keyboard is light 3
//! there, by a live test on 2026-12-29; that light is not in the list.

use alien_core::{DetectedDevice, DetectedLight, DetectedZone, LightingInventory};

#[cfg(test)]
mod tests;

/// The AW-ELC light controller.
const CONTROLLER: (u16, u16) = (0x187C, 0x0551);
/// The maker of the per-key keyboards, which are light devices of their own.
const PER_KEY_KEYBOARD_VENDOR: u16 = 0x0D62;
/// Light 4 of this controller is the power button in every model of the list
/// that has one, so it is one here, whatever the model and the registry say.
const POWER_BUTTON: u8 = 4;

struct KnownModel {
    /// As Windows reports it. Spaces and letter case do not count.
    name: &'static str,
    /// Light number, name and whether it is the power button.
    lights: &'static [(u8, &'static str, bool)],
    /// The controller's light for a one-zone keyboard. A per-key keyboard is a
    /// light device of its own.
    one_zone_keyboard: (u8, &'static str, bool),
}

const KNOWN_MODELS: &[KnownModel] = &[KnownModel {
    name: "Alienware m16 R1",
    lights: &[
        // "Tron Bottom", "Tron Top", "Logo" and "Power Button" in the list.
        (0, "Rear ring, bottom", false),
        (1, "Rear ring, top", false),
        (2, "Lid logo", false),
        (POWER_BUTTON, "Power button", true),
    ],
    one_zone_keyboard: (3, "Keyboard", false),
}];

/// Adds the names and lights of a known model to what the status read reports,
/// while its controller is connected.
/// A name the user gave is kept, and a power-button flag is never removed.
/// Light 4 of this controller is guarded on every model, known or not.
pub(crate) fn complete(model: Option<&str>, inventory: &mut LightingInventory) {
    flag_power_buttons(inventory);
    let known = model.and_then(|model| KNOWN_MODELS.iter().find(|k| same(k.name, model)));
    let Some(known) = known else {
        return;
    };
    let per_key = inventory
        .devices
        .iter()
        .any(|device| device.vendor_id == PER_KEY_KEYBOARD_VENDOR);
    let keyboard = (!per_key).then_some(known.one_zone_keyboard);
    let mut found = false;
    let controllers = inventory
        .devices
        .iter_mut()
        .filter(|d| is_light_controller(d));
    for device in controllers.filter(|device| device.is_present()) {
        found = true;
        let lights = known.lights.iter().copied().chain(keyboard);
        inventory.names_unchecked |= add_lights(lights, device);
    }
    if !found {
        return;
    }
    if inventory.zones.is_empty() {
        let lights = inventory.devices.iter().flat_map(|device| &device.lights);
        let ordinary = lights.filter(|light| !light.power_button).count();
        inventory.zones.push(DetectedZone {
            id: DetectedZone::ALL_LIGHTS,
            name: "All lights".to_owned(),
            light_count: ordinary,
        });
    }
}

fn same(known: &str, reported: &str) -> bool {
    let letters = |name: &str| {
        let letters = name.chars().filter(|c| !c.is_whitespace());
        letters.map(|c| c.to_ascii_lowercase()).collect::<String>()
    };
    letters(known) == letters(reported)
}

/// Whether this is the light controller whose power button is known.
pub fn is_light_controller(device: &DetectedDevice) -> bool {
    (device.vendor_id, device.product_id) == CONTROLLER
}

/// Whether an ordinary light got its name from the table.
fn add_lights(
    known: impl Iterator<Item = (u8, &'static str, bool)>,
    device: &mut DetectedDevice,
) -> bool {
    let mut named = false;
    for (id, name, power_button) in known {
        match device.lights.iter_mut().find(|light| light.id == id) {
            Some(light) => {
                if light.name.trim().is_empty() {
                    named |= !power_button;
                    name.clone_into(&mut light.name);
                }
                light.power_button |= power_button;
            }
            None => {
                named |= !power_button;
                device.lights.push(DetectedLight {
                    id,
                    name: name.to_owned(),
                    power_button,
                    indicator: false,
                });
            }
        }
    }
    device.lights.sort_by_key(|light| light.id);
    named
}

fn flag_power_buttons(inventory: &mut LightingInventory) {
    for device in inventory
        .devices
        .iter_mut()
        .filter(|d| is_light_controller(d))
    {
        for light in device.lights.iter_mut().filter(|l| l.id == POWER_BUTTON) {
            light.power_button = true;
        }
    }
}
