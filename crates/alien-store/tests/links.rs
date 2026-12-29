//! A normal program must not be able to send an elevated app's writes
//! elsewhere.

mod common;

use std::fs;
use std::io::{self, Write as _};
use std::path::Path;
use std::process::Command;

use alien_core::AppConfig;
use alien_store::{FolderError, LoadError, SaveError, Store, pin_folder};
use common::{Folder, TestResult};

/// A junction needs no special right, unlike a symbolic link.
fn junction(link: &Path, target: &Path) -> io::Result<()> {
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([link, target])
        .output()?;
    if made.status.success() {
        Ok(())
    } else {
        Err(io::Error::other("mklink failed"))
    }
}

/// Both refused, and nothing put where the junction points.
fn assert_refused(store: &Store, target: &Path) -> TestResult {
    let loaded = store.load();
    let saved = store.save(&AppConfig::default());

    assert!(matches!(
        loaded,
        Err(LoadError::Folder(FolderError::Link(_)))
    ));
    assert!(matches!(
        saved,
        Err(SaveError::ExistingFile(LoadError::Folder(
            FolderError::Link(_)
        ))) | Err(SaveError::Folder(FolderError::Link(_)))
    ));
    assert_eq!(fs::read_dir(target)?.count(), 0);
    Ok(())
}

#[test]
fn a_junction_as_the_app_folder_is_refused() -> TestResult {
    let folder = Folder::new()?;
    let target = folder.path.join("target");
    let app = folder.path.join("app");
    fs::create_dir(&target)?;
    junction(&app, &target)?;

    assert_refused(&Store::new(&app), &target)
}

#[test]
fn a_junction_above_the_app_folder_is_refused() -> TestResult {
    let folder = Folder::new()?;
    let target = folder.path.join("target");
    let parent = folder.path.join("parent");
    fs::create_dir(&target)?;
    junction(&parent, &target)?;

    assert_refused(&Store::new(parent.join("app")), &target)
}

#[test]
fn a_junction_in_place_of_the_settings_file_is_refused() -> TestResult {
    let folder = Folder::new()?;
    let target = folder.path.join("target");
    fs::create_dir(&target)?;
    junction(&folder.store.path(), &target)?;

    assert_refused(&folder.store, &target)?;
    assert!(folder.store.set_aside().is_err());
    assert!(fs::symlink_metadata(folder.store.path()).is_ok());
    Ok(())
}

#[test]
fn a_junction_in_place_of_the_temporary_file_is_refused() -> TestResult {
    let folder = Folder::new()?;
    let target = folder.path.join("target");
    fs::create_dir(&target)?;
    let temporary = format!("settings.json.{}.tmp", std::process::id());
    junction(&folder.path.join(temporary), &target)?;

    let saved = folder.store.save(&AppConfig::default());

    assert!(matches!(
        saved,
        Err(SaveError::Folder(FolderError::Link(_)))
    ));
    assert_eq!(fs::read_dir(&target)?.count(), 0);
    Ok(())
}

#[test]
fn a_backup_is_never_written_through_a_link() -> TestResult {
    let folder = Folder::new()?;
    folder.store.save(&AppConfig::default())?;
    let text = folder.text()?;
    let damaged = text.replace("\"curves\": []", "\"curves\": [7]");
    assert_ne!(damaged, text);
    folder.write(&damaged)?;
    let kept = |number| folder.path.join(format!("settings.json.kept-{number}"));
    // Points at nothing, so a check that follows it finds the name free.
    let elsewhere = folder.path.join("elsewhere");
    junction(&kept(1), &elsewhere)?;

    folder.store.save(&AppConfig::default())?;

    assert!(!elsewhere.exists());
    assert_eq!(fs::read_to_string(kept(2))?, damaged);
    Ok(())
}

/// Making a symbolic link needs Developer Mode or administrator rights.
#[cfg(windows)]
#[test]
fn a_symbolic_link_to_a_file_is_refused_and_its_target_untouched() -> TestResult {
    let folder = Folder::new()?;
    let target = folder.path.join("target.txt");
    fs::write(&target, "untouched")?;
    let temporary = format!("settings.json.{}.tmp", std::process::id());
    let places = [folder.store.path(), folder.path.join(temporary)];
    for place in places {
        if let Err(error) = std::os::windows::fs::symlink_file(&target, &place) {
            // Not captured by the test runner, unlike `eprintln!`.
            writeln!(io::stderr(), "SKIPPED the symbolic link test: {error}")?;
            return Ok(());
        }

        assert!(folder.store.save(&AppConfig::default()).is_err());

        assert_eq!(fs::read_to_string(&target)?, "untouched");
        fs::remove_file(&place)?;
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_pinned_folder_cannot_be_moved() -> TestResult {
    let folder = Folder::new()?;
    let parent = folder.path.join("parent");
    let app = parent.join("app");
    let pin = pin_folder(&app)?;

    assert!(fs::rename(&app, parent.join("moved")).is_err());
    assert!(fs::rename(&parent, folder.path.join("moved")).is_err());
    assert_eq!(fs::read_dir(&app)?.count(), 1);
    // Nor can the pin be deleted, which would leave the folder empty.
    for entry in fs::read_dir(&app)? {
        assert!(fs::remove_file(entry?.path()).is_err());
    }

    drop(pin);
    assert_eq!(fs::read_dir(&app)?.count(), 0);
    fs::rename(&app, parent.join("moved"))?;
    Ok(())
}
