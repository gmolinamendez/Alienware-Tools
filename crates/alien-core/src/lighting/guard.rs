//! The guard: a power-button light is written only when a confirmation names it
//! (docs/architecture/ui-design-system.md, section 6). The vendor tool does not
//! guard zone or single-light writes (alienrgb-cli/alienrgb-cli.cpp:164-230).

use super::{EffectChain, LightAddress, LightingError};
use crate::LightingInventory;

#[cfg(test)]
mod tests;

/// The lights a write is meant for.
#[derive(Debug, Clone, Copy)]
pub enum LightSelection<'a> {
    /// The members of one zone. A zone holding a power button takes a 2-action chain.
    Zone(&'a [LightAddress]),
    Lights(&'a [LightAddress]),
}

/// The user's confirmation of the named power-button lights. Build it only from
/// that action's own confirmation dialog. It is used up by one write.
#[derive(Debug)]
pub struct PowerButtonConfirmation(Vec<LightAddress>);

impl PowerButtonConfirmation {
    pub fn for_lights(lights: Vec<LightAddress>) -> Self {
        Self(lights)
    }
}

/// A light write that has passed the guard. Its targets are single lights, never
/// a zone, so that a writer cannot reach a skipped light through its zone.
#[derive(Debug, PartialEq, Eq)]
pub struct LightWrite {
    chain: EffectChain,
    targets: Vec<LightAddress>,
    skipped_power_buttons: Vec<LightAddress>,
}

impl LightWrite {
    /// For every path without its own confirmation: skips all power-button lights.
    pub fn automatic(
        inventory: &LightingInventory,
        selection: LightSelection<'_>,
        chain: EffectChain,
    ) -> Result<Self, LightingError> {
        Self::guarded(inventory, selection, chain, &[])
    }

    /// Includes the selected power-button lights that the confirmation names.
    pub fn confirmed(
        inventory: &LightingInventory,
        selection: LightSelection<'_>,
        chain: EffectChain,
        confirmation: PowerButtonConfirmation,
    ) -> Result<Self, LightingError> {
        Self::guarded(inventory, selection, chain, &confirmation.0)
    }

    pub fn chain(&self) -> &EffectChain {
        &self.chain
    }

    pub fn targets(&self) -> &[LightAddress] {
        &self.targets
    }

    pub fn skipped_power_buttons(&self) -> &[LightAddress] {
        &self.skipped_power_buttons
    }

    /// Refuses the whole write if any selected light is unknown or not connected.
    fn guarded(
        inventory: &LightingInventory,
        selection: LightSelection<'_>,
        chain: EffectChain,
        confirmed: &[LightAddress],
    ) -> Result<Self, LightingError> {
        let (lights, is_zone) = match selection {
            LightSelection::Zone(lights) => (lights, true),
            LightSelection::Lights(lights) => (lights, false),
        };
        let mut targets = Vec::new();
        let mut skipped_power_buttons = Vec::new();
        let mut needs_power_chain = false;

        for &address in lights {
            let power_button = is_power_button(inventory, address)?;
            let allowed = !power_button || confirmed.contains(&address);
            needs_power_chain |= power_button && (is_zone || allowed);
            let list = if allowed {
                &mut targets
            } else {
                &mut skipped_power_buttons
            };
            if !list.contains(&address) {
                list.push(address);
            }
        }

        let length = chain.actions().len();
        if needs_power_chain && length != EffectChain::POWER_BUTTON_ACTIONS {
            return Err(LightingError::PowerButtonChainLength(length));
        }
        Ok(Self {
            chain,
            targets,
            skipped_power_buttons,
        })
    }
}

/// Devices with the same identity cannot be told apart, so a flag on any of them
/// counts and all of them must be connected.
fn is_power_button(
    inventory: &LightingInventory,
    address: LightAddress,
) -> Result<bool, LightingError> {
    let mut found = None;
    for device in inventory
        .devices
        .iter()
        .filter(|d| d.id() == address.device)
    {
        if !device.is_present() {
            return Err(LightingError::DeviceNotConnected(address.device));
        }
        for light in device.lights.iter().filter(|l| l.id == address.light) {
            found = Some(found.unwrap_or(false) || light.power_button);
        }
    }
    found.ok_or(LightingError::UnknownLight(address))
}
