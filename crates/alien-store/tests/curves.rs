//! A damaged saved curve costs only itself, and the file that had it is kept.

mod common;

use alien_core::{AppConfig, CurveData, FanSettings, SavedCurve};
use common::{Folder, TestResult};
use serde_json::{Value, json};

fn curve(fan: usize) -> SavedCurve {
    SavedCurve {
        fan,
        sensor: 0,
        sensor_name: "CPU".to_owned(),
        curve: CurveData::check(vec![(0, 0), (100, 100)]),
    }
}

fn config(curves: Vec<SavedCurve>) -> Result<AppConfig, Box<dyn std::error::Error>> {
    let mut config = AppConfig {
        shared_fans: FanSettings::new(None, curves)?,
        ..AppConfig::default()
    };
    config.settings.lighting.dim_level = 7;
    Ok(config)
}

#[test]
fn an_unreadable_curve_is_left_out_and_the_rest_loads() -> TestResult {
    let good =
        json!({ "fan": 1, "sensor": 0, "sensor_name": "CPU", "points": [[0, 0], [100, 100]] });
    let bad = [
        json!(7),
        json!({ "fan": -1, "sensor": 0, "sensor_name": "CPU", "points": [] }),
        json!({ "fan": 0, "sensor": 0, "points": [] }),
        json!({ "fan": 0, "sensor": 0, "sensor_name": "CPU", "points": "none" }),
        json!({ "fan": 0, "sensor": 0, "sensor_name": "CPU", "points": [], "newer": true }),
        // The same place as the good one.
        good.clone(),
    ];
    for bad in bad {
        let folder = Folder::new()?;
        folder.store.save(&config(Vec::new())?)?;
        let mut file: Value = serde_json::from_str(&folder.text()?)?;
        file["shared_fans"]["curves"] = json!([good, bad]);
        folder.write(&file.to_string())?;

        let loaded = folder.store.load_reporting()?.ok_or("nothing")?;

        assert_eq!(loaded.lost_curves, 1, "{bad}");
        assert_eq!(loaded.config, config(vec![curve(1)])?, "{bad}");
    }
    Ok(())
}

#[test]
fn saving_over_a_file_with_a_lost_curve_keeps_a_copy_once() -> TestResult {
    let folder = Folder::new()?;
    folder.store.save(&config(Vec::new())?)?;
    let mut file: Value = serde_json::from_str(&folder.text()?)?;
    file["shared_fans"]["curves"] = json!(["damaged"]);
    folder.write(&file.to_string())?;
    let damaged = folder.text()?;

    folder.store.save(&config(vec![curve(0)])?)?;
    folder.store.save(&config(vec![curve(1)])?)?;

    let kept = |number| folder.path.join(format!("settings.json.kept-{number}"));
    assert_eq!(std::fs::read_to_string(kept(1))?, damaged);
    assert!(!kept(2).exists());
    assert_eq!(folder.store.load()?, Some(config(vec![curve(1)])?));
    Ok(())
}
