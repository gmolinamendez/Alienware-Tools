//! What the user can do when a device cannot take a chain. The write guard's
//! own reasons are written for developers.

use alien_backend::LightRefusal;
use alien_core::{Effect, EffectChain};

const SAME_EFFECT: &str = "use the same effect in every step.";
const ONE_COLOUR: &str = "this device shows one colour only. Remove the other steps.";
const NO_TIMING: &str = "this device has no speed or length here. Set both to 0.";
const UNTIMED_COLOUR: &str = "a plain colour has no speed or length. Set both to 0.";
const COLOUR_FIRST: &str =
    "with several steps, step 1 cannot be Colour. Change step 1, or remove the other steps.";
pub const NO_POWER_COLOURS: &str = "this device cannot save power button colours.";

pub fn advice(refusal: LightRefusal, chain: &EffectChain) -> &'static str {
    let actions = chain.actions();
    let count = actions.len();
    let first = actions
        .first()
        .map_or(Effect::Color, |action| action.effect);
    let one_effect = actions.iter().all(|action| action.effect == first);
    match refusal {
        LightRefusal::PulseMorphOrBreathOnly => match first {
            Effect::Pulse | Effect::Morph | Effect::Breath if !one_effect => SAME_EFFECT,
            Effect::Breath => "this device takes one Breath step. Remove the other steps.",
            Effect::Pulse | Effect::Morph => {
                "this device takes up to 2 steps. Remove the extra steps."
            }
            _ => "this device shows Pulse, Morph or Breath only. Choose one of those.",
        },
        LightRefusal::UpToThreeOrOneColour if count > 3 => {
            "this device takes up to 3 steps. Remove the extra steps."
        }
        LightRefusal::UpToThreeOrOneColour if count > 1 => COLOUR_FIRST,
        LightRefusal::UpToThreeOrOneColour => UNTIMED_COLOUR,
        LightRefusal::StaticColourOnly if count > 1 => ONE_COLOUR,
        LightRefusal::StaticColourOnly if first != Effect::Color => {
            "this device shows a plain colour only. Set the effect to Colour."
        }
        LightRefusal::StaticColourOnly => UNTIMED_COLOUR,
        LightRefusal::OneEffectUntimed | LightRefusal::OneColourOrTwoActions if !one_effect => {
            SAME_EFFECT
        }
        LightRefusal::OneEffectUntimed | LightRefusal::OneColourOrTwoActions
            if first == Effect::Color && count > 1 =>
        {
            ONE_COLOUR
        }
        LightRefusal::OneEffectUntimed => NO_TIMING,
        LightRefusal::OneColourOrTwoActions => {
            "this device takes up to 2 steps. Remove the extra steps."
        }
        LightRefusal::RoundedColours => {
            "this device cannot show exact colours, so it cannot be changed here."
        }
        LightRefusal::CannotChooseLight => {
            "single lights cannot be chosen on this device, so it cannot be changed here."
        }
        LightRefusal::NoPowerColours => NO_POWER_COLOURS,
        LightRefusal::UnsupportedDevice => "this device cannot be changed here yet.",
        LightRefusal::MixedTiming | LightRefusal::LengthTooLong | LightRefusal::NoAction => {
            "these settings cannot be sent. Change the speed or length."
        }
    }
}

#[cfg(test)]
mod tests;
