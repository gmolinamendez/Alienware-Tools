//! Domain types shared by the backend adapter and the UI.

mod control;
mod error;
mod telemetry;
mod units;

pub use control::{CpuBoostMode, Readback, XmpProfile};
pub use error::UnitError;
pub use telemetry::{
    Capabilities, DetectedDevice, DetectedLight, DetectedZone, FanReading, FanRole,
    LightingInventory, PowerMode, TccReading, TemperatureReading, ThermalSnapshot,
};
pub use units::{Celsius, Percent, Rpm};
