//! The guard: a power-button light is written only when a confirmation names it
//! (docs/architecture/ui-design-system.md, section 6). The vendor tool does not
//! guard zone or single-light writes (alienrgb-cli/alienrgb-cli.cpp:164-230).

use super::{EffectChain, LightAddress, LightingError};
use crate::LightingInventory;

#[cfg(test)]
mod tests;

/// The user's confirmation of one effect chain on the named power-button
/// lights. The device stores this write. Build it only from that action's own
/// confirmation dialog. It is used up by one write.
#[derive(Debug)]
pub struct PowerButtonConfirmation {
    lights: Vec<LightAddress>,
    chain: EffectChain,
}

impl PowerButtonConfirmation {
    /// Refuses a chain that does not hold exactly 2 actions.
    pub fn new(lights: Vec<LightAddress>, chain: EffectChain) -> Result<Self, LightingError> {
        let length = chain.actions().len();
        if length != EffectChain::POWER_BUTTON_ACTIONS {
            return Err(LightingError::PowerButtonChainLength(length));
        }
        Ok(Self { lights, chain })
    }
}

/// A light write that has passed the guard. It lists single lights, never a
/// zone, so that a writer cannot reach a skipped light through its zone. Zone
/// writes pass the zone's members.
///
/// A writer must also make no low-level write while any registered device is
/// absent, because the vendor tool can crash then. That is not checked here.
#[derive(Debug, PartialEq, Eq)]
pub struct LightWrite {
    chain: EffectChain,
    targets: Vec<LightAddress>,
    power_buttons: Vec<LightAddress>,
    skipped_power_buttons: Vec<LightAddress>,
}

impl LightWrite {
    /// For every path without its own confirmation: skips all power-button
    /// lights and writes the rest.
    pub fn automatic(
        inventory: &LightingInventory,
        lights: &[LightAddress],
        chain: EffectChain,
    ) -> Result<Self, LightingError> {
        Self::guarded(inventory, lights, chain, &[])
    }

    /// Includes the selected power-button lights that the confirmation names.
    /// Refuses a chain other than the confirmed one.
    pub fn confirmed(
        inventory: &LightingInventory,
        lights: &[LightAddress],
        chain: EffectChain,
        confirmation: PowerButtonConfirmation,
    ) -> Result<Self, LightingError> {
        if chain != confirmation.chain {
            return Err(LightingError::ChainNotConfirmed);
        }
        Self::guarded(inventory, lights, chain, &confirmation.lights)
    }

    pub fn chain(&self) -> &EffectChain {
        &self.chain
    }

    /// The ordinary lights to write.
    pub fn targets(&self) -> &[LightAddress] {
        &self.targets
    }

    /// The confirmed power-button lights. Writing these is persistent.
    pub fn power_buttons(&self) -> &[LightAddress] {
        &self.power_buttons
    }

    pub fn skipped_power_buttons(&self) -> &[LightAddress] {
        &self.skipped_power_buttons
    }

    /// Refuses the whole write if any selected light is unknown or not connected.
    fn guarded(
        inventory: &LightingInventory,
        lights: &[LightAddress],
        chain: EffectChain,
        confirmed: &[LightAddress],
    ) -> Result<Self, LightingError> {
        let mut targets = Vec::new();
        let mut power_buttons = Vec::new();
        let mut skipped_power_buttons = Vec::new();

        for &address in lights {
            let list = if !is_power_button(inventory, address)? {
                &mut targets
            } else if confirmed.contains(&address) {
                &mut power_buttons
            } else {
                &mut skipped_power_buttons
            };
            if !list.contains(&address) {
                list.push(address);
            }
        }

        Ok(Self {
            chain,
            targets,
            power_buttons,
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
