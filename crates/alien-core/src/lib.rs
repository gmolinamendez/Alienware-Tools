//! Domain types shared by the backend adapter and the UI.

mod error;
mod lighting;
mod telemetry;
mod units;

pub use error::UnitError;
pub use lighting::{
    DeviceId, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightAddress,
    LightSelection, LightWrite, LightingError, PowerButtonConfirmation, Rgb,
};
pub use telemetry::{
    Capabilities, DetectedDevice, DetectedLight, DetectedZone, FanReading, FanRole,
    LightingInventory, PowerMode, TccReading, TemperatureReading, ThermalSnapshot,
};
pub use units::{Celsius, Percent, Rpm};
