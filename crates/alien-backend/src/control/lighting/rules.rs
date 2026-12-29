//! What may be sent. A value the tool or the device would drop or change is
//! refused, never repaired. Sources: backend-contract.md, section 3.4.

use alien_core::{
    DetectedDevice, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightAddress,
    LightWrite, LightingInventory, Rgb,
};

use super::{LightWriteError, Steps};

/// The tool keeps the length in one byte as `length * 50`
/// (alienrgb-cli/alienrgb-cli.cpp:21,241-250).
const MAX_LENGTH: u8 = 5;

/// Why a device cannot take what was chosen. `reason` is for developers and
/// logs; a page says it in the user's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightRefusal {
    NoAction,
    MixedTiming,
    LengthTooLong,
    RoundedColours,
    PulseMorphOrBreathOnly,
    UpToThreeOrOneColour,
    StaticColourOnly,
    CannotChooseLight,
    OneEffectUntimed,
    OneColourOrTwoActions,
    UnsupportedDevice,
    NoPowerColours,
}

impl LightRefusal {
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NoAction => "there is no action",
            Self::MixedTiming => "the tool sends one speed and one length for the whole chain",
            Self::LengthTooLong => "the length must be 0 to 5",
            Self::RoundedColours => "this device would get rounded colours",
            Self::PulseMorphOrBreathOnly => {
                "this device takes one or two pulse or morph actions, or one breath action"
            }
            Self::UpToThreeOrOneColour => {
                "this device takes up to three actions, or one colour without speed or length"
            }
            Self::StaticColourOnly => {
                "this device takes one static colour only, without speed or length"
            }
            Self::CannotChooseLight => "the tool cannot choose a light on this device",
            Self::OneEffectUntimed => {
                "this device takes one effect per chain, without speed or length"
            }
            Self::OneColourOrTwoActions => {
                "this device takes one colour, or one or two actions of one effect"
            }
            Self::UnsupportedDevice => "writing to this kind of device is not supported",
            Self::NoPowerColours => "this device cannot store power-button colours",
        }
    }
}

impl From<LightRefusal> for LightWriteError {
    fn from(refusal: LightRefusal) -> Self {
        Self::Refused(refusal.reason())
    }
}

/// Refuses a write unless the devices are the ones the user chose from, all
/// connected, and the guard still sorts the lights the same way.
pub(super) fn unchanged(
    chosen: &LightingInventory,
    fresh: &LightingInventory,
    write: &LightWrite,
) -> Result<(), LightWriteError> {
    if chosen.devices != fresh.devices {
        return Err(LightWriteError::Refused(
            "the light devices changed since they were chosen",
        ));
    }
    // The tool can address the wrong device, or crash, when one is absent.
    if fresh.devices.iter().any(|device| !device.is_present()) {
        return Err(LightWriteError::Refused(
            "a registered light device is not connected",
        ));
    }
    let lights: Vec<LightAddress> = [write.targets(), write.power_buttons()].concat();
    let again = LightWrite::automatic(fresh, &lights, write.chain().clone())?;
    if again.targets() != write.targets() || again.skipped_power_buttons() != write.power_buttons()
    {
        return Err(LightWriteError::Refused(
            "a selected light changed between ordinary and power button",
        ));
    }
    Ok(())
}

pub(super) fn effects(
    fresh: &LightingInventory,
    write: &LightWrite,
) -> Result<Steps, LightWriteError> {
    if !write.power_buttons().is_empty() {
        return Err(LightWriteError::Refused(
            "a power-button light needs its own write",
        ));
    }
    let actions = write.chain().actions();
    let (speed, length) = timing(actions)?;
    let lights = addressed(fresh, write.targets(), |device| {
        supported(device.api_version, actions)
    })?;
    Ok(Steps::Effects {
        speed: speed.0,
        length: length.0,
        actions: actions.to_vec(),
        lights,
    })
}

pub(super) fn power_button(
    fresh: &LightingInventory,
    write: &LightWrite,
) -> Result<Steps, LightWriteError> {
    if !write.targets().is_empty() {
        return Err(LightWriteError::Refused(
            "the power button is written on its own",
        ));
    }
    let (plugged_in, on_battery) = power_colours(write.chain())?;
    let lights = addressed(fresh, write.power_buttons(), |device| {
        stores_power_colours(device.api_version)
    })?;
    Ok(Steps::PowerButton {
        plugged_in,
        on_battery,
        lights,
    })
}

/// The wording for the confirmation of a power-button write to a device of
/// `api_version`.
pub fn power_button_warning(
    chain: &EffectChain,
    api_version: Option<u8>,
) -> Result<String, LightWriteError> {
    // Refused if the chain is not two plain colours. They show as swatches.
    power_colours(chain)?;
    let mut warning = "The laptop uses these colours for charging, sleep and low battery too. \
                       This is saved in the laptop and stays after a restart."
        .to_owned();
    // Each state of APIv4 gets both colours in its list of actions
    // (AlienRGB_SDK.cpp:657-694).
    if api_version == Some(4) {
        warning.push_str(
            " On this laptop the button may change between the two colours. For one steady \
             colour, choose the same colour twice.",
        );
    }
    Ok(warning)
}

/// `setpower` takes two colours and picks every effect itself
/// (AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:648-730).
fn power_colours(chain: &EffectChain) -> Result<(Rgb, Rgb), LightWriteError> {
    let [plugged_in, on_battery] = chain.actions() else {
        return Err(LightWriteError::Refused(
            "the power button takes two colours",
        ));
    };
    let plain = |a: &EffectAction| a.effect == Effect::Color && a.speed.0 == 0 && a.length.0 == 0;
    if !plain(plugged_in) || !plain(on_battery) {
        return Err(LightWriteError::Refused(
            "the power button takes colours only, without effect, speed or length",
        ));
    }
    Ok((plugged_in.colour, on_battery.colour))
}

/// Why a device of `api_version` cannot take `chain` as an effect: what a write
/// of it would be refused for. `None` when it can.
pub fn effect_refusal(chain: &EffectChain, api_version: Option<u8>) -> Option<LightRefusal> {
    let actions = chain.actions();
    timing(actions)
        .and_then(|_| supported(api_version, actions))
        .err()
}

/// Why a device of `api_version` cannot store power-button colours.
pub fn power_button_refusal(api_version: Option<u8>) -> Option<LightRefusal> {
    stores_power_colours(api_version).err()
}

fn stores_power_colours(api_version: Option<u8>) -> Result<(), LightRefusal> {
    match api_version {
        Some(3 | 4) => Ok(()),
        // Version 2 keeps 4 bits of each channel (`SetMaskAndColor`).
        _ => Err(LightRefusal::NoPowerColours),
    }
}

/// The one speed and length the tool sends for a whole chain.
fn timing(actions: &[EffectAction]) -> Result<(EffectSpeed, EffectLength), LightRefusal> {
    let Some(first) = actions.first() else {
        return Err(LightRefusal::NoAction);
    };
    let (speed, length) = (first.speed, first.length);
    if actions
        .iter()
        .any(|a| a.speed != speed || a.length != length)
    {
        return Err(LightRefusal::MixedTiming);
    }
    if length.0 > MAX_LENGTH {
        return Err(LightRefusal::LengthTooLong);
    }
    Ok((speed, length))
}

/// The device number of every light, after `check` passed for its device.
fn addressed(
    fresh: &LightingInventory,
    lights: &[LightAddress],
    check: impl Fn(&DetectedDevice) -> Result<(), LightRefusal>,
) -> Result<Vec<(usize, u8)>, LightWriteError> {
    if lights.is_empty() {
        return Err(LightWriteError::Refused("no light can be written"));
    }
    lights
        .iter()
        .map(|address| {
            let mut matching = fresh.devices.iter().filter(|d| d.id() == address.device);
            let (Some(device), None) = (matching.next(), matching.next()) else {
                return Err(LightWriteError::Refused(
                    "two devices share one USB identity, so one cannot be chosen",
                ));
            };
            check(device)?;
            Ok((device.index, address.light))
        })
        .collect()
}

/// What `Functions::SetAction` sends for each protocol
/// (AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:521-611).
fn supported(api_version: Option<u8>, actions: &[EffectAction]) -> Result<(), LightRefusal> {
    let Some(first) = actions.first() else {
        return Err(LightRefusal::NoAction);
    };
    let effect = first.effect;
    let count = actions.len();
    let one_effect = actions.iter().all(|a| a.effect == effect);
    let untimed = first.speed.0 == 0 && first.length.0 == 0;
    let single_colour = effect == Effect::Color && count == 1;
    let (allowed, reason) = match api_version {
        Some(2) => (false, LightRefusal::RoundedColours),
        Some(3) => (
            one_effect
                && match effect {
                    Effect::Pulse | Effect::Morph => count <= 2,
                    Effect::Breath => count == 1,
                    _ => false,
                },
            LightRefusal::PulseMorphOrBreathOnly,
        ),
        // The fourth action of a packet ends one byte past the report, so its
        // blue is never sent (AlienRGB_SDK.cpp:508-516).
        Some(4) => (
            count <= 3 && (effect != Effect::Color || (single_colour && untimed)),
            LightRefusal::UpToThreeOrOneColour,
        ),
        Some(5) => (single_colour && untimed, LightRefusal::StaticColourOnly),
        // `SetAction` passes no light number on to these.
        Some(6) => (false, LightRefusal::CannotChooseLight),
        Some(7) => (
            untimed && one_effect && (effect != Effect::Color || count == 1),
            LightRefusal::OneEffectUntimed,
        ),
        Some(8) => (
            one_effect && (effect != Effect::Color || count == 1) && count <= 2,
            LightRefusal::OneColourOrTwoActions,
        ),
        _ => (false, LightRefusal::UnsupportedDevice),
    };
    allowed.then_some(()).ok_or(reason)
}
