//! The whole way from the release list to a checked file, against a stand-in
//! for GitHub and with a key made for these tests only.

mod stand_in;

use std::error::Error;
use std::fs;

use alien_update::{PublicKey, UpdateError, Version, check, download, remove_downloads};
use stand_in::{Release, StandIn, test_key};

type Outcome = Result<(), Box<dyn Error>>;

fn running() -> Result<Version, &'static str> {
    Version::parse("0.1.0.2").ok_or("version")
}

#[test]
fn the_newest_signed_preview_is_downloaded_and_cannot_be_changed() -> Outcome {
    let github = StandIn::new(&[Release::signed(3), Release::signed(4), Release::signed(1)]);
    let update = check(&github, &test_key()?, running()?)?.ok_or("no update")?;
    assert_eq!(update.version.to_string(), "0.1.0.4");

    let folder = tempfile_folder("download")?;
    let ready = download(&github, &update, &folder)?;
    assert_eq!(fs::read(ready.path())?, b"setup of 4");
    if cfg!(windows) {
        assert!(fs::write(ready.path(), b"other").is_err());
        assert!(fs::remove_file(ready.path()).is_err());
    }
    drop(ready);
    remove_downloads(&folder)?;
    assert!(!folder.exists());
    Ok(())
}

/// The lock must not stop Windows from starting the file.
#[cfg(windows)]
#[test]
fn the_locked_download_can_be_started() -> Outcome {
    // This test program itself, which only lists its tests when asked.
    let program = fs::read(std::env::current_exe()?)?;
    let github = StandIn::new(&[Release::with_setup(3, program)]);
    let update = check(&github, &test_key()?, running()?)?.ok_or("no update")?;
    let folder = tempfile_folder("started")?;
    let ready = download(&github, &update, &folder)?;
    let ran = std::process::Command::new(ready.path())
        .arg("--list")
        .output()?;
    assert!(ran.status.success());
    drop(ready);
    remove_downloads(&folder)?;
    Ok(())
}

#[test]
fn the_same_an_older_an_unsigned_and_a_draft_release_are_no_update() -> Outcome {
    let unsigned = Release {
        assets: vec!["alienware-tools-setup.exe"],
        ..Release::signed(8)
    };
    let draft = Release {
        draft: true,
        ..Release::signed(9)
    };
    let github = StandIn::new(&[Release::signed(2), Release::signed(1), unsigned, draft]);
    assert!(check(&github, &test_key()?, running()?)?.is_none());
    Ok(())
}

#[test]
fn a_manifest_of_another_key_is_refused() -> Outcome {
    let github = StandIn::new(&[Release::signed(3)]);
    let other = PublicKey::from_hex(&stand_in::public_hex(9)).ok_or("key")?;
    let refused = check(&github, &other, running()?);
    assert!(matches!(refused, Err(UpdateError::Signature)));
    Ok(())
}

#[test]
fn a_signed_manifest_that_does_not_fit_its_release_is_refused() -> Outcome {
    let changes: [fn(String) -> String; 4] = [
        // An old signed manifest under a newer tag.
        |manifest| manifest.replace("0.1.0.3", "0.1.0.1"),
        |manifest| manifest.replace("gmolinamendez", "someone-else"),
        |manifest| manifest.replace("alienware-tools-setup.exe", "other.exe"),
        |manifest| manifest.replace("\"size\":10", "\"size\":999999999"),
    ];
    for change in changes {
        let mut release = Release::signed(3);
        release.manifest = change(release.manifest);
        let github = StandIn::new(&[release]);
        let refused = check(&github, &test_key()?, running()?);
        assert!(matches!(refused, Err(UpdateError::Manifest)));
    }
    Ok(())
}

#[test]
fn a_changed_or_longer_download_leaves_no_file() -> Outcome {
    let folder = tempfile_folder("damaged")?;
    for served in ["setup of X", "setup of 3 and more", "setup"] {
        let release = Release {
            setup: served.as_bytes().to_vec(),
            ..Release::signed(3)
        };
        let github = StandIn::new(&[release]);
        let update = check(&github, &test_key()?, running()?)?.ok_or("no update")?;
        assert!(download(&github, &update, &folder).is_err(), "{served}");
        assert!(!folder.exists(), "{served}");
    }
    Ok(())
}

#[test]
fn no_connection_is_an_error_of_the_network() -> Outcome {
    let refused = check(&StandIn::offline(), &test_key()?, running()?);
    assert!(matches!(refused, Err(UpdateError::Fetch(_))));
    Ok(())
}

/// What `sign-update.ps1` wrote with OpenSSL, kept as it came out.
#[test]
fn a_signature_made_by_openssl_is_accepted() -> Outcome {
    let key = PublicKey::from_hex(include_str!("fixtures/openssl-test-public.hex"));
    let release = Release {
        manifest: include_str!("fixtures/alienware-tools-update.json").to_owned(),
        signature: Some(include_bytes!("fixtures/alienware-tools-update.json.sig").to_vec()),
        ..Release::signed(2)
    };
    let github = StandIn::new(&[release]);
    let older = Version::parse("0.1.0.1").ok_or("version")?;
    assert!(check(&github, &key.ok_or("key")?, older)?.is_some());
    Ok(())
}

fn tempfile_folder(name: &str) -> std::io::Result<std::path::PathBuf> {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    match fs::remove_dir_all(&folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(folder),
    }
}
