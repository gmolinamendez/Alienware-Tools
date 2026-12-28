//! The file, at version 2. Every value goes through the `alien-core` types, so
//! a loaded file is held to the same rules as the app.
//!
//! To add to the file later, raise `VERSION` and give each new field
//! `#[serde(default)]`, so that older files still load. An older app then
//! refuses the newer file and leaves it alone.

mod lights;
mod modes;

use alien_core::{
    AppConfig, AppSettings, CurveData, FanSettings, PowerModes, Profile, ProfileError, Profiles,
    RefreshRate, SavedCurve, Triggers,
};
use serde::{Deserialize, Serialize};

use crate::LoadError;
use lights::LightFile;
use modes::ModesFile;

const FIRST_VERSION: u64 = 1;
const VERSION: u64 = 2;

/// Read first, so that a newer file is not reported as damaged.
#[derive(Deserialize)]
struct Header {
    version: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    version: u64,
    settings: AppSettings,
    shared_fans: FansFile,
    default_profile: String,
    profiles: Vec<ProfileFile>,
    /// Since version 2.
    #[serde(default, deserialize_with = "modes::readable")]
    remembered_modes: Option<ModesFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    name: String,
    priority: bool,
    dim_lights: bool,
    software_effects: bool,
    refresh_rate: Option<RefreshRate>,
    fans: Option<FansFile>,
    lights: Vec<LightFile>,
    triggers: Triggers,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FansFile {
    power_modes: Option<PowerModesFile>,
    curves: Vec<CurveFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PowerModesFile {
    ac: u8,
    battery: Option<u8>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CurveFile {
    fan: usize,
    sensor: usize,
    sensor_name: String,
    /// Temperature and boost. Wider than a curve allows, so that one bad
    /// number refuses its curve and not the file.
    points: Vec<(i64, i64)>,
}

pub(crate) fn decode(bytes: &[u8]) -> Result<AppConfig, LoadError> {
    let header: Header = serde_json::from_slice(bytes).map_err(damaged)?;
    if !(FIRST_VERSION..=VERSION).contains(&header.version) {
        return Err(LoadError::UnknownVersion(header.version));
    }
    let file: ConfigFile = serde_json::from_slice(bytes).map_err(damaged)?;
    config(file).map_err(damaged)
}

pub(crate) fn encode(config: &AppConfig) -> Result<Vec<u8>, serde_json::Error> {
    let profiles = &config.profiles;
    serde_json::to_vec_pretty(&ConfigFile {
        version: VERSION,
        settings: config.settings.clone(),
        shared_fans: FansFile::from(&config.shared_fans),
        default_profile: profiles.default_name().to_owned(),
        profiles: profiles.list().iter().map(ProfileFile::from).collect(),
        remembered_modes: config.remembered_modes.as_ref().map(ModesFile::from),
    })
}

fn damaged(error: impl std::fmt::Display) -> LoadError {
    LoadError::Damaged(error.to_string())
}

fn config(file: ConfigFile) -> Result<AppConfig, Box<dyn std::error::Error>> {
    let profiles = file
        .profiles
        .into_iter()
        .map(profile)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(AppConfig {
        settings: file.settings,
        shared_fans: fans(file.shared_fans)?,
        profiles: Profiles::new(profiles, file.default_profile)?,
        remembered_modes: file.remembered_modes.and_then(ModesFile::checked),
    })
}

fn profile(file: ProfileFile) -> Result<Profile, Box<dyn std::error::Error>> {
    Ok(Profile {
        name: file.name,
        priority: file.priority,
        dim_lights: file.dim_lights,
        software_effects: file.software_effects,
        refresh_rate: file.refresh_rate,
        fans: file.fans.map(fans).transpose()?,
        lights: lights::decode(file.lights)?,
        triggers: file.triggers,
    })
}

fn fans(file: FansFile) -> Result<FanSettings, ProfileError> {
    let curves = file.curves.into_iter().map(|curve| SavedCurve {
        fan: curve.fan,
        sensor: curve.sensor,
        sensor_name: curve.sensor_name,
        curve: CurveData::check(curve.points),
    });
    let power_modes = file.power_modes.map(|modes| PowerModes {
        ac: modes.ac,
        battery: modes.battery,
    });
    FanSettings::new(power_modes, curves.collect())
}

impl From<&Profile> for ProfileFile {
    fn from(profile: &Profile) -> Self {
        Self {
            name: profile.name.clone(),
            priority: profile.priority,
            dim_lights: profile.dim_lights,
            software_effects: profile.software_effects,
            refresh_rate: profile.refresh_rate,
            fans: profile.fans.as_ref().map(FansFile::from),
            lights: lights::encode(&profile.lights),
            triggers: profile.triggers.clone(),
        }
    }
}

impl From<&FanSettings> for FansFile {
    fn from(fans: &FanSettings) -> Self {
        let curves = fans.curves().iter().map(|saved| CurveFile {
            fan: saved.fan,
            sensor: saved.sensor,
            sensor_name: saved.sensor_name.clone(),
            points: saved.curve.points(),
        });
        Self {
            power_modes: fans.power_modes().map(|modes| PowerModesFile {
                ac: modes.ac,
                battery: modes.battery,
            }),
            curves: curves.collect(),
        }
    }
}
