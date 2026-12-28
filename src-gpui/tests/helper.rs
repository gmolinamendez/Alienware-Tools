//! The helper as a real process, on the mock backend: it reads its pipe, and
//! the mock is never in manual mode, so nothing is ever written.

// The installed app takes no data folder, and always uses the real computer.
#![cfg(not(feature = "packaged"))]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use alien_gpui::service::instance;
use alien_store::Store;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const HELD: &str = "hold 160 160 1 1:160\n";

fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("alien-helper-{name}-{}", std::process::id()))
}

/// Runs the helper, says `lines` to it, closes the pipe as a dead app would and
/// returns what it reported.
fn said(folder: &Path, lines: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut helper = Command::new(env!("CARGO_BIN_EXE_alien-gpui"))
        .args(["--watch", "--data-folder"])
        .arg(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut pipe = helper.stdin.take().ok_or("no pipe")?;
    pipe.write_all(lines.as_bytes())?;
    drop(pipe);
    let output = helper.wait_with_output()?;
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout)?, "ready\n");
    Ok(String::from_utf8(output.stderr)?)
}

#[test]
fn it_acts_only_on_what_is_held_when_the_app_dies() -> TestResult {
    let folder = folder("acts");

    assert!(said(&folder, "")?.contains("Nothing held"));
    assert!(said(&folder, &format!("{HELD}released\n"))?.contains("Nothing held"));
    assert!(said(&folder, HELD)?.contains("Gave back: NotManual"));

    std::fs::remove_dir_all(&folder)?;
    Ok(())
}

#[test]
fn it_leaves_the_machine_to_a_copy_that_has_control() -> TestResult {
    let folder = folder("leaves");
    let lock = instance::claim_control(&folder)?.ok_or("the folder is taken")?;

    assert!(said(&folder, HELD)?.contains("Another copy has control"));

    drop(lock);
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}

/// The app starts it without the caller's environment and without a data
/// folder, so Windows alone has to say where the user's folder is. Nothing is
/// held, so the folder is not touched.
#[test]
fn started_as_the_app_starts_it_it_finds_the_app_s_folder() -> TestResult {
    let program = Path::new(env!("CARGO_BIN_EXE_alien-gpui"));
    let store = Store::for_current_user().ok_or("no user folder")?;
    let folder = store.path();
    let folder = folder.parent().ok_or("no folder")?.display().to_string();

    let output = alien_backend::clean_command(program)
        .arg("--watch")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?
        .wait_with_output()?;

    let said = String::from_utf8(output.stderr)?;
    assert!(
        said.contains(&format!("Watching with {folder}\n")),
        "{said}"
    );
    assert!(said.contains("Nothing held"), "{said}");
    Ok(())
}
