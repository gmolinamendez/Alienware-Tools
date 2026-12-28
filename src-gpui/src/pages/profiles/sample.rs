//! Made-up profiles for the tests.

use alien_core::{
    AppConfig, Applications, CoolingChoice, CurveData, DetectedDevice, Effect, EffectAction,
    EffectChain, EffectLength, EffectSpeed, FanSettings, LightAddress, LightSetting, PowerModes,
    Profile, ProfileError, ProfileLights, Profiles, Rgb, SavedCurve,
};

const BALANCED: u8 = 160;
const QUIET: u8 = 163;

pub fn config() -> AppConfig {
    AppConfig {
        remembered_modes: None,
        profiles: profiles().unwrap_or_default(),
        ..AppConfig::default()
    }
}

fn profiles() -> Result<Profiles, ProfileError> {
    let mut gaming = Profile::new("Gaming");
    gaming.priority = true;
    gaming.software_effects = false;
    gaming.fans = Some(fans()?);
    gaming.lights = lights()?;
    gaming.triggers.ac_power = true;
    let paths = vec!["C:\\Games".to_string()];
    gaming.triggers.applications = Applications::try_from(paths).unwrap_or_default();
    let mut travel = Profile::new("Battery");
    travel.dim_lights = true;
    travel.triggers.battery_power = true;
    Profiles::new(
        vec![Profile::new("Default"), gaming, travel],
        "Default".into(),
    )
}

fn fans() -> Result<FanSettings, ProfileError> {
    let curve = |fan, sensor, name: &str, points| SavedCurve {
        fan,
        sensor,
        sensor_name: name.to_string(),
        curve: CurveData::check(points),
    };
    FanSettings::new(
        Some(PowerModes {
            ac: BALANCED,
            battery: Some(QUIET),
        }),
        vec![
            curve(
                0,
                0,
                "CPU Internal Thermistor",
                vec![(0, 0), (60, 40), (100, 100)],
            ),
            curve(1, 1, "GPU Internal Thermistor", vec![(0, 0), (90, 120)]),
        ],
    )
    .map(|fans| fans.with_cooling(Some(CoolingChoice::Custom)))
}

fn lights() -> Result<ProfileLights, ProfileError> {
    let device = DetectedDevice {
        index: 0,
        name: String::new(),
        vendor_id: 0x187c,
        product_id: 0x0550,
        api_version: Some(4),
        lights: Vec::new(),
    }
    .id();
    let action = EffectAction {
        effect: Effect::Color,
        colour: Rgb {
            red: 0,
            green: 200,
            blue: 180,
        },
        speed: EffectSpeed(0),
        length: EffectLength(0),
    };
    let settings = EffectChain::new(vec![action])
        .into_iter()
        .map(|chain| LightSetting {
            light: LightAddress { device, light: 0 },
            chain,
        });
    ProfileLights::from_saved(settings.collect())
}
