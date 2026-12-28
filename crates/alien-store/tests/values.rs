//! What a loaded file is refused for.

mod common;

use alien_core::{
    AppConfig, CurveData, CurveError, CurvePoint, DetectedDevice, DetectedLight, DeviceId, Effect,
    EffectAction, EffectChain, EffectLength, EffectSpeed, FanSettings, LightAddress, LightSetting,
    LightingInventory, ProfileError, ProfileLights, Rgb, SavedCurve,
};
use alien_store::LoadError;
use common::{Folder, TestResult};
use serde_json::{Value, json};

/// Saves the default configuration, changes the JSON and writes it back.
fn write_changed(folder: &Folder, change: impl FnOnce(&mut Value)) -> TestResult {
    folder.store.save(&AppConfig::default())?;
    let mut json: Value = serde_json::from_str(&folder.text()?)?;
    change(&mut json);
    folder.write(&serde_json::to_string(&json)?)?;
    Ok(())
}

fn refused(change: impl FnOnce(&mut Value)) -> Result<bool, Box<dyn std::error::Error>> {
    let folder = Folder::new()?;
    write_changed(&folder, change)?;
    Ok(matches!(folder.store.load(), Err(LoadError::Damaged(_))))
}

fn curve(fan: usize, points: Value) -> Value {
    json!({ "fan": fan, "sensor": 0, "sensor_name": "CPU", "points": points })
}

#[test]
fn a_bad_curve_is_refused_alone_and_kept_as_it_was() -> TestResult {
    let out_of_range =
        |temperature, boost| CurveError::OutOfRange(CurvePoint::new(temperature, boost));
    let cases = [
        (vec![(0, 0)], CurveError::TooFewPoints),
        (vec![(0, 0), (50, 300), (100, 100)], out_of_range(50, 255)),
        (vec![(0, -5), (100, 100)], out_of_range(0, 0)),
        (vec![(0, 0), (50, 101), (100, 100)], out_of_range(50, 101)),
        (
            vec![(0, 0), (60, 1), (40, 2), (100, 3)],
            CurveError::Unordered,
        ),
        (vec![(0, 0), (90, 100)], CurveError::MissingEndpoint),
    ];
    let folder = Folder::new()?;
    write_changed(&folder, |file| {
        let mut curves: Vec<Value> = cases
            .iter()
            .enumerate()
            .map(|(fan, (points, _))| curve(fan, json!(points)))
            .collect();
        curves.push(curve(cases.len(), json!([[0, 0], [100, 100]])));
        file["shared_fans"]["curves"] = Value::Array(curves);
    })?;

    let loaded = folder.store.load()?.ok_or("nothing")?;
    folder.store.save(&loaded)?;
    let saved = folder.store.load()?.ok_or("nothing")?;

    let curves = saved.shared_fans.curves();
    for (saved, (points, reason)) in curves.iter().zip(&cases) {
        let expected = CurveData::Refused {
            points: points.clone(),
            reason: *reason,
        };
        assert_eq!(saved.curve, expected);
    }
    assert!(matches!(
        curves.last().map(|saved| &saved.curve),
        Some(CurveData::Usable(_))
    ));
    assert_eq!(loaded, saved);
    Ok(())
}

#[test]
fn fields_the_file_does_not_have_are_refused() -> TestResult {
    let places = [
        "",
        "/settings",
        "/settings/cooling",
        "/shared_fans",
        "/profiles/0",
    ];
    for place in places {
        for name in ["tcc", "xmp"] {
            let add = |file: &mut Value| {
                if let Some(object) = file.pointer_mut(place) {
                    object[name] = json!(1);
                }
            };
            assert!(refused(add)?, "{name} at {place:?}");
        }
    }
    Ok(())
}

#[test]
fn values_the_app_would_not_accept_are_refused() -> TestResult {
    let light = |actions: Value| json!([{ "vendor_id": 1, "product_id": 2, "light": 3, "actions": actions }]);
    let action = json!({ "effect": "color", "colour": [0, 0, 0], "speed": 0, "length": 0 });
    let cases = [
        ("/settings/battery/refresh_rate", json!(61)),
        ("/settings/monitoring/polling_interval", json!(0)),
        ("/settings/lighting/off_after_seconds", json!(0)),
        ("/profiles/0/refresh_rate", json!(30)),
        ("/profiles/0/triggers/key", json!(0)),
        ("/profiles/0/lights", light(json!([]))),
        ("/profiles/0/lights", light(Value::Array(vec![action; 10]))),
        ("/default_profile", json!("Gone")),
    ];
    for (place, value) in cases {
        let set = |file: &mut Value| {
            if let Some(target) = file.pointer_mut(place) {
                *target = value.clone();
            }
        };
        assert!(refused(set)?, "{value} at {place}");
    }
    Ok(())
}

#[test]
fn a_blank_profile_name_is_refused() -> TestResult {
    assert!(refused(|file| {
        file["profiles"][0]["name"] = json!("  ");
        file["default_profile"] = json!("  ");
    })?);
    Ok(())
}

#[test]
fn repeated_entries_are_refused() -> TestResult {
    assert!(refused(|file| {
        let profile = file["profiles"][0].clone();
        file["profiles"] = json!([profile, profile]);
    })?);
    assert!(refused(|file| {
        let one = curve(0, json!([[0, 0], [100, 100]]));
        file["shared_fans"]["curves"] = json!([one, one]);
    })?);
    assert!(refused(|file| {
        let action = json!({ "effect": "color", "colour": [0, 0, 0], "speed": 0, "length": 0 });
        let one = json!({ "vendor_id": 1, "product_id": 2, "light": 3, "actions": [action] });
        file["profiles"][0]["lights"] = json!([one, one]);
    })?);
    Ok(())
}

#[test]
fn only_local_application_paths_are_accepted() -> TestResult {
    let long = format!("C:\\{}", "a".repeat(1022));
    let bad = [
        "",
        "game.exe",
        "C:game.exe",
        "\\\\server\\share\\game.exe",
        "1:\\game.exe",
        "CC:\\game.exe",
        "C:\\game.exe\n",
        "C:\\game.exe:stream",
        "C:\\\"game.exe",
        &long,
    ];
    for path in bad {
        let set = |file: &mut Value| {
            file["profiles"][0]["triggers"]["applications"] = json!([path]);
        };
        assert!(refused(set)?, "{path:?}");
    }
    let many = |count| {
        move |file: &mut Value| {
            file["profiles"][0]["triggers"]["applications"] = json!(vec!["C:\\a"; count]);
        }
    };
    assert!(!refused(many(64))?);
    assert!(refused(many(65))?);
    Ok(())
}

#[test]
fn two_curves_for_one_fan_and_sensor_are_refused() {
    let saved = SavedCurve {
        fan: 1,
        sensor: 2,
        sensor_name: String::new(),
        curve: CurveData::check(vec![(0, 0), (100, 100)]),
    };
    let twice = FanSettings::new(None, vec![saved.clone(), saved]);

    assert_eq!(
        twice,
        Err(ProfileError::RepeatedCurve { fan: 1, sensor: 2 })
    );
}

#[test]
fn lights_chosen_in_the_app_cannot_be_power_buttons() -> TestResult {
    let light = |id, power_button| DetectedLight {
        id,
        name: String::new(),
        power_button,
        indicator: false,
    };
    let inventory = LightingInventory {
        devices: vec![DetectedDevice {
            index: 0,
            name: String::new(),
            vendor_id: 1,
            product_id: 2,
            api_version: Some(4),
            lights: vec![light(0, false), light(1, true)],
        }],
        keyboard_not_found: false,
        names_unchecked: false,
        zones: Vec::new(),
    };
    let action = EffectAction {
        effect: Effect::Color,
        colour: Rgb {
            red: 0,
            green: 0,
            blue: 0,
        },
        speed: EffectSpeed(0),
        length: EffectLength(0),
    };
    let chain = EffectChain::new(vec![action])?;
    let address = |light| LightAddress {
        device: DeviceId {
            vendor_id: 1,
            product_id: 2,
        },
        light,
    };
    let choose = |id| {
        let setting = LightSetting {
            light: address(id),
            chain: chain.clone(),
        };
        ProfileLights::new(&inventory, vec![setting])
    };

    assert!(choose(0).is_ok());
    assert_eq!(choose(1), Err(ProfileError::PowerButtonLight(address(1))));
    assert_eq!(choose(2), Err(ProfileError::UnknownLight(address(2))));
    Ok(())
}
