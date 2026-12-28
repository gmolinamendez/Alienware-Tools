//! What a backend can read. `None` means the hardware did not report a value.

use crate::{Celsius, Rpm};

/// What the fan and thermal side of the machine supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub fan_count: usize,
    pub sensor_count: usize,
    pub power_state_count: usize,
    pub g_mode: bool,
    pub tcc: bool,
    pub xmp: bool,
    pub lights: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanRole {
    Cpu,
    Gpu,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FanReading {
    pub index: usize,
    pub role: FanRole,
    pub rpm: Option<Rpm>,
    pub max_rpm: Option<Rpm>,
    /// Boost on the vendor tool's scale. Can exceed 100.
    pub boost: Option<u32>,
    pub raw_boost: Option<u32>,
}

impl FanReading {
    /// Speed relative to the BIOS maximum. Can exceed 100 in overboost.
    pub fn percent_of_max(&self) -> Option<u32> {
        let rpm = u64::from(self.rpm?.get());
        let max = u64::from(self.max_rpm?.get());
        u32::try_from((rpm * 100).checked_div(max)?).ok()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemperatureReading {
    /// Free text that may repeat. Identify a sensor by its position.
    pub name: String,
    pub temperature: Option<Celsius>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerMode {
    pub name: String,
    pub raw: u8,
}

impl PowerMode {
    /// The code for manual mode, where the firmware's fan control is off.
    pub const MANUAL_RAW: u8 = 0;
    /// Whether `code` is a BIOS mode: not manual and not G-mode.
    pub fn is_normal(code: u8) -> bool {
        code != Self::MANUAL_RAW && code != Self::G_MODE_RAW
    }

    /// The code while G-mode is on.
    pub const G_MODE_RAW: u8 = 0xab;
}

/// CPU temperature limit, in degrees Celsius.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TccReading {
    pub current: u8,
    pub max: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThermalSnapshot {
    pub fans: Vec<FanReading>,
    pub temperatures: Vec<TemperatureReading>,
    pub power_mode: Option<PowerMode>,
    pub g_mode: Option<bool>,
    pub tcc: Option<TccReading>,
    pub xmp_profile: Option<u8>,
}

impl ThermalSnapshot {
    /// Whether the machine is in manual mode, for example left there by a
    /// crash. `None` if the power mode could not be read.
    pub fn is_manual_mode(&self) -> Option<bool> {
        let mode = self.power_mode.as_ref()?;
        Some(mode.raw == PowerMode::MANUAL_RAW)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedLight {
    pub id: u8,
    pub name: String,
    pub power_button: bool,
    pub indicator: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedDevice {
    pub index: usize,
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    /// `None` for a device that is known but not connected.
    pub api_version: Option<u8>,
    pub lights: Vec<DetectedLight>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedZone {
    pub id: u32,
    pub name: String,
    pub light_count: usize,
}

impl DetectedZone {
    /// A group the app adds itself: every listed light but the power buttons.
    /// Registry zones are numbered from 0x10000 up, far below this.
    pub const ALL_LIGHTS: u32 = u32::MAX;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LightingInventory {
    pub devices: Vec<DetectedDevice>,
    pub zones: Vec<DetectedZone>,
    /// The model is known to have a keyboard light, but its number is not.
    pub keyboard_not_found: bool,
    /// A light is named after the table of known models, which was made from
    /// other units. The name may be wrong until someone has checked it.
    pub names_unchecked: bool,
}
