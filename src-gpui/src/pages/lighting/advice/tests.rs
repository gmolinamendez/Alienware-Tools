use alien_backend::effect_refusal;
use alien_core::{Effect, EffectAction, EffectChain, LightingError};

use super::*;
use crate::pages::lighting::draft::new_action;

fn chain(effects: &[Effect]) -> Result<EffectChain, LightingError> {
    let step = |&effect| EffectAction {
        effect,
        ..new_action()
    };
    EffectChain::new(effects.iter().map(step).collect())
}

/// What the page says for a device of `version`.
fn said(version: u8, effects: &[Effect]) -> Result<Option<&'static str>, LightingError> {
    let chain = chain(effects)?;
    let refusal = effect_refusal(&chain, Some(version));
    Ok(refusal.map(|refusal| advice(refusal, &chain)))
}

#[test]
fn the_advice_names_what_to_change() -> Result<(), LightingError> {
    use Effect::{Breath, Color, Morph, Pulse, Spectrum};

    assert_eq!(said(5, &[Color, Color])?, Some(ONE_COLOUR));
    assert_eq!(said(4, &[Color, Pulse])?, Some(COLOUR_FIRST));
    assert_eq!(said(4, &[Pulse, Color, Morph])?, None);
    assert_eq!(said(8, &[Pulse, Morph])?, Some(SAME_EFFECT));
    assert_eq!(said(3, &[Breath, Pulse])?, Some(SAME_EFFECT));
    assert_eq!(
        said(3, &[Spectrum])?,
        Some("this device shows Pulse, Morph or Breath only. Choose one of those.")
    );
    assert_eq!(
        said(4, &[Pulse; 4])?,
        Some("this device takes up to 3 steps. Remove the extra steps.")
    );
    assert_eq!(said(4, &[Pulse; 3])?, None);
    Ok(())
}
