//! The file, at version 3, or 5 where it keeps Full Gaming. Every value goes
//! through the `alien-core` types, so a loaded file is held to the same rules
//! as the app.
//!
//! To add to the file later, raise `VERSION` and give each new field
//! `#[serde(default)]`, so that older files still load. An older app then
//! refuses the newer file and leaves it alone.
//!
//! A new value of an old field needs the same, if an app that reads it as
//! "not chosen" could save the file without it. The version is then raised
//! only for a file that holds the value, so that others stay readable.
//! Version 4 belongs to the settings of the tray icon.

mod cooling;
mod lights;
mod modes;

use alien_core::{
    AppConfig, AppSettings, CoolingChoice, CurveData, FanSettings, PowerModes, Profile,
    ProfileError, Profiles, RefreshRate, SavedCurve, Triggers,
};
use serde::{Deserialize, Serialize};

use crate::LoadError;
use cooling::CoolingFile;
use lights::LightFile;
use modes::ModesFile;

const FIRST_VERSION: u64 = 1;
const VERSION: u64 = 3;
/// Written only if a cooling choice is Full Gaming.
const FULL_GAMING_VERSION: u64 = 5;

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
    /// Since version 3.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "cooling::readable"
    )]
    cooling: Option<CoolingFile>,
    power_modes: Option<PowerModesFile>,
    curves: Vec<CurveEntry>,
}

/// One entry of the list. What cannot be read as a curve costs only itself.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum CurveEntry {
    Curve(CurveFile),
    Unreadable(serde_json::Value),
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

/// A configuration as read, and how many saved curves had to be left out.
#[derive(Debug)]
pub struct Loaded {
    pub config: AppConfig,
    pub lost_curves: usize,
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Loaded, LoadError> {
    let header: Header = serde_json::from_slice(bytes).map_err(damaged)?;
    let known = (FIRST_VERSION..=VERSION).contains(&header.version);
    if !known && header.version != FULL_GAMING_VERSION {
        return Err(LoadError::UnknownVersion(header.version));
    }
    let file: ConfigFile = serde_json::from_slice(bytes).map_err(damaged)?;
    config(file).map_err(damaged)
}

pub(crate) fn encode(config: &AppConfig) -> Result<Vec<u8>, serde_json::Error> {
    let profiles = &config.profiles;
    serde_json::to_vec_pretty(&ConfigFile {
        version: version_of(config),
        settings: config.settings.clone(),
        shared_fans: FansFile::from(&config.shared_fans),
        default_profile: profiles.default_name().to_owned(),
        profiles: profiles.list().iter().map(ProfileFile::from).collect(),
        remembered_modes: config.remembered_modes.as_ref().map(ModesFile::from),
    })
}

fn version_of(config: &AppConfig) -> u64 {
    let profiles = config.profiles.list().iter();
    let own = profiles.filter_map(|profile| profile.fans.as_ref());
    let mut all = own.chain([&config.shared_fans]);
    if all.any(|fans| fans.cooling() == Some(CoolingChoice::FullGaming)) {
        FULL_GAMING_VERSION
    } else {
        VERSION
    }
}

fn damaged(error: impl std::fmt::Display) -> LoadError {
    LoadError::Damaged(error.to_string())
}

fn config(file: ConfigFile) -> Result<Loaded, Box<dyn std::error::Error>> {
    let mut lost_curves = 0;
    let profiles = file
        .profiles
        .into_iter()
        .map(|file| profile(file, &mut lost_curves))
        .collect::<Result<Vec<_>, _>>()?;
    let config = AppConfig {
        settings: file.settings,
        shared_fans: fans(file.shared_fans, &mut lost_curves)?,
        profiles: Profiles::new(profiles, file.default_profile)?,
        remembered_modes: file.remembered_modes.and_then(ModesFile::checked),
    };
    Ok(Loaded {
        config,
        lost_curves,
    })
}

fn profile(
    file: ProfileFile,
    lost_curves: &mut usize,
) -> Result<Profile, Box<dyn std::error::Error>> {
    Ok(Profile {
        name: file.name,
        priority: file.priority,
        dim_lights: file.dim_lights,
        software_effects: file.software_effects,
        refresh_rate: file.refresh_rate,
        fans: file.fans.map(|file| fans(file, lost_curves)).transpose()?,
        lights: lights::decode(file.lights)?,
        triggers: file.triggers,
    })
}

/// Of two curves for one fan and sensor, the first is taken.
fn fans(file: FansFile, lost_curves: &mut usize) -> Result<FanSettings, ProfileError> {
    let mut curves: Vec<SavedCurve> = Vec::new();
    for entry in file.curves {
        let CurveEntry::Curve(curve) = entry else {
            *lost_curves += 1;
            continue;
        };
        let place = (curve.fan, curve.sensor);
        if curves
            .iter()
            .any(|taken| (taken.fan, taken.sensor) == place)
        {
            *lost_curves += 1;
            continue;
        }
        curves.push(SavedCurve {
            fan: curve.fan,
            sensor: curve.sensor,
            sensor_name: curve.sensor_name,
            curve: CurveData::check(curve.points),
        });
    }
    let power_modes = file.power_modes.map(|modes| PowerModes {
        ac: modes.ac,
        battery: modes.battery,
    });
    let cooling = file.cooling.map(CoolingChoice::from);
    Ok(FanSettings::new(power_modes, curves)?.with_cooling(cooling))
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
        let curves = fans.curves().iter().map(|saved| {
            CurveEntry::Curve(CurveFile {
                fan: saved.fan,
                sensor: saved.sensor,
                sensor_name: saved.sensor_name.clone(),
                points: saved.curve.points(),
            })
        });
        Self {
            cooling: fans.cooling().map(CoolingFile::from),
            power_modes: fans.power_modes().map(|modes| PowerModesFile {
                ac: modes.ac,
                battery: modes.battery,
            }),
            curves: curves.collect(),
        }
    }
}
