//! Loads and saves the app's settings and profiles in one file. It reads and
//! writes only that file: no hardware and no registry.
//!
//! A file that cannot be used is kept and reported. [`Store::save`] refuses to
//! replace it until [`Store::set_aside`] has moved it.

mod format;

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use alien_core::AppConfig;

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
    /// addresses belong to one machine. `None` if Windows does not say where
    /// that is.
    pub fn for_current_user() -> Option<Self> {
        user_folder(std::env::var_os("LOCALAPPDATA")).map(Self::new)
    }

    pub fn path(&self) -> PathBuf {
        self.folder.join(FILE_NAME)
    }

    /// `None` if nothing has been saved yet.
    pub fn load(&self) -> Result<Option<AppConfig>, LoadError> {
        let file = match File::open(self.path()) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(LoadError::Read(error)),
        };
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(LoadError::Read)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(LoadError::TooLarge);
        }
        format::decode(&bytes).map(Some)
    }

    /// Writes a temporary file and then puts it in place of the old one, so
    /// that the file is never half written.
    pub fn save(&self, config: &AppConfig) -> Result<(), SaveError> {
        let _writer = one_writer();
        self.load().map_err(SaveError::ExistingFile)?;
        let bytes = format::encode(config).map_err(|error| SaveError::Write(error.into()))?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(SaveError::TooLarge);
        }
        self.replace_file(&bytes).map_err(SaveError::Write)
    }

    /// Renames the settings file to a free backup name, which it returns. The
    /// next save then starts a new file.
    pub fn set_aside(&self) -> io::Result<PathBuf> {
        let _writer = one_writer();
        for number in 1..=BACKUP_LIMIT {
            let backup = self.folder.join(format!("{FILE_NAME}.kept-{number}"));
            // Renaming would replace a file of that name.
            if backup.try_exists()? {
                continue;
            }
            fs::rename(self.path(), &backup)?;
            return Ok(backup);
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    fn replace_file(&self, bytes: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        // Named after the process, so that another copy cannot disturb it.
        let name = format!("{FILE_NAME}.{}.tmp", std::process::id());
        let temporary = self.folder.join(name);
        // Left by a save that was cut off.
        match fs::remove_file(&temporary) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let written =
            write_new(&temporary, bytes).and_then(|()| fs::rename(&temporary, self.path()));
        if written.is_err() {
            // The error that matters is the one already in hand.
            let _ = fs::remove_file(&temporary);
        }
        written
    }
}

/// Never follows something already at `path`.
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// A relative folder would put the file wherever the app happens to run.
fn user_folder(local_app_data: Option<OsString>) -> Option<PathBuf> {
    let base = PathBuf::from(local_app_data?);
    base.is_absolute().then(|| base.join(APP_FOLDER))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_folder_needs_an_absolute_base() {
        let base = std::env::temp_dir();
        let folder = user_folder(Some(base.clone().into()));

        assert_eq!(folder, Some(base.join(APP_FOLDER)));
        assert_eq!(user_folder(Some("relative".into())), None);
        assert_eq!(user_folder(Some(OsString::new())), None);
        assert_eq!(user_folder(None), None);
    }
}
