use alien_backend::effect_refusal;
use alien_core::{Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightingError};

use super::*;
use crate::pages::lighting::draft::{EFFECTS, new_action};

/// A chain with one speed and one length, as the page builds it.
fn chain(effects: &[Effect], speed: u8, length: u8) -> Result<EffectChain, LightingError> {
    let step = |&effect| EffectAction {
        effect,
        speed: EffectSpeed(speed),
        length: EffectLength(length),
        ..new_action()
    };
    EffectChain::new(effects.iter().map(step).collect())
}

/// What the page says for a device of `version`.
fn said(version: u8, effects: &[Effect], speed: u8) -> Result<Option<String>, LightingError> {
    let chain = chain(effects, speed, 0)?;
    let refusal = effect_refusal(&chain, Some(version));
    Ok(refusal.map(|refusal| advice(refusal, &chain)))
}

#[test]
fn one_sentence_names_every_change() -> Result<(), LightingError> {
    use Effect::{Breath, Color, Morph, Pulse, Spectrum};

    let cases: [(u8, &[Effect], u8, &str); 9] = [
        (
            5,
            &[Color, Color],
            3,
            "keep only step 1 and set speed and length to 0.",
        ),
        (4, &[Color; 4], 0, "keep only step 1."),
        (4, &[Color, Morph], 0, "set step 1 to Pulse."),
        (4, &[Pulse; 4], 0, "keep only steps 1 to 3."),
        (8, &[Color, Pulse], 0, "keep only step 1."),
        (3, &[Breath, Pulse], 0, "keep only step 1."),
        (8, &[Pulse, Morph], 0, "set every step to Pulse."),
        (
            3,
            &[Spectrum],
            0,
            "set the effect to Pulse, Morph or Breath.",
        ),
        (
            7,
            &[Pulse, Morph],
            2,
            "set every step to Pulse and set speed and length to 0.",
        ),
    ];
    for (version, effects, speed, wanted) in cases {
        let shown = said(version, effects, speed)?;
        assert_eq!(
            shown.as_deref(),
            Some(wanted),
            "version {version}: {effects:?}"
        );
    }
    assert_eq!(said(4, &[Pulse, Color, Morph], 0)?, None);
    Ok(())
}

/// The chains a user can end with by doing exactly what was said.
fn followed(fix: &Fix, chain: &EffectChain) -> Result<Vec<EffectChain>, LightingError> {
    let choices = match fix.effect {
        Some(NewEffect::PulseMorphOrBreath) => {
            vec![Effect::Pulse, Effect::Morph, Effect::Breath]
        }
        // One pass; the effect is set below.
        _ => vec![Effect::Color],
    };
    let after = |choice: Effect| {
        let mut steps = chain.actions().to_vec();
        steps.truncate(fix.keep);
        for (index, step) in steps.iter_mut().enumerate() {
            match fix.effect {
                Some(NewEffect::PulseMorphOrBreath) => step.effect = choice,
                Some(NewEffect::Every(wanted)) => step.effect = wanted,
                Some(NewEffect::First(wanted)) if index == 0 => step.effect = wanted,
                _ => {}
            }
            if fix.untimed {
                step.speed = EffectSpeed(0);
                step.length = EffectLength(0);
            }
        }
        EffectChain::new(steps)
    };
    choices.into_iter().map(after).collect()
}

/// Every chain of 1 to 4 steps.
fn all_effect_lists() -> Vec<Vec<Effect>> {
    let mut lists = Vec::new();
    let mut shorter = vec![Vec::new()];
    for _ in 0..4 {
        shorter = shorter
            .iter()
            .flat_map(|list: &Vec<Effect>| {
                EFFECTS.map(|(effect, _)| [list.as_slice(), &[effect]].concat())
            })
            .collect();
        lists.extend(shorter.clone());
    }
    lists
}

#[test]
fn doing_what_the_advice_says_always_gives_a_chain_that_can_be_sent() -> Result<(), LightingError> {
    for effects in all_effect_lists() {
        for (speed, length) in [(0, 0), (3, 0), (0, 3)] {
            let chain = chain(&effects, speed, length)?;
            for version in (0..=9).map(Some).chain([None]) {
                let Some(refusal) = effect_refusal(&chain, version) else {
                    continue;
                };
                let Some(fix) = fix(refusal, &chain) else {
                    // Only devices that take no chain at all get no changes.
                    assert!(!matches!(version, Some(3 | 4 | 5 | 7 | 8)), "{version:?}");
                    continue;
                };
                for after in followed(&fix, &chain)? {
                    let still = effect_refusal(&after, version);
                    assert_eq!(still, None, "{version:?} {chain:?}: {fix:?}");
                }
            }
        }
    }
    Ok(())
}
