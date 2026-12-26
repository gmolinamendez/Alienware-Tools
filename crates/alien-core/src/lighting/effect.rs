use super::LightingError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

/// The effects a user can pick (`lightEffectNames`, alienrgb-gui/ColorDialog.cpp:17).
/// The SDK's internal `AlienFX_A_Power` type is deliberately not one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Color,
    Pulse,
    Morph,
    Breath,
    Spectrum,
    Rainbow,
}

/// How fast a phase transforms, 0 to 255 (slider range, alienrgb-gui/ColorDialog.cpp:124).
/// This is `Afx_action.tempo` (ColorDialog.cpp:195).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectSpeed(pub u8);

/// How long a phase stays, 0 to 255 (slider range, alienrgb-gui/ColorDialog.cpp:125).
/// This is `Afx_action.time` (ColorDialog.cpp:199).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectLength(pub u8);

/// One phase of a hardware effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectAction {
    pub effect: Effect,
    pub colour: Rgb,
    pub speed: EffectSpeed,
    pub length: EffectLength,
}

/// A hardware effect chain of 1 to 9 actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectChain(Vec<EffectAction>);

impl EffectChain {
    /// `LightQueryElement::actions[9]` (alienrgb-gui/FXHelper.h:22); the editor
    /// stops adding at 9 (alienrgb-gui/ColorDialog.cpp:96).
    pub const MAX_ACTIONS: usize = 9;

    /// AC and battery (docs/architecture/ui-design-system.md:51). The GUI pads or cuts
    /// to 2 before writing (alienrgb-gui/FXHelper.cpp:770-775) and the SDK takes the
    /// first and last action (AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:648-730).
    pub const POWER_BUTTON_ACTIONS: usize = 2;

    /// Refuses an empty chain, which `Functions::SetAction` rejects
    /// (AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:521-523).
    pub fn new(actions: Vec<EffectAction>) -> Result<Self, LightingError> {
        match actions.len() {
            0 => Err(LightingError::EmptyChain),
            length if length > Self::MAX_ACTIONS => Err(LightingError::ChainTooLong(length)),
            _ => Ok(Self(actions)),
        }
    }

    pub fn actions(&self) -> &[EffectAction] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain_of(length: usize) -> Result<usize, LightingError> {
        let action = EffectAction {
            effect: Effect::Color,
            colour: Rgb {
                red: 1,
                green: 2,
                blue: 3,
            },
            speed: EffectSpeed(0),
            length: EffectLength(255),
        };
        EffectChain::new(vec![action; length]).map(|chain| chain.actions().len())
    }

    #[test]
    fn chain_accepts_1_to_9_actions() {
        assert_eq!(chain_of(0), Err(LightingError::EmptyChain));
        assert_eq!(chain_of(1), Ok(1));
        assert_eq!(chain_of(9), Ok(9));
        assert_eq!(chain_of(10), Err(LightingError::ChainTooLong(10)));
    }
}
