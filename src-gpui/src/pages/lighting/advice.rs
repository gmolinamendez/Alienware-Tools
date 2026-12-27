//! What the user can do when a device cannot take a chain. The write guard's
//! own reasons are written for developers. One sentence names every change at
//! once, so that following it never ends in a second refusal.

use alien_backend::LightRefusal;
use alien_core::{Effect, EffectAction, EffectChain};

use super::draft::effect_name;

pub const NO_POWER_COLOURS: &str = "this device cannot save power button colours.";

/// The changes that make a chain one the device takes.
#[derive(Debug, PartialEq, Eq)]
struct Fix {
    /// How many steps stay, counted from the first.
    keep: usize,
    effect: Option<NewEffect>,
    /// Speed and length go to 0.
    untimed: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum NewEffect {
    /// The only step takes Pulse, Morph or Breath, whichever the user likes.
    PulseMorphOrBreath,
    Every(Effect),
    First(Effect),
}

pub fn advice(refusal: LightRefusal, chain: &EffectChain) -> String {
    if let Some(fix) = fix(refusal, chain) {
        return sentence(&fix, chain.actions().len());
    }
    let dead_end = match refusal {
        LightRefusal::RoundedColours => {
            "this device cannot show exact colours, so it cannot be changed here."
        }
        LightRefusal::CannotChooseLight => {
            "single lights cannot be chosen on this device, so it cannot be changed here."
        }
        LightRefusal::NoPowerColours => NO_POWER_COLOURS,
        LightRefusal::UnsupportedDevice => "this device cannot be changed here yet.",
        _ => "these settings cannot be sent. Change the speed or length.",
    };
    dead_end.to_owned()
}

/// `None` when no change to the chain helps, or the refusal is about something
/// else than what the device takes.
fn fix(refusal: LightRefusal, chain: &EffectChain) -> Option<Fix> {
    let actions = chain.actions();
    let first = actions.first()?.effect;
    // A plain colour is one step on every device that takes it.
    let colour_is_one = |most| if first == Effect::Color { 1 } else { most };
    let (most, effect, untimed) = match refusal {
        LightRefusal::PulseMorphOrBreathOnly => match first {
            Effect::Breath => (1, Some(NewEffect::Every(first)), false),
            Effect::Pulse | Effect::Morph => (2, Some(NewEffect::Every(first)), false),
            _ if actions.len() == 1 => (1, Some(NewEffect::PulseMorphOrBreath), false),
            _ => (2, Some(NewEffect::Every(Effect::Pulse)), false),
        },
        LightRefusal::UpToThreeOrOneColour if first != Effect::Color => (3, None, false),
        LightRefusal::UpToThreeOrOneColour => {
            // Later steps with an effect are worth keeping.
            let animated = actions.iter().take(3).any(|a| a.effect != Effect::Color);
            if animated {
                (3, Some(NewEffect::First(Effect::Pulse)), false)
            } else {
                (1, None, true)
            }
        }
        LightRefusal::StaticColourOnly => (1, Some(NewEffect::Every(Effect::Color)), true),
        LightRefusal::OneEffectUntimed => (
            colour_is_one(actions.len()),
            Some(NewEffect::Every(first)),
            true,
        ),
        LightRefusal::OneColourOrTwoActions => {
            (colour_is_one(2), Some(NewEffect::Every(first)), false)
        }
        _ => return None,
    };
    let keep = most.min(actions.len());
    let kept: &[EffectAction] = actions.get(..keep)?;
    let effect = effect.filter(|new| match new {
        NewEffect::Every(wanted) => kept.iter().any(|a| a.effect != *wanted),
        NewEffect::PulseMorphOrBreath => {
            !matches!(first, Effect::Pulse | Effect::Morph | Effect::Breath)
        }
        NewEffect::First(_) => true,
    });
    let timed = kept.iter().any(|a| a.speed.0 != 0 || a.length.0 != 0);
    Some(Fix {
        keep,
        effect,
        untimed: untimed && timed,
    })
}

fn sentence(fix: &Fix, count: usize) -> String {
    let mut changes = Vec::new();
    if fix.keep < count {
        changes.push(match fix.keep {
            1 => "keep only step 1".to_owned(),
            2 => "keep only steps 1 and 2".to_owned(),
            last => format!("keep only steps 1 to {last}"),
        });
    }
    if let Some(effect) = &fix.effect {
        changes.push(match effect {
            NewEffect::PulseMorphOrBreath => "set the effect to Pulse, Morph or Breath".to_owned(),
            NewEffect::Every(wanted) if fix.keep == 1 => {
                format!("set the effect to {}", effect_name(*wanted))
            }
            NewEffect::Every(wanted) => format!("set every step to {}", effect_name(*wanted)),
            NewEffect::First(wanted) => format!("set step 1 to {}", effect_name(*wanted)),
        });
    }
    if fix.untimed {
        changes.push("set speed and length to 0".to_owned());
    }
    let last = changes.pop().unwrap_or_default();
    if changes.is_empty() {
        format!("{last}.")
    } else {
        format!("{} and {last}.", changes.join(", "))
    }
}

#[cfg(test)]
mod tests;
