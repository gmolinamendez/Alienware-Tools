//! Where the packaged app may run from. It runs as administrator and starts
//! the vendor tools beside it, so it must be a folder that only an
//! administrator can change: its own folder under Program Files.

use std::fmt;
use std::path::{Path, PathBuf};

const FOLDER: &str = "Alienware Tools";

#[derive(Debug)]
pub enum PlaceError {
    /// Not directly in the app's folder under Program Files.
    NotInstalled(PathBuf),
    /// A link or junction on the way, or a part that cannot be looked at.
    Unsafe(alien_store::FolderError),
}

impl fmt::Display for PlaceError {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled(folder) => write!(
                to,
                "this program only starts from \"{}\". Run install.ps1 from the package.",
                folder.display()
            ),
            Self::Unsafe(error) => write!(to, "the program's folder cannot be trusted: {error}"),
        }
    }
}

impl std::error::Error for PlaceError {}

/// `program_files` must come from Windows itself, never from an environment
/// variable, which a normal program can set.
pub fn check(app: &Path, program_files: &Path) -> Result<(), PlaceError> {
    let expected = program_files.join(FOLDER);
    let inside = app
        .parent()
        .is_some_and(|folder| same_path(folder, &expected));
    if !inside {
        return Err(PlaceError::NotInstalled(expected));
    }
    alien_store::refuse_links(app).map_err(PlaceError::Unsafe)
}

/// Windows paths differ in letter case only by accident. A `..` never matches.
fn same_path(one: &Path, other: &Path) -> bool {
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    lower(one) == lower(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_apps_own_folder_under_program_files_is_accepted() {
        let files = std::env::temp_dir().join("alien-place-test");
        let at = |parts: &[&str]| {
            parts
                .iter()
                .fold(files.clone(), |path, part| path.join(part))
        };

        assert!(check(&at(&[FOLDER, "alienware-tools.exe"]), &files).is_ok());
        assert!(check(&at(&["alienware tools", "alienware-tools.exe"]), &files).is_ok());
        for elsewhere in [
            at(&["alienware-tools.exe"]),
            at(&["Other", "alienware-tools.exe"]),
            at(&[FOLDER, "sub", "alienware-tools.exe"]),
            at(&[FOLDER, "..", "alienware-tools.exe"]),
        ] {
            assert!(
                matches!(check(&elsewhere, &files), Err(PlaceError::NotInstalled(_))),
                "{}",
                elsewhere.display()
            );
        }
    }
}
