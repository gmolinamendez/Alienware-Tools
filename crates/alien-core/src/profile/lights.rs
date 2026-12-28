//! The lighting a profile holds: one hardware effect chain per light.

use super::ProfileError;
use crate::{EffectChain, LightAddress, LightingInventory};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LightSetting {
    pub light: LightAddress,
    pub chain: EffectChain,
}

/// A saved file cannot show which light is a power button, and may have been
/// edited. So apply these only through [`LightWrite::automatic`], which skips
/// power buttons.
///
/// [`LightWrite::automatic`]: crate::LightWrite::automatic
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileLights(Vec<LightSetting>);

impl ProfileLights {
    /// For lights chosen in the app. Refuses a power button, and a light the
    /// inventory does not list, since it could be one.
    pub fn new(
        inventory: &LightingInventory,
        settings: Vec<LightSetting>,
    ) -> Result<Self, ProfileError> {
        for setting in &settings {
            let address = setting.light;
            let light = inventory
                .devices
                .iter()
                .filter(|device| device.id() == address.device)
                .flat_map(|device| &device.lights)
                .find(|light| light.id == address.light)
                .ok_or(ProfileError::UnknownLight(address))?;
            if light.power_button {
                return Err(ProfileError::PowerButtonLight(address));
            }
        }
        Self::from_saved(settings)
    }

    /// For lights read from the file, where there is no inventory to check
    /// against.
    pub fn from_saved(settings: Vec<LightSetting>) -> Result<Self, ProfileError> {
        for (position, setting) in settings.iter().enumerate() {
            let mut later = settings.iter().skip(position + 1);
            if later.any(|other| other.light == setting.light) {
                return Err(ProfileError::RepeatedLight(setting.light));
            }
        }
        Ok(Self(settings))
    }

    pub fn settings(&self) -> &[LightSetting] {
        &self.0
    }
}
