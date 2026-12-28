//! Loads and saves the app's settings and profiles in one file. It reads and
//! writes only that file: no hardware and no registry.
//!
//! A file that cannot be used is kept and reported. [`Store::save`] refuses to
//! replace it until [`Store::set_aside`] has moved it.

mod folder;
mod format;
mod record;

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use alien_core::AppConfig;

pub use folder::{FolderError, FolderPin, open_in_place, pin_folder, refuse_links};
pub use format::Loaded;

const APP_FOLDER: &str = "Alienware Tools";
const FILE_NAME: &str = "settings.json";
const BACKUP_LIMIT: u32 = 1000;
/// Far above what the app writes. A larger file is not read.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// Saves share one temporary file name, so only one may run at a time. This
/// covers one process, not two running copies of the app.
static WRITING: Mutex<()> = Mutex::new(());

fn one_writer() -> MutexGuard<'static, ()> {
    // It guards no data, so a panic while it was held leaves nothing wrong.
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// Nothing in the folder was touched. Nothing can be saved there either.
    #[error("the settings folder is not used")]
    Folder(#[source] FolderError),
    #[error("the settings file could not be read")]
    Read(#[source] io::Error),
    #[error("the settings file is larger than {MAX_FILE_BYTES} bytes")]
    TooLarge,
    #[error("the settings file is damaged: {0}")]
    Damaged(String),
    #[error("the settings file has version {0}, which this app does not know")]
    UnknownVersion(u64),
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("the settings folder is not used")]
    Folder(#[from] FolderError),
    /// Nothing was written. See [`Store::set_aside`].
    #[error("the existing settings file was kept, because it cannot be used")]
    ExistingFile(#[source] LoadError),
    #[error("the settings are too large to save")]
    TooLarge,
    #[error("the settings file could not be written")]
    Write(#[source] io::Error),
}

#[derive(Debug, Clone)]
pub struct Store {
    folder: PathBuf,
}

impl Store {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// The store in this user's local app data. Local, because curves and light
    /// addresses belong to one machine. Windows is asked where that is, not the
    /// environment. `None` if it gives no folder inside the user's profile.
    pub fn for_current_user() -> Option<Self> {
        user_folder(dirs::data_local_dir(), dirs::home_dir()).map(Self::new)
    }

    pub fn path(&self) -> PathBuf {
        self.folder.join(FILE_NAME)
    }

    /// `None` if nothing has been saved yet.
    pub fn load(&self) -> Result<Option<AppConfig>, LoadError> {
        Ok(self.load_reporting()?.map(|loaded| loaded.config))
    }

    /// As [`load`](Self::load), and says what had to be left out.
    pub fn load_reporting(&self) -> Result<Option<Loaded>, LoadError> {
        let bytes = self.read_file(FILE_NAME)?;
        bytes.map(|bytes| format::decode(&bytes)).transpose()
    }

    fn read_file(&self, name: &str) -> Result<Option<Vec<u8>>, LoadError> {
        folder::refuse_links(&self.folder).map_err(LoadError::Folder)?;
        if !self.folder.try_exists().map_err(LoadError::Read)? {
            return Ok(None);
        }
        let _pin = pin_folder(&self.folder).map_err(LoadError::Folder)?;
        let file = match open_in_place(OpenOptions::new().read(true), &self.folder.join(name)) {
            Ok(file) => file,
            Err(FolderError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(FolderError::Io(error)) => return Err(LoadError::Read(error)),
            Err(link) => return Err(LoadError::Folder(link)),
        };
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(LoadError::Read)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(LoadError::TooLarge);
        }
        Ok(Some(bytes))
    }

    /// Writes a temporary file and then puts it in place of the old one, so
    /// that the file is never half written.
    pub fn save(&self, config: &AppConfig) -> Result<(), SaveError> {
        let _writer = one_writer();
        let _pin = pin_folder(&self.folder)?;
        self.keep_what_is_lost()?;
        let bytes = format::encode(config).map_err(|error| SaveError::Write(error.into()))?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(SaveError::TooLarge);
        }
        self.replace_file(FILE_NAME, &bytes)
    }

    /// Refuses a file that cannot be used. One with curves that could not be
    /// read is first copied aside, because the save will not have them.
    fn keep_what_is_lost(&self) -> Result<(), SaveError> {
        let Some(old) = self.read_file(FILE_NAME).map_err(SaveError::ExistingFile)? else {
            return Ok(());
        };
        let existing = format::decode(&old).map_err(SaveError::ExistingFile)?;
        if existing.lost_curves > 0 {
            let backup = self.free_backup().map_err(SaveError::Write)?;
            write_new(&backup, &old).map_err(SaveError::Write)?;
        }
        Ok(())
    }

    /// Renames the settings file to a free backup name, which it returns. The
    /// next save then starts a new file.
    pub fn set_aside(&self) -> io::Result<PathBuf> {
        let _writer = one_writer();
        let _pin = pin_folder(&self.folder).map_err(io::Error::other)?;
        folder::refuse_links(&self.path()).map_err(io::Error::other)?;
        let backup = self.free_backup()?;
        fs::rename(self.path(), &backup)?;
        Ok(backup)
    }

    /// A backup name not yet taken, so that no earlier backup is replaced.
    fn free_backup(&self) -> io::Result<PathBuf> {
        for number in 1..=BACKUP_LIMIT {
            let backup = self.folder.join(format!("{FILE_NAME}.kept-{number}"));
            // A link counts as taken, even one that points nowhere.
            match fs::symlink_metadata(&backup) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(backup),
                Err(error) => return Err(error),
                Ok(_) => {}
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// The folder must be pinned.
    fn replace_file(&self, file: &str, bytes: &[u8]) -> Result<(), SaveError> {
        // Named after the process, so that another copy cannot disturb it.
        let name = format!("{file}.{}.tmp", std::process::id());
        let temporary = self.folder.join(name);
        folder::refuse_links(&temporary)?;
        // Left by a save that was cut off.
        match fs::remove_file(&temporary) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(SaveError::Write(error));
            }
            _ => {}
        }
        let written = write_new(&temporary, bytes)
            .and_then(|()| fs::rename(&temporary, self.folder.join(file)));
        if written.is_err() {
            // The error that matters is the one already in hand.
            let _ = fs::remove_file(&temporary);
        }
        written.map_err(SaveError::Write)
    }
}

/// Never follows something already at `path`.
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// A normal program can point local app data elsewhere, but not the profile.
/// Inside the profile it can write anyway, so an elevated app gives it nothing.
fn user_folder(local_app_data: Option<PathBuf>, profile: Option<PathBuf>) -> Option<PathBuf> {
    let (base, profile) = (local_app_data?, profile?);
    let steps_back = base.components().any(|part| part == Component::ParentDir);
    let inside = profile.is_absolute() && base.starts_with(&profile) && !steps_back;
    inside.then(|| base.join(APP_FOLDER))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_folder_must_lie_inside_the_profile() {
        let profile = std::env::temp_dir();
        let inside = profile.join("local");
        let of = |base: &Path| user_folder(Some(base.into()), Some(profile.clone()));

        assert_eq!(of(&inside), Some(inside.join(APP_FOLDER)));
        assert_eq!(of(Path::new("relative")), None);
        assert_eq!(of(&profile.join("..").join("elsewhere")), None);
        assert_eq!(of(Path::new("C:\\Windows")), None);
        assert_eq!(user_folder(Some(inside), None), None);
        assert_eq!(user_folder(None, Some(profile.clone())), None);
    }
}
