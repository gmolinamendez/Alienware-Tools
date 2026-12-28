//! Edits that live only on screen. Nothing here writes: the types are the ones
//! a later write will take, so the values the user sees are the values sent.

use alien_backend::{effect_refusal, power_button_refusal};
use alien_core::{
    DetectedDevice, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightAddress,
    LightWrite, LightingInventory, Rgb,
};

use super::advice::{NO_POWER_COLOURS, advice};

pub const EFFECTS: [(Effect, &str); 6] = [
    (Effect::Color, "Colour"),
    (Effect::Pulse, "Pulse"),
    (Effect::Morph, "Morph"),
    (Effect::Breath, "Breath"),
    (Effect::Spectrum, "Spectrum"),
    (Effect::Rainbow, "Rainbow"),
];

pub const fn new_action() -> EffectAction {
    EffectAction {
        effect: Effect::Color,
        colour: Rgb {
            red: 255,
            green: 255,
            blue: 255,
        },
        speed: EffectSpeed(0),
        length: EffectLength(0),
    }
}

pub fn effect_name(effect: Effect) -> &'static str {
    EFFECTS
        .iter()
        .find(|(known, _)| *known == effect)
        .map_or("Colour", |(_, name)| name)
}

/// A hardware effect chain being edited. It always holds 1 to 9 actions, and
/// they share one speed and one length, because the tool sends one of each.
#[derive(Clone, Debug)]
pub struct ChainDraft {
    actions: Vec<EffectAction>,
    selected: usize,
}

impl Default for ChainDraft {
    fn default() -> Self {
        Self {
            actions: vec![new_action()],
            selected: 0,
        }
    }
}

impl ChainDraft {
    pub fn len(&self) -> usize {
        self.actions.len()
    }

    pub fn selected_index(&self) -> usize {
        self.selected
    }

    pub fn selected(&self) -> EffectAction {
        self.actions
            .get(self.selected)
            .copied()
            .unwrap_or_else(new_action)
    }

    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.actions.len().saturating_sub(1));
    }

    /// The entries of the menu that chooses the step to edit.
    pub fn menu_entries(&self) -> Vec<String> {
        let count = self.len();
        self.actions
            .iter()
            .enumerate()
            .map(|(index, action)| {
                let name = effect_name(action.effect);
                format!("Step {} of {count}: {name}", index + 1)
            })
            .collect()
    }

    /// Whether speed and length mean anything here. A plain colour has neither;
    /// a value that is set anyway stays visible, so that it can be changed.
    pub fn is_timed(&self) -> bool {
        self.actions.iter().any(|action| {
            action.effect != Effect::Color || action.speed.0 != 0 || action.length.0 != 0
        })
    }

    /// What to say when only the colour is on screen and there is more to the
    /// chain than that colour.
    pub fn hidden_effects(&self) -> Option<String> {
        let count = self.len();
        if count > 1 {
            let shown = self.selected + 1;
            return Some(format!(
                "This zone has {count} effect steps. The colour shown is step {shown}."
            ));
        }
        self.is_timed()
            .then(|| "This zone has an effect. Open Effects to see it.".to_owned())
    }

    pub fn set_speed(&mut self, speed: EffectSpeed) {
        for action in &mut self.actions {
            action.speed = speed;
        }
    }

    pub fn set_length(&mut self, length: EffectLength) {
        for action in &mut self.actions {
            action.length = length;
        }
    }

    pub fn can_add(&self) -> bool {
        self.actions.len() < EffectChain::MAX_ACTIONS
    }

    pub fn can_remove(&self) -> bool {
        self.actions.len() > 1
    }

    /// Adds a copy of the selected action after it and selects the copy.
    pub fn add(&mut self) {
        if self.can_add() {
            let copy = self.selected();
            self.selected += 1;
            self.actions.insert(self.selected, copy);
        }
    }

    pub fn remove(&mut self) {
        if self.can_remove() {
            self.actions.remove(self.selected);
            self.select(self.selected);
        }
    }

    pub fn edit(&mut self, change: impl FnOnce(&mut EffectAction)) {
        if let Some(action) = self.actions.get_mut(self.selected) {
            change(action);
        }
    }
}

/// The power button holds exactly two actions: on AC and on battery.
#[derive(Clone, Copy, Debug)]
pub struct PowerDraft {
    pub ac: EffectAction,
    pub battery: EffectAction,
}

impl Default for PowerDraft {
    fn default() -> Self {
        Self {
            ac: new_action(),
            battery: new_action(),
        }
    }
}

impl PowerDraft {
    pub fn chain(&self) -> Option<EffectChain> {
        EffectChain::new(vec![self.ac, self.battery]).ok()
    }
}

/// Why the zone's chain cannot be applied, naming the first connected device
/// that would refuse it. The device does not say which lights a zone holds, so
/// every connected device is asked.
pub fn zone_refusal(inventory: &LightingInventory, chain: &ChainDraft) -> Option<String> {
    let chain = EffectChain::new(chain.actions.clone()).ok()?;
    let present = inventory.devices.iter().filter(|d| d.is_present());
    first_refusal(present, |version| {
        effect_refusal(&chain, version).map(|refusal| advice(refusal, &chain))
    })
}

/// The devices whose power button would be written.
pub fn power_button_devices(inventory: &LightingInventory) -> Vec<&DetectedDevice> {
    let buttons = power_buttons(inventory);
    inventory
        .devices
        .iter()
        .filter(|device| buttons.iter().any(|light| light.device == device.id()))
        .collect()
}

pub fn power_refusal(devices: &[&DetectedDevice]) -> Option<String> {
    first_refusal(devices.iter().copied(), |version| {
        power_button_refusal(version).map(|_| NO_POWER_COLOURS.to_owned())
    })
}

fn first_refusal<'a>(
    mut devices: impl Iterator<Item = &'a DetectedDevice>,
    advice: impl Fn(Option<u8>) -> Option<String>,
) -> Option<String> {
    devices.find_map(|device| {
        let advice = advice(device.api_version)?;
        Some(format!("{}: {advice}", device.name))
    })
}

/// The connected power-button lights, as the write guard sees them.
pub fn power_buttons(inventory: &LightingInventory) -> Vec<LightAddress> {
    let lights: Vec<LightAddress> = inventory
        .devices
        .iter()
        .filter(|device| device.is_present())
        .flat_map(addresses)
        .collect();
    // The guard skips every power button on a path without a confirmation. It
    // refuses a light it cannot vouch for, and then none is offered.
    ChainDraft::default()
        .actions
        .first()
        .and_then(|&action| EffectChain::new(vec![action]).ok())
        .and_then(|chain| LightWrite::automatic(inventory, &lights, chain).ok())
        .map(|write| write.skipped_power_buttons().to_vec())
        .unwrap_or_default()
}

fn addresses(device: &DetectedDevice) -> impl Iterator<Item = LightAddress> {
    let id = device.id();
    device.lights.iter().map(move |light| LightAddress {
        device: id,
        light: light.id,
    })
}

#[cfg(test)]
mod tests;
