//! Edits that live only on screen. Nothing here writes: the types are the ones
//! a later write will take, so the values the user sees are the values sent.

use alien_core::{
    DetectedDevice, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightAddress,
    LightWrite, LightingInventory, Rgb,
};

pub const EFFECTS: [(Effect, &str); 6] = [
    (Effect::Color, "Colour"),
    (Effect::Pulse, "Pulse"),
    (Effect::Morph, "Morph"),
    (Effect::Breath, "Breath"),
    (Effect::Spectrum, "Spectrum"),
    (Effect::Rainbow, "Rainbow"),
];

pub const GAUGES: [&str; 6] = [
    "Off",
    "Horizontal",
    "Vertical",
    "Diagonal (left)",
    "Diagonal (right)",
    "Radial",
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

/// A hardware effect chain being edited. It always holds 1 to 9 actions.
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

    /// What a screen reader says for the button of one action.
    pub fn action_label(&self, index: usize) -> String {
        let effect = self
            .actions
            .get(index)
            .map_or_else(|| new_action().effect, |action| action.effect);
        format!(
            "Action {} of {}, {}",
            index + 1,
            self.len(),
            effect_name(effect)
        )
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

/// What one zone shows while it is edited.
#[derive(Clone, Debug, Default)]
pub struct ZoneDraft {
    pub chain: ChainDraft,
    pub gauge: usize,
    pub reverse: bool,
    pub gradient: bool,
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
    /// One line per value that a confirmation has to name.
    pub fn changes(&self) -> [String; 2] {
        [("On AC", self.ac), ("On battery", self.battery)].map(|(source, action)| {
            let Rgb { red, green, blue } = action.colour;
            format!(
                "{source}: unknown → {} #{red:02X}{green:02X}{blue:02X}",
                effect_name(action.effect)
            )
        })
    }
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
mod tests {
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
    fn action_buttons_say_their_position_and_effect() {
        let mut chain = ChainDraft::default();
        chain.add();
        chain.edit(|action| action.effect = Effect::Pulse);
        assert_eq!(chain.action_label(0), "Action 1 of 2, Colour");
        assert_eq!(chain.action_label(1), "Action 2 of 2, Pulse");
    }

    #[test]
    fn power_draft_names_both_exact_values() {
        let mut power = PowerDraft::default();
        power.battery.effect = Effect::Pulse;
        power.battery.colour = Rgb {
            red: 1,
            green: 2,
            blue: 171,
        };

        assert_eq!(
            power.changes(),
            [
                "On AC: unknown → Colour #FFFFFF",
                "On battery: unknown → Pulse #0102AB"
            ]
        );
    }

    #[test]
    fn only_connected_power_button_lights_are_offered() {
        let inventory = |api_version| LightingInventory {
            devices: vec![device(api_version)],
            zones: Vec::new(),
            keyboard_not_found: false,
        };

        let offered = power_buttons(&inventory(Some(4)));
        assert_eq!(offered.iter().map(|a| a.light).collect::<Vec<_>>(), [1]);
        assert!(power_buttons(&inventory(None)).is_empty());
    }
}
