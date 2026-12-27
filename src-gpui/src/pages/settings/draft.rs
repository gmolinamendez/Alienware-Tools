//! The settings being edited, held in memory only. Field names and defaults
//! match the storage crate's `AppSettings`, so that it can replace these types
//! when the two are connected.

/// Power and idle limits for the two numbers a user can type.
pub const DIM_LEVELS: (u32, u32) = (0, 255);
pub const OFF_AFTER_SECONDS: (u32, u32) = (1, 3600);

/// Offered polling intervals in milliseconds.
pub const POLLING_INTERVALS: [u32; 5] = [1000, 2000, 5000, 10_000, 30_000];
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub application: Application,
    pub monitoring: Monitoring,
    pub cooling: Cooling,
    pub lighting: Lighting,
    pub battery: Battery,
    pub global_hotkeys: bool,
    pub disable_awcc_service: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Application {
    pub start_with_windows: bool,
    pub start_minimised: bool,
    pub check_for_updates: bool,
    pub switch_profiles_automatically: bool,
    pub ignore_desktop: bool,
    pub caps_lock_blink: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitoring {
    pub enabled: bool,
    pub polling_milliseconds: u32,
    pub disk_sensors: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cooling {
    pub forced_control: bool,
    pub restore_previous_power_mode: bool,
    pub overclocking_controls: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lighting {
    pub lights_on: bool,
    pub keep_power_lights_on: bool,
    pub dimmed: bool,
    pub dim_level: u32,
    pub dim_power_lights: bool,
    pub follow_screen_state: bool,
    pub gamma_correction: bool,
    pub names_on_grid: bool,
    pub turn_off_when_idle: bool,
    pub off_after_seconds: u32,
    pub software_effects: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Battery {
    pub lights_off: bool,
    pub dim_lights: bool,
    pub pause_fan_control: bool,
    pub pause_effects: bool,
    pub refresh_rate: Option<u16>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            application: Application {
                start_with_windows: false,
                start_minimised: false,
                check_for_updates: true,
                switch_profiles_automatically: false,
                ignore_desktop: false,
                caps_lock_blink: true,
            },
            monitoring: Monitoring {
                enabled: true,
                polling_milliseconds: 5000,
                disk_sensors: true,
            },
            cooling: Cooling {
                forced_control: false,
                restore_previous_power_mode: true,
                overclocking_controls: false,
            },
            lighting: Lighting {
                lights_on: true,
                keep_power_lights_on: true,
                dimmed: false,
                dim_level: 164,
                dim_power_lights: false,
                follow_screen_state: false,
                gamma_correction: true,
                names_on_grid: false,
                turn_off_when_idle: false,
                off_after_seconds: 30,
                software_effects: true,
            },
            battery: Battery::default(),
            global_hotkeys: true,
            disable_awcc_service: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    StartWithWindows,
    StartMinimised,
    CheckForUpdates,
    SwitchProfiles,
    IgnoreDesktop,
    CapsLockBlink,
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
    pub fn value_mut(self, draft: &mut Draft) -> &mut bool {
        let Draft {
            application,
            monitoring,
            cooling,
            lighting,
            battery,
            global_hotkeys,
            disable_awcc_service,
        } = draft;
        match self {
            Self::StartWithWindows => &mut application.start_with_windows,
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
            Self::OffWhenIdle => &mut lighting.turn_off_when_idle,
            Self::SoftwareEffects => &mut lighting.software_effects,
            Self::BatteryLightsOff => &mut battery.lights_off,
            Self::BatteryDim => &mut battery.dim_lights,
            Self::BatteryPauseFans => &mut battery.pause_fan_control,
            Self::BatteryPauseEffects => &mut battery.pause_effects,
            Self::GlobalHotkeys => global_hotkeys,
            Self::DisableAwcc => disable_awcc_service,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    PollingInterval,
    BatteryRefreshRate,
}

impl Choice {
    pub const ALL: [Self; 2] = [Self::PollingInterval, Self::BatteryRefreshRate];

    pub fn labels(self) -> Vec<String> {
        match self {
            Self::PollingInterval => POLLING_INTERVALS
                .iter()
                .map(|milliseconds| match milliseconds / 1000 {
                    1 => "1 second".to_owned(),
                    seconds => format!("{seconds} seconds"),
                })
                .collect(),
            Self::BatteryRefreshRate => REFRESH_RATES
                .iter()
                .map(|rate| rate.map_or_else(|| "Keep".to_owned(), |hertz| format!("{hertz} Hz")))
                .collect(),
        }
    }

    pub fn selected(self, draft: &Draft) -> Option<usize> {
        match self {
            Self::PollingInterval => POLLING_INTERVALS
                .iter()
                .position(|&value| value == draft.monitoring.polling_milliseconds),
            Self::BatteryRefreshRate => REFRESH_RATES
                .iter()
                .position(|&value| value == draft.battery.refresh_rate),
        }
    }

    pub fn select(self, index: usize, draft: &mut Draft) {
        match self {
            Self::PollingInterval => {
                if let Some(&value) = POLLING_INTERVALS.get(index) {
                    draft.monitoring.polling_milliseconds = value;
                }
            }
            Self::BatteryRefreshRate => {
                if let Some(&value) = REFRESH_RATES.get(index) {
                    draft.battery.refresh_rate = value;
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    DimLevel,
    OffAfterSeconds,
}

impl Number {
    pub const ALL: [Self; 2] = [Self::DimLevel, Self::OffAfterSeconds];

    pub fn range(self) -> (u32, u32) {
        match self {
            Self::DimLevel => DIM_LEVELS,
            Self::OffAfterSeconds => OFF_AFTER_SECONDS,
        }
    }

    pub fn value_mut(self, draft: &mut Draft) -> &mut u32 {
        match self {
            Self::DimLevel => &mut draft.lighting.dim_level,
            Self::OffAfterSeconds => &mut draft.lighting.off_after_seconds,
        }
    }

    /// The value typed text stands for, kept inside the range. `None` if it is
    /// not a whole number.
    pub fn parse(self, text: &str) -> Option<u32> {
        let (min, max) = self.range();
        let typed = text.trim().parse::<i64>().ok()?;
        u32::try_from(typed.clamp(min.into(), max.into())).ok()
    }
}
