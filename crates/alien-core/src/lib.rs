//! Domain types shared by the backend adapter and the UI.

mod control;
mod error;
mod fan_curve;
mod lighting;
mod telemetry;
mod units;

pub use control::{CpuBoostMode, Readback, XmpProfile};
pub use error::UnitError;
pub use fan_curve::{
    CurveEditor, CurveError, CurvePoint, FanCurve, MAX_BOOST, MAX_TEMPERATURE, highest_boost,
};
pub use lighting::{
    DeviceId, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightAddress,
    LightWrite, LightingError, PowerButtonConfirmation, Rgb,
};
pub use telemetry::{
    Capabilities, DetectedDevice, DetectedLight, DetectedZone, FanReading, FanRole,
    LightingInventory, PowerMode, TccReading, TemperatureReading, ThermalSnapshot,
};
pub use units::{Celsius, Percent, Rpm};
