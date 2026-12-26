//! Lighting identity, hardware effect chains and the power-button guard.
//!
//! Pure rules only: nothing here reads or writes hardware.

mod effect;
mod error;
mod guard;
mod identity;

pub use effect::{Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, Rgb};
pub use error::LightingError;
pub use guard::{LightSelection, LightWrite, PowerButtonConfirmation};
pub use identity::{DeviceId, LightAddress};
