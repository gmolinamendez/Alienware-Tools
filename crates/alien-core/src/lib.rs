//! Domain types shared by the backend adapter and the UI.

mod control;
mod error;
mod fan_curve;
mod lighting;
mod power_modes;
mod profile;
mod sensors;
mod settings;
mod telemetry;
mod units;

pub use control::{
    BoostChange, BoostRecord, BoostReturn, CpuBoost, CpuBoostMode, Readback, XmpProfile,
};
pub use error::UnitError;
pub use fan_curve::{
    CurveEditor, CurveError, CurvePoint, FanCurve, MAX_BOOST, MAX_TEMPERATURE, highest_boost,
};
pub use lighting::{
    DeviceId, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightAddress,
    LightWrite, LightingError, PowerButtonConfirmation, Rgb,
};
pub use power_modes::{Machine, RememberedModes};
pub use profile::{
    AppConfig, ApplicationPath, Applications, CoolingChoice, CurveData, FanSettings, LightSetting,
    MAX_APPLICATIONS, MAX_PATH_CHARACTERS, PowerModes, Profile, ProfileError, ProfileLights,
    Profiles, SavedCurve, TriggerError, Triggers, flat_out,
};
pub use sensors::{FeaturedSensor, SensorKind, featured_sensors};
pub use settings::{
    AppSettings, ApplicationSettings, BatterySettings, CoolingSettings, LightingSettings,
    MonitoringSettings, PollingInterval, RefreshRate, SettingError, ShortcutSettings,
    SystemSettings,
};
pub use telemetry::{
    Capabilities, DetectedDevice, DetectedLight, DetectedZone, FanReading, FanRole,
    LightingInventory, PowerMode, TccReading, TemperatureReading, ThermalSnapshot,
};
pub use units::{Celsius, Percent, Rpm};
