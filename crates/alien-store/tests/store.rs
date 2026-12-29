//! Loading and saving the file.

mod common;

use std::fs;

use alien_core::{
    AppConfig, AppSettings, ApplicationSettings, Applications, BatterySettings, CoolingSettings,
    CurveData, DeviceId, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, FanSettings,
    LightAddress, LightSetting, LightingSettings, Machine, MonitoringSettings, PowerModes, Profile,
    ProfileLights, Profiles, RememberedModes, Rgb, SavedCurve, ShortcutSettings, SystemSettings,
    Triggers,
};
use alien_store::{LoadError, MAX_FILE_BYTES, SaveError};
use common::{Folder, TestResult};

const VERSION_1: &str = include_str!("fixtures/version-1.json");

fn temporary(folder: &Folder) -> std::path::PathBuf {
    let name = format!("settings.json.{}.tmp", std::process::id());
    folder.path.join(name)
}

fn settings() -> Result<AppSettings, Box<dyn std::error::Error>> {
    Ok(AppSettings {
        application: ApplicationSettings {
            keep_running_when_closed: false,
            start_with_windows: true,
            start_minimised: true,
            check_for_updates: false,
            switch_profiles_automatically: true,
            ignore_desktop: true,
            caps_lock_blink: false,
        },
        monitoring: MonitoringSettings {
            enabled: false,
            polling_interval: 750.try_into()?,
            disk_sensors: false,
        },
        cooling: CoolingSettings {
            forced_control: true,
            restore_previous_power_mode: false,
            overclocking_controls: true,
        },
        lighting: LightingSettings {
            lights_on: false,
            keep_power_lights_on: false,
            dimmed: true,
            dim_level: 10,
            dim_power_lights: true,
            follow_screen_state: true,
            gamma_correction: false,
            names_on_grid: true,
            off_after_seconds: std::num::NonZeroU32::new(30),
            software_effects: false,
        },
        battery: BatterySettings {
            lights_off: true,
            dim_lights: true,
            pause_fan_control: true,
            pause_effects: true,
            refresh_rate: Some(60.try_into()?),
        },
        shortcuts: ShortcutSettings {
            global_hotkeys: false,
        },
        system: SystemSettings {
            disable_awcc_service: true,
        },
    })
}

fn quiet() -> Result<Profile, Box<dyn std::error::Error>> {
    let curve = SavedCurve {
        fan: 1,
        sensor: 2,
        sensor_name: "GPU".to_owned(),
        curve: CurveData::check(vec![(0, 0), (60, 40), (100, 100)]),
    };
    let modes = PowerModes {
        ac: 0,
        battery: Some(161),
    };
    let light = LightSetting {
        light: LightAddress {
            device: DeviceId {
                vendor_id: 6268,
                product_id: 1360,
            },
            light: 3,
        },
        chain: EffectChain::new(vec![EffectAction {
            effect: Effect::Morph,
            colour: Rgb {
                red: 1,
                green: 2,
                blue: 3,
            },
            speed: EffectSpeed(4),
            length: EffectLength(5),
        }])?,
    };
    let applications = vec!["C:\\Games\\game.exe".to_owned(), "D:\\Tools".to_owned()];
    Ok(Profile {
        name: "Quiet".to_owned(),
        priority: true,
        dim_lights: true,
        software_effects: false,
        refresh_rate: Some(165.try_into()?),
        fans: Some(FanSettings::new(Some(modes), vec![curve])?),
        lights: ProfileLights::from_saved(vec![light])?,
        triggers: Triggers {
            ac_power: true,
            battery_power: true,
            key: std::num::NonZeroU8::new(120),
            applications: Applications::try_from(applications)?,
            only_when_active: true,
            lock_screen: true,
        },
    })
}

fn remembered() -> RememberedModes {
    let machine = Machine {
        model: "Alienware m16 R1".to_owned(),
        bios: "1.37.0".to_owned(),
    };
    RememberedModes::new(machine, 5, [(1, 0xa0), (3, 0xa1)])
}

/// Every value differs from its default.
fn config() -> Result<AppConfig, Box<dyn std::error::Error>> {
    let shared = PowerModes {
        ac: 160,
        battery: None,
    };
    Ok(AppConfig {
        settings: settings()?,
        shared_fans: FanSettings::new(Some(shared), Vec::new())?,
        profiles: Profiles::new(vec![quiet()?], "Quiet".to_owned())?,
        remembered_modes: Some(remembered()),
    })
}

#[test]
fn what_is_saved_loads_again() -> TestResult {
    let folder = Folder::new()?;
    assert!(folder.store.load()?.is_none());

    folder.store.save(&config()?)?;

    assert_eq!(folder.store.load()?, Some(config()?));
    Ok(())
}

/// A later version of the app has to keep reading this file.
#[test]
fn a_version_1_file_loads() -> TestResult {
    let folder = Folder::new()?;
    folder.write(VERSION_1)?;

    let mut before_modes_were_saved = AppConfig {
        remembered_modes: None,
        ..config()?
    };
    // A switch the file is too old to have starts on.
    before_modes_were_saved
        .settings
        .application
        .keep_running_when_closed = true;
    assert_eq!(folder.store.load()?, Some(before_modes_were_saved));
    Ok(())
}

#[test]
fn a_bad_saved_mode_drops_its_entry_and_not_the_file() -> TestResult {
    let folder = Folder::new()?;
    folder.store.save(&config()?)?;
    let text = folder.text()?;
    let codes = text.find("\"codes\"").ok_or("no codes")?;
    let (before, after) = text.split_at(codes);
    let changed_codes = format!("{before}{}", after.replacen("161", "70000", 1));
    assert!(changed_codes != text);
    folder.write(&changed_codes)?;

    let loaded = folder.store.load()?.ok_or("no file")?;

    let kept = loaded.remembered_modes.ok_or("no modes")?;
    assert_eq!(kept.codes().iter().collect::<Vec<_>>(), [(&1, &0xa0)]);
    Ok(())
}

/// The settings as saved, with another section in place of the saved modes.
fn saved_with_modes(folder: &Folder, section: &str) -> TestResult {
    folder.store.save(&config()?)?;
    let text = folder.text()?;
    let start = text.find("\"remembered_modes\"").ok_or("no section")?;
    // The section is the last thing in the file.
    let changed = format!("{}\"remembered_modes\": {section}\n}}", &text[..start]);
    folder.write(&changed)?;
    Ok(())
}

fn section(codes: &str) -> String {
    format!(
        "{{\"model\": \"Alienware m16 R1\", \"bios\": \"1.37.0\", \
         \"power_states\": 5, \"codes\": {codes}}}"
    )
}

#[test]
fn a_bad_section_of_modes_is_dropped_and_the_rest_loads() -> TestResult {
    let folder = Folder::new()?;
    let without_modes = AppConfig {
        remembered_modes: None,
        ..config()?
    };
    let bad = [
        "7".to_owned(),
        "[]".to_owned(),
        "{\"model\": \"Alienware m16 R1\"}".to_owned(),
        section("\"none\""),
        section("[[1]]"),
        section("[[1, 160.5]]"),
        section("[[1, 160]], \"newer\": true"),
        // Longer than a true list can be.
        section(&format!("[{}]", ["[1, 160]"; 257].join(", "))),
    ];
    for bad in bad {
        saved_with_modes(&folder, &bad)?;

        assert_eq!(folder.store.load()?.as_ref(), Some(&without_modes), "{bad}");
        fs::remove_file(folder.store.path())?;
    }

    saved_with_modes(
        &folder,
        &section(&format!("[{}]", ["[1, 160]"; 256].join(", "))),
    )?;
    let kept = folder
        .store
        .load()?
        .and_then(|loaded| loaded.remembered_modes);
    let codes = kept.ok_or("no modes")?;
    assert_eq!(codes.codes().iter().collect::<Vec<_>>(), [(&1, &0xa0)]);
    Ok(())
}

#[test]
fn a_damaged_file_is_kept_until_it_is_set_aside() -> TestResult {
    let folder = Folder::new()?;
    let mut kept = Vec::new();
    for damaged in ["{\"version\": 1, \"settings\"", "not a settings file"] {
        folder.write(damaged)?;
        assert!(matches!(folder.store.load(), Err(LoadError::Damaged(_))));
        let refused = folder.store.save(&AppConfig::default());
        assert!(matches!(refused, Err(SaveError::ExistingFile(_))));
        assert_eq!(folder.text()?, damaged);

        kept.push((folder.store.set_aside()?, damaged));
        folder.store.save(&AppConfig::default())?;
        assert_eq!(folder.store.load()?, Some(AppConfig::default()));
    }
    for (backup, damaged) in kept {
        assert_eq!(fs::read_to_string(backup)?, damaged);
    }
    Ok(())
}

#[test]
fn a_file_from_another_version_is_refused_and_not_changed() -> TestResult {
    let folder = Folder::new()?;
    for (version, text) in [
        (5, "{\"version\": 5, \"something_new\": true}"),
        (0, "{\"version\": 0}"),
    ] {
        folder.write(text)?;

        let loaded = folder.store.load();
        let saved = folder.store.save(&AppConfig::default());

        assert!(matches!(loaded, Err(LoadError::UnknownVersion(v)) if v == version));
        assert!(matches!(
            saved,
            Err(SaveError::ExistingFile(LoadError::UnknownVersion(_)))
        ));
        assert_eq!(folder.text()?, text);
    }
    Ok(())
}

#[test]
fn a_file_that_cannot_be_read_is_not_taken_as_missing() -> TestResult {
    let folder = Folder::new()?;
    fs::create_dir(folder.store.path())?;

    assert!(matches!(folder.store.load(), Err(LoadError::Read(_))));
    let saved = folder.store.save(&AppConfig::default());
    assert!(matches!(saved, Err(SaveError::ExistingFile(_))));
    Ok(())
}

#[test]
fn an_oversized_file_is_not_read_or_written() -> TestResult {
    let folder = Folder::new()?;
    let padding = " ".repeat(usize::try_from(MAX_FILE_BYTES)?);
    folder.write(&format!("{VERSION_1}{padding}"))?;
    assert!(matches!(folder.store.load(), Err(LoadError::TooLarge)));
    folder.store.set_aside()?;

    let long = vec![format!("C:\\{}", "a".repeat(1000)); 64];
    let profiles = (0..20).map(|number| {
        let mut profile = Profile::new(format!("Profile {number}"));
        profile.triggers.applications = Applications::try_from(long.clone())?;
        Ok(profile)
    });
    let profiles = profiles.collect::<Result<Vec<_>, alien_core::TriggerError>>()?;
    let large = AppConfig {
        profiles: Profiles::new(profiles, "Profile 0".to_owned())?,
        ..AppConfig::default()
    };

    assert!(matches!(
        folder.store.save(&large),
        Err(SaveError::TooLarge)
    ));
    assert!(folder.store.load()?.is_none());
    Ok(())
}

#[test]
fn a_half_written_temporary_file_is_ignored() -> TestResult {
    let folder = Folder::new()?;
    folder.store.save(&config()?)?;
    let left_over = temporary(&folder);
    fs::write(&left_over, "{\"version\": 1, \"set")?;

    assert_eq!(folder.store.load()?, Some(config()?));
    folder.store.save(&AppConfig::default())?;

    assert_eq!(folder.store.load()?, Some(AppConfig::default()));
    assert!(!left_over.exists());
    Ok(())
}

#[test]
fn saves_at_the_same_time_do_not_disturb_each_other() -> TestResult {
    let folder = Folder::new()?;
    let config = config()?;
    let save_often = || {
        let store = alien_store::Store::new(&folder.path);
        (0..50).try_for_each(|_| store.save(&config))
    };

    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(save_often);
        let second = scope.spawn(save_often);
        (first.join(), second.join())
    });

    first.map_err(|_| "a save panicked")??;
    second.map_err(|_| "a save panicked")??;
    assert_eq!(folder.store.load()?, Some(config));
    Ok(())
}

#[test]
fn a_save_that_fails_leaves_the_old_file() -> TestResult {
    let folder = Folder::new()?;
    folder.store.save(&config()?)?;
    let before = folder.text()?;
    // Nothing can be written to the temporary file.
    fs::create_dir(temporary(&folder))?;

    let saved = folder.store.save(&AppConfig::default());

    assert!(matches!(saved, Err(SaveError::Write(_))));
    assert_eq!(folder.text()?, before);
    Ok(())
}
