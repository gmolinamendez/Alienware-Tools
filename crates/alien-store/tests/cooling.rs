//! The cooling choice in the file.

mod common;

use alien_core::{AppConfig, CoolingChoice, FanSettings, PowerModes, Profile, Profiles};
use common::{Folder, TestResult};

const CHOICES: [CoolingChoice; 5] = [
    CoolingChoice::Quiet,
    CoolingChoice::Balanced,
    CoolingChoice::Maximum,
    CoolingChoice::Custom,
    CoolingChoice::FullGaming,
];

/// The same choice for the shared settings and for one profile.
fn config(cooling: Option<CoolingChoice>) -> Result<AppConfig, Box<dyn std::error::Error>> {
    let modes = PowerModes {
        ac: 163,
        battery: None,
    };
    let fans = FanSettings::new(Some(modes), Vec::new())?.with_cooling(cooling);
    let mut profile = Profile::new("Night");
    profile.fans = Some(fans.clone());
    Ok(AppConfig {
        shared_fans: fans,
        profiles: Profiles::new(vec![profile], "Night".to_owned())?,
        ..AppConfig::default()
    })
}

#[test]
fn every_choice_is_saved_and_loads_again() -> TestResult {
    let folder = Folder::new()?;
    for choice in CHOICES {
        folder.store.save(&config(Some(choice))?)?;

        assert_eq!(folder.store.load()?, Some(config(Some(choice))?));
    }
    Ok(())
}

/// A quiet mode code alone is not a choice, so nothing is worked out from it.
#[test]
fn a_file_of_an_older_version_has_no_choice_and_loses_nothing() -> TestResult {
    let folder = Folder::new()?;
    folder.store.save(&config(None)?)?;
    let saved = folder.text()?;
    assert!(
        !saved.contains("cooling\": null"),
        "an empty key was written"
    );
    let older = saved.replacen("\"version\": 4", "\"version\": 2", 1);
    assert_ne!(older, saved);
    folder.write(&older)?;

    assert_eq!(folder.store.load()?, Some(config(None)?));
    Ok(())
}

#[test]
fn a_value_the_app_does_not_know_is_no_choice_and_costs_nothing_else() -> TestResult {
    let folder = Folder::new()?;
    folder.store.save(&config(Some(CoolingChoice::Custom))?)?;
    let saved = folder.text()?;
    for bad in ["\"turbo\"", "\"Quiet\"", "7", "null", "[]", "{}"] {
        let changed = saved.replace("\"custom\"", bad);
        assert_ne!(changed, saved);
        folder.write(&changed)?;

        let loaded = folder.store.load_reporting()?.ok_or("no file")?;

        assert_eq!(loaded.config, config(None)?, "{bad}");
        assert_eq!(loaded.lost_curves, 0, "{bad}");
    }
    Ok(())
}

/// An app that would read Full Gaming as no choice must not save over it.
#[test]
fn only_a_file_that_keeps_full_gaming_has_the_newer_version() -> TestResult {
    let folder = Folder::new()?;
    folder
        .store
        .save(&config(Some(CoolingChoice::FullGaming))?)?;
    assert!(folder.text()?.contains("\"version\": 5"));

    folder.store.save(&config(Some(CoolingChoice::Custom))?)?;

    assert!(folder.text()?.contains("\"version\": 4"));
    Ok(())
}
