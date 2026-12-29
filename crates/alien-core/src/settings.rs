//! The app settings (docs/architecture/ui-design-system.md, sections 1.1 to
//! 1.4). Saving a setting never enables control or writes to hardware.

use std::num::NonZeroU32;

/// Display refresh rates the design lists, in hertz. "Keep" is `None` wherever
/// a rate is optional.
const REFRESH_RATES: [u16; 8] = [60, 90, 120, 144, 165, 240, 300, 360];
const DEFAULT_POLLING_MILLISECONDS: NonZeroU32 = NonZeroU32::new(5000).unwrap();
const DEFAULT_DIM_LEVEL: u8 = 164;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SettingError {
    #[error("{0} Hz is not one of the offered refresh rates")]
    RefreshRate(u16),
    #[error("the polling interval must not be zero")]
    ZeroPollingInterval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "u16", into = "u16"))]
pub struct RefreshRate(u16);

impl RefreshRate {
    pub fn hertz(self) -> u16 {
        self.0
    }
}

impl TryFrom<u16> for RefreshRate {
    type Error = SettingError;

    fn try_from(hertz: u16) -> Result<Self, SettingError> {
        REFRESH_RATES
            .contains(&hertz)
            .then_some(Self(hertz))
            .ok_or(SettingError::RefreshRate(hertz))
    }
}

impl From<RefreshRate> for u16 {
    fn from(rate: RefreshRate) -> Self {
        rate.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "u32", into = "u32"))]
pub struct PollingInterval(NonZeroU32);

impl PollingInterval {
    pub fn milliseconds(self) -> u32 {
        self.0.get()
    }
}

impl Default for PollingInterval {
    fn default() -> Self {
        Self(DEFAULT_POLLING_MILLISECONDS)
    }
}

impl TryFrom<u32> for PollingInterval {
    type Error = SettingError;

    fn try_from(milliseconds: u32) -> Result<Self, SettingError> {
        NonZeroU32::new(milliseconds)
            .map(Self)
            .ok_or(SettingError::ZeroPollingInterval)
    }
}

impl From<PollingInterval> for u32 {
    fn from(interval: PollingInterval) -> Self {
        interval.milliseconds()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct AppSettings {
    pub application: ApplicationSettings,
    pub monitoring: MonitoringSettings,
    pub cooling: CoolingSettings,
    pub lighting: LightingSettings,
    pub battery: BatterySettings,
    pub shortcuts: ShortcutSettings,
    pub system: SystemSettings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ApplicationSettings {
    pub start_with_windows: bool,
    pub start_minimised: bool,
    pub check_for_updates: bool,
    pub switch_profiles_automatically: bool,
    pub ignore_desktop: bool,
    pub caps_lock_blink: bool,
    /// Closing the window leaves the app running next to the clock. Since
    /// version 4 of the settings file.
    #[cfg_attr(feature = "serde", serde(default = "on"))]
    pub keep_running_when_closed: bool,
}

/// The value of a switch that older files do not have.
#[cfg(feature = "serde")]
fn on() -> bool {
    true
}

impl Default for ApplicationSettings {
    fn default() -> Self {
        Self {
            start_with_windows: false,
            start_minimised: false,
            check_for_updates: true,
            switch_profiles_automatically: false,
            ignore_desktop: false,
            caps_lock_blink: true,
            keep_running_when_closed: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct MonitoringSettings {
    /// Fan control and monitoring. It does not enable control.
    pub enabled: bool,
    pub polling_interval: PollingInterval,
    pub disk_sensors: bool,
}

impl Default for MonitoringSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            polling_interval: PollingInterval::default(),
            disk_sensors: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct CoolingSettings {
    /// Curves act outside manual mode too.
    pub forced_control: bool,
    pub restore_previous_power_mode: bool,
    /// Shows the overclocking controls. Each write still needs its own
    /// confirmation.
    pub overclocking_controls: bool,
}

impl Default for CoolingSettings {
    fn default() -> Self {
        Self {
            forced_control: false,
            restore_previous_power_mode: true,
            overclocking_controls: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct LightingSettings {
    pub lights_on: bool,
    pub keep_power_lights_on: bool,
    pub dimmed: bool,
    pub dim_level: u8,
    pub dim_power_lights: bool,
    pub follow_screen_state: bool,
    pub gamma_correction: bool,
    pub names_on_grid: bool,
    /// `None` leaves the lights on.
    pub off_after_seconds: Option<NonZeroU32>,
    pub software_effects: bool,
}

impl Default for LightingSettings {
    fn default() -> Self {
        Self {
            lights_on: true,
            keep_power_lights_on: true,
            dimmed: false,
            dim_level: DEFAULT_DIM_LEVEL,
            dim_power_lights: false,
            follow_screen_state: false,
            gamma_correction: true,
            names_on_grid: false,
            off_after_seconds: None,
            software_effects: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct BatterySettings {
    pub lights_off: bool,
    pub dim_lights: bool,
    pub pause_fan_control: bool,
    pub pause_effects: bool,
    pub refresh_rate: Option<RefreshRate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ShortcutSettings {
    pub global_hotkeys: bool,
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            global_hotkeys: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SystemSettings {
    pub disable_awcc_service: bool,
}
