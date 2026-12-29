//! Where the packaged app may run from. It runs as administrator and starts
//! the vendor tools beside it, so it must be a folder that only an
//! administrator can change: its own folder under Program Files.

use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const FOLDER: &str = "Alienware Tools";

#[derive(Debug)]
pub enum PlaceError {
    /// Windows did not say where Program Files is.
    NoProgramFiles(String),
    /// Not directly in the app's folder under Program Files.
    NotInstalled(PathBuf),
    /// A link or junction on the way.
    Link(alien_store::FolderError),
    /// The app's folder cannot be looked at.
    Unreadable(io::Error),
}

impl fmt::Display for PlaceError {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoProgramFiles(reason) => write!(
                to,
                "the hardware is not used, because the Program Files folder is unknown: {reason}"
            ),
            Self::NotInstalled(folder) => write!(
                to,
                "this copy of the program is not the installed one. Open Alienware Tools from the \
                 Start menu. If it is not there, run alienware-tools-setup.exe.\n\n\
                 (It only starts from \"{}\".)",
                folder.display()
            ),
            Self::Link(error) => write!(to, "the program's folder cannot be trusted: {error}"),
            Self::Unreadable(error) => {
                write!(to, "the program's folder could not be checked: {error}")
            }
        }
    }
}

impl std::error::Error for PlaceError {}

/// The Program Files folder as Windows has it in the registry of the machine,
/// which only an administrator can change. An environment variable or the
/// user's part of the registry could be set by any program.
#[cfg(windows)]
pub fn program_files() -> Result<PathBuf, PlaceError> {
    use windows_registry::LOCAL_MACHINE;

    /// The 64-bit view, also for a 32-bit process.
    const KEY_WOW64_64KEY: u32 = 0x0100;

    let value = LOCAL_MACHINE
        .options()
        .read()
        .access(KEY_WOW64_64KEY)
        .open(r"SOFTWARE\Microsoft\Windows\CurrentVersion")
        .and_then(|key| key.get_string("ProgramFilesDir"))
        .map_err(|error| PlaceError::NoProgramFiles(error.to_string()))?;
    usable(PathBuf::from(value))
}

#[cfg(not(windows))]
pub fn program_files() -> Result<PathBuf, PlaceError> {
    Err(PlaceError::NoProgramFiles("not Windows".to_owned()))
}

/// An absolute path to a folder that is there.
fn usable(folder: PathBuf) -> Result<PathBuf, PlaceError> {
    if folder.is_absolute() && folder.is_dir() {
        Ok(folder)
    } else {
        Err(PlaceError::NoProgramFiles(format!(
            "\"{}\" is not a folder",
            folder.display()
        )))
    }
}

/// Whether the program at `app` may use the hardware from where it is.
pub fn check_installed(app: Option<&Path>) -> Result<(), PlaceError> {
    let unknown = || PlaceError::Unreadable(io::ErrorKind::NotFound.into());
    check(app.ok_or_else(unknown)?, &program_files()?)
}

/// `program_files` must come from [`program_files`].
pub fn check(app: &Path, program_files: &Path) -> Result<(), PlaceError> {
    let expected = program_files.join(FOLDER);
    let refused = || PlaceError::NotInstalled(expected.clone());
    alien_store::refuse_links(app).map_err(PlaceError::Link)?;
    // Resolved, so that short names and `..` compare as the folders they are.
    let folder = app.parent().ok_or_else(refused)?;
    let folder = fs::canonicalize(folder).map_err(PlaceError::Unreadable)?;
    let files = fs::canonicalize(program_files).map_err(PlaceError::Unreadable)?;
    // Whole path parts, so that "Program Files Fake" never passes.
    let mut wanted = parts(&files);
    wanted.push(FOLDER.to_lowercase());
    if parts(&folder) == wanted {
        Ok(())
    } else {
        Err(refused())
    }
}

/// Windows paths differ in letter case only by accident.
fn parts(path: &Path) -> Vec<String> {
    let lower = |part: &OsStr| part.to_string_lossy().to_lowercase();
    path.components()
        .map(|part| lower(part.as_os_str()))
        .collect()
}

#[cfg(test)]
mod tests;
