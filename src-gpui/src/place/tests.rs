use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

/// A folder of its own for one test, removed afterwards.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("alien-place-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    /// The app at `folder`, with the folders made.
    fn app(&self, folder: &str) -> io::Result<PathBuf> {
        let folder = self.0.join(folder);
        fs::create_dir_all(&folder)?;
        Ok(folder.join("alienware-tools.exe"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_the_apps_own_folder_under_program_files_is_accepted() -> io::Result<()> {
    let scratch = Scratch::new()?;
    let files = scratch.0.join("Program Files");
    let right = scratch.app("Program Files/Alienware Tools")?;
    assert!(check(&right, &files).is_ok());
    let lower = scratch.0.join("program files/alienware tools/app.exe");
    assert!(check(&lower, &files).is_ok());

    for elsewhere in [
        "Program Files",
        "Program Files/Other",
        "Program Files/Alienware Tools/sub",
        "Program Files (x86)/Alienware Tools",
        "Program Files Fake/Alienware Tools",
        "Program Files/Alienware Tools Fake",
    ] {
        let app = scratch.app(elsewhere)?;
        let checked = check(&app, &files);
        assert!(
            matches!(checked, Err(PlaceError::NotInstalled(_))),
            "{elsewhere}: {checked:?}"
        );
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_junction_to_somewhere_else_is_refused() -> io::Result<()> {
    let scratch = Scratch::new()?;
    let files = scratch.0.join("Program Files");
    fs::create_dir_all(&files)?;
    let elsewhere = scratch.app("elsewhere")?;
    let link = files.join(FOLDER);
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([&link, &scratch.0.join("elsewhere")])
        .output()?;
    assert!(made.status.success(), "mklink failed");

    let app = link.join(elsewhere.file_name().unwrap_or_default());

    assert!(matches!(check(&app, &files), Err(PlaceError::Link(_))));
    fs::remove_dir(&link)
}

#[test]
fn a_program_files_value_that_is_no_folder_is_refused() {
    let missing = std::env::temp_dir().join("alien-no-such-folder");
    for value in [PathBuf::from("Program Files"), PathBuf::new(), missing] {
        assert!(matches!(usable(value), Err(PlaceError::NoProgramFiles(_))));
    }
}

#[cfg(windows)]
#[test]
fn windows_names_its_program_files_folder() {
    // Read only.
    assert!(program_files().is_ok_and(|folder| folder.ends_with("Program Files")));
}
