//! Which stored setting each control shows and changes.

use std::num::NonZeroU32;

use alien_core::{AppSettings, PollingInterval, RefreshRate};

pub const POLLING_MILLISECONDS: (u32, u32) = (500, 60_000);
const MILLISECONDS: u32 = 1000;
pub const DIM_LEVELS: (u32, u32) = (0, 255);
pub const OFF_AFTER_SECONDS: (u32, u32) = (1, 3600);
/// The idle time offered when "off when idle" is switched on.
const DEFAULT_OFF_AFTER: u32 = 30;

/// Offered battery refresh rates in hertz. `None` keeps the current rate.
pub const REFRESH_RATES: [Option<u16>; 9] = [
    None,
    Some(60),
    Some(90),
    Some(120),
    Some(144),
    Some(165),
    Some(240),
    Some(300),
    Some(360),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    StartWithWindows,
    StartMinimised,
    CheckForUpdates,
    SwitchProfiles,
    IgnoreDesktop,
    CapsLockBlink,
    KeepRunning,
    Monitoring,
    DiskSensors,
    ForcedControl,
    RestorePowerMode,
    Overclocking,
    LightsOn,
    KeepPowerLights,
    Dimmed,
    DimPowerLights,
    FollowScreen,
    GammaCorrection,
    NamesOnGrid,
    OffWhenIdle,
    SoftwareEffects,
    BatteryLightsOff,
    BatteryDim,
    BatteryPauseFans,
    BatteryPauseEffects,
    GlobalHotkeys,
    DisableAwcc,
}

impl Toggle {
    pub fn get(self, settings: &AppSettings) -> bool {
        if self == Self::OffWhenIdle {
            return settings.lighting.off_after_seconds.is_some();
        }
        let mut copy = settings.clone();
        self.flag(&mut copy).is_some_and(|flag| *flag)
    }

    pub fn set(self, settings: &mut AppSettings, on: bool) {
        if let Some(flag) = self.flag(settings) {
            *flag = on;
        } else {
            // "Off when idle" is stored as the idle time, or none.
            settings.lighting.off_after_seconds =
                on.then(|| NonZeroU32::new(DEFAULT_OFF_AFTER)).flatten();
        }
    }

    fn flag(self, settings: &mut AppSettings) -> Option<&mut bool> {
        let AppSettings {
            application,
            monitoring,
            cooling,
            lighting,
            battery,
            shortcuts,
            system,
        } = settings;
        Some(match self {
            Self::StartWithWindows => &mut application.start_with_windows,
            Self::KeepRunning => &mut application.keep_running_when_closed,
            Self::StartMinimised => &mut application.start_minimised,
            Self::CheckForUpdates => &mut application.check_for_updates,
            Self::SwitchProfiles => &mut application.switch_profiles_automatically,
            Self::IgnoreDesktop => &mut application.ignore_desktop,
            Self::CapsLockBlink => &mut application.caps_lock_blink,
            Self::Monitoring => &mut monitoring.enabled,
            Self::DiskSensors => &mut monitoring.disk_sensors,
            Self::ForcedControl => &mut cooling.forced_control,
            Self::RestorePowerMode => &mut cooling.restore_previous_power_mode,
            Self::Overclocking => &mut cooling.overclocking_controls,
            Self::LightsOn => &mut lighting.lights_on,
            Self::KeepPowerLights => &mut lighting.keep_power_lights_on,
            Self::Dimmed => &mut lighting.dimmed,
            Self::DimPowerLights => &mut lighting.dim_power_lights,
            Self::FollowScreen => &mut lighting.follow_screen_state,
            Self::GammaCorrection => &mut lighting.gamma_correction,
            Self::NamesOnGrid => &mut lighting.names_on_grid,
            Self::OffWhenIdle => return None,
            Self::SoftwareEffects => &mut lighting.software_effects,
            Self::BatteryLightsOff => &mut battery.lights_off,
            Self::BatteryDim => &mut battery.dim_lights,
            Self::BatteryPauseFans => &mut battery.pause_fan_control,
            Self::BatteryPauseEffects => &mut battery.pause_effects,
            Self::GlobalHotkeys => &mut shortcuts.global_hotkeys,
            Self::DisableAwcc => &mut system.disable_awcc_service,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    BatteryRefreshRate,
}

impl Choice {
    pub const ALL: [Self; 1] = [Self::BatteryRefreshRate];

    pub fn labels(self) -> Vec<String> {
        match self {
            Self::BatteryRefreshRate => REFRESH_RATES
                .iter()
                .map(|rate| rate.map_or_else(|| "Keep".to_owned(), |hertz| format!("{hertz} Hz")))
                .collect(),
        }
    }

    pub fn selected(self, settings: &AppSettings) -> Option<usize> {
        match self {
            Self::BatteryRefreshRate => {
                let hertz = settings.battery.refresh_rate.map(RefreshRate::hertz);
                REFRESH_RATES.iter().position(|&value| value == hertz)
            }
        }
    }

    pub fn select(self, index: usize, settings: &mut AppSettings) {
        match self {
            Self::BatteryRefreshRate => {
                if let Some(&value) = REFRESH_RATES.get(index) {
                    settings.battery.refresh_rate =
                        value.and_then(|hertz| RefreshRate::try_from(hertz).ok());
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    /// Shown and typed in seconds, stored in milliseconds.
    PollingInterval,
    DimLevel,
    OffAfterSeconds,
}

impl Number {
    pub const ALL: [Self; 3] = [Self::PollingInterval, Self::DimLevel, Self::OffAfterSeconds];

    pub fn range(self) -> (u32, u32) {
        match self {
            Self::PollingInterval => POLLING_MILLISECONDS,
            Self::DimLevel => DIM_LEVELS,
            Self::OffAfterSeconds => OFF_AFTER_SECONDS,
        }
    }

    pub fn get(self, settings: &AppSettings) -> u32 {
        match self {
            Self::PollingInterval => settings.monitoring.polling_interval.milliseconds(),
            Self::DimLevel => settings.lighting.dim_level.into(),
            Self::OffAfterSeconds => settings
                .lighting
                .off_after_seconds
                .map_or(DEFAULT_OFF_AFTER, NonZeroU32::get),
        }
    }

    pub fn set(self, settings: &mut AppSettings, value: u32) {
        match self {
            Self::PollingInterval => {
                if let Ok(interval) = PollingInterval::try_from(value) {
                    settings.monitoring.polling_interval = interval;
                }
            }
            Self::DimLevel => {
                if let Ok(level) = u8::try_from(value) {
                    settings.lighting.dim_level = level;
                }
            }
            // An idle time does not switch "off when idle" on.
            Self::OffAfterSeconds => {
                if settings.lighting.off_after_seconds.is_some() {
                    settings.lighting.off_after_seconds = NonZeroU32::new(value);
                }
            }
        }
    }

    /// The stored value as the input shows it.
    pub fn text(self, value: u32) -> String {
        match self {
            // Milliseconds as seconds, without needless decimals: 5, 0.5, 1.25.
            Self::PollingInterval => {
                let text = format!("{}.{:03}", value / MILLISECONDS, value % MILLISECONDS);
                text.trim_end_matches('0').trim_end_matches('.').to_owned()
            }
            Self::DimLevel | Self::OffAfterSeconds => value.to_string(),
        }
    }

    /// What the input's unit is, if the row does not say it.
    pub fn unit(self) -> Option<&'static str> {
        (self == Self::PollingInterval).then_some("seconds")
    }

    /// What one press of an arrow key changes.
    pub fn step(self) -> u32 {
        match self {
            Self::PollingInterval => MILLISECONDS,
            Self::DimLevel | Self::OffAfterSeconds => 1,
        }
    }

    /// The value typed text stands for, kept inside the range. `None` if it is
    /// not a number of the kind the input takes.
    pub fn parse(self, text: &str) -> Option<u32> {
        let (min, max) = self.range();
        let text = text.trim();
        let typed = match self {
            Self::PollingInterval => {
                let seconds: f64 = text.replace(',', ".").parse().ok()?;
                let finite = seconds.is_finite().then_some(seconds)?;
                // Saturates, and the range is applied next.
                (finite * f64::from(MILLISECONDS)).round() as i64
            }
            Self::DimLevel | Self::OffAfterSeconds => text.parse().ok()?,
        };
        u32::try_from(typed.clamp(min.into(), max.into())).ok()
    }
}
