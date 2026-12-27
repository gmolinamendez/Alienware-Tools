//! How a light and its effect chain look in the file.

use alien_core::{
    DeviceId, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightAddress,
    LightSetting, ProfileLights, Rgb,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LightFile {
    vendor_id: u16,
    product_id: u16,
    light: u8,
    actions: Vec<ActionFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionFile {
    #[serde(with = "EffectName")]
    effect: Effect,
    /// Red, green and blue.
    colour: [u8; 3],
    speed: u8,
    length: u8,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Effect", rename_all = "snake_case")]
enum EffectName {
    Color,
    Pulse,
    Morph,
    Breath,
    Spectrum,
    Rainbow,
}

pub(super) fn decode(files: Vec<LightFile>) -> Result<ProfileLights, Box<dyn std::error::Error>> {
    let settings = files
        .into_iter()
        .map(|file| {
            let device = DeviceId {
                vendor_id: file.vendor_id,
                product_id: file.product_id,
            };
            let actions = file.actions.into_iter().map(action).collect();
            Ok(LightSetting {
                light: LightAddress {
                    device,
                    light: file.light,
                },
                chain: EffectChain::new(actions)?,
            })
        })
        .collect::<Result<Vec<_>, alien_core::LightingError>>()?;
    Ok(ProfileLights::from_saved(settings)?)
}

pub(super) fn encode(lights: &ProfileLights) -> Vec<LightFile> {
    let file = |setting: &LightSetting| LightFile {
        vendor_id: setting.light.device.vendor_id,
        product_id: setting.light.device.product_id,
        light: setting.light.light,
        actions: setting
            .chain
            .actions()
            .iter()
            .map(ActionFile::from)
            .collect(),
    };
    lights.settings().iter().map(file).collect()
}

fn action(file: ActionFile) -> EffectAction {
    let [red, green, blue] = file.colour;
    EffectAction {
        effect: file.effect,
        colour: Rgb { red, green, blue },
        speed: EffectSpeed(file.speed),
        length: EffectLength(file.length),
    }
}

impl From<&EffectAction> for ActionFile {
    fn from(action: &EffectAction) -> Self {
        let Rgb { red, green, blue } = action.colour;
        Self {
            effect: action.effect,
            colour: [red, green, blue],
            speed: action.speed.0,
            length: action.length.0,
        }
    }
}
