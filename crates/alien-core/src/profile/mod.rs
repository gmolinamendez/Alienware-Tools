//! Named profiles (docs/architecture/ui-design-system.md, sections 1.3 and
//! 4.4). A profile is only data: nothing here applies one.

mod fans;
mod lights;
mod maximum;
mod triggers;

pub use fans::{CoolingChoice, CurveData, FanSettings, PowerModes, SavedCurve};
pub use lights::{LightSetting, ProfileLights};
pub use maximum::flat_out;
pub use triggers::{
    ApplicationPath, Applications, MAX_APPLICATIONS, MAX_PATH_CHARACTERS, TriggerError, Triggers,
};

use crate::{AppSettings, LightAddress, RefreshRate, RememberedModes};

const DEFAULT_NAME: &str = "Default";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    #[error("a profile needs a name")]
    EmptyName,
    #[error("two profiles are called {0:?}")]
    RepeatedName(String),
    #[error("the default profile {0:?} does not exist")]
    NoDefault(String),
    #[error("fan {fan} has two curves for sensor {sensor}")]
    RepeatedCurve { fan: usize, sensor: usize },
    #[error("{0:?} is set twice")]
    RepeatedLight(LightAddress),
    #[error("{0:?} is not in the lighting inventory")]
    UnknownLight(LightAddress),
    #[error("{0:?} is a power button, which a profile cannot hold")]
    PowerButtonLight(LightAddress),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub priority: bool,
    pub dim_lights: bool,
    pub software_effects: bool,
    /// `None` keeps the current rate.
    pub refresh_rate: Option<RefreshRate>,
    /// `None` when the profile does not keep its own fan settings, and the
    /// shared ones apply.
    pub fans: Option<FanSettings>,
    pub lights: ProfileLights,
    pub triggers: Triggers,
}

impl Profile {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            priority: false,
            dim_lights: false,
            software_effects: true,
            refresh_rate: None,
            fans: None,
            lights: ProfileLights::default(),
            triggers: Triggers::default(),
        }
    }
}

/// At least one profile, with unique names, one of them the default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profiles {
    list: Vec<Profile>,
    default_name: String,
}

impl Profiles {
    pub fn new(list: Vec<Profile>, default_name: String) -> Result<Self, ProfileError> {
        for (position, profile) in list.iter().enumerate() {
            if profile.name.trim().is_empty() {
                return Err(ProfileError::EmptyName);
            }
            let mut later = list.iter().skip(position + 1);
            if later.any(|other| other.name == profile.name) {
                return Err(ProfileError::RepeatedName(profile.name.clone()));
            }
        }
        if !list.iter().any(|profile| profile.name == default_name) {
            return Err(ProfileError::NoDefault(default_name));
        }
        Ok(Self { list, default_name })
    }

    pub fn list(&self) -> &[Profile] {
        &self.list
    }

    pub fn default_name(&self) -> &str {
        &self.default_name
    }
}

impl Default for Profiles {
    fn default() -> Self {
        Self {
            list: vec![Profile::new(DEFAULT_NAME)],
            default_name: DEFAULT_NAME.to_owned(),
        }
    }
}

/// Everything the app saves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppConfig {
    pub settings: AppSettings,
    /// For the profiles that do not keep their own.
    pub shared_fans: FanSettings,
    pub profiles: Profiles,
    /// Learned by the app, not chosen by the user.
    pub remembered_modes: Option<RememberedModes>,
}
