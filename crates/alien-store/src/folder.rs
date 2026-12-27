//! The app may run as administrator while a normal program can change its
//! folder. So a link or junction anywhere in the way is refused, and the
//! folder is held in place while it is used.
//!
//! Hard links are not links in this sense, so a file that already exists is
//! never written into: it is only read, locked, renamed or replaced.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Debug, thiserror::Error)]
pub enum FolderError {
    #[error("{} is a link or junction, so it is not used", .0.display())]
    Link(PathBuf),
    #[error("the settings folder could not be used")]
    Io(#[from] io::Error),
}

/// While this is held, the folder and the folders above it cannot be renamed,
/// removed or turned into a junction.
#[derive(Debug)]
pub struct FolderPin {
    _file: File,
}

/// Creates the folder if it is missing and holds it in place.
pub fn pin_folder(folder: &Path) -> Result<FolderPin, FolderError> {
    // Before anything is created, so that nothing is made through a junction.
    refuse_links(folder)?;
    fs::create_dir_all(folder)?;
    refuse_links(folder)?;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!(".pin-{}-{number}", std::process::id());
    let pin = FolderPin {
        _file: windows::create_pin(&folder.join(name))?,
    };
    // The pin keeps the folder from being swapped or emptied from here on. If
    // it was swapped before, dropping the pin deletes it where it was made.
    refuse_links(folder)?;
    Ok(pin)
}

/// Refuses `path` if it, or anything above it, is a link or junction. A part
/// that does not exist yet is not one.
pub(crate) fn refuse_links(path: &Path) -> Result<(), FolderError> {
    for part in path.ancestors().filter(|part| !part.as_os_str().is_empty()) {
        match fs::symlink_metadata(part) {
            Ok(found) if windows::is_link(&found) => {
                return Err(FolderError::Link(part.to_path_buf()));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

/// Opens what is at `path` itself, never what a link there points to, and
/// refuses it if it is a link.
pub fn open_in_place(options: &mut OpenOptions, path: &Path) -> Result<File, FolderError> {
    let file = windows::not_following(options).open(path)?;
    if windows::is_link(&file.metadata()?) {
        return Err(FolderError::Link(path.to_path_buf()));
    }
    Ok(file)
}

#[cfg(windows)]
mod windows {
    use std::fs::{File, Metadata, OpenOptions};
    use std::io;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Path;

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const DELETE: u32 = 0x0001_0000;
    const SHARE_READ: u32 = 0x1;
    const ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    const FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
    const FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    /// Lets a directory be opened, so that it can be looked at.
    const FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

    pub(super) fn is_link(found: &Metadata) -> bool {
        found.file_attributes() & ATTRIBUTE_REPARSE_POINT != 0
    }

    pub(super) fn not_following(options: &mut OpenOptions) -> &mut OpenOptions {
        options.custom_flags(FLAG_OPEN_REPARSE_POINT | FLAG_BACKUP_SEMANTICS)
    }

    /// A new file that nobody else can delete or rename, and that Windows
    /// removes when it is closed, even if the process dies.
    pub(super) fn create_pin(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .access_mode(GENERIC_READ | GENERIC_WRITE | DELETE)
            .share_mode(SHARE_READ)
            .custom_flags(FLAG_OPEN_REPARSE_POINT | FLAG_DELETE_ON_CLOSE)
            .open(path)
    }
}

/// The app runs on Windows only. This lets the crate build elsewhere.
#[cfg(not(windows))]
mod windows {
    use std::fs::{File, Metadata, OpenOptions};
    use std::io;
    use std::path::Path;

    pub(super) fn is_link(found: &Metadata) -> bool {
        found.is_symlink()
    }

    pub(super) fn not_following(options: &mut OpenOptions) -> &mut OpenOptions {
        options
    }

    pub(super) fn create_pin(path: &Path) -> io::Result<File> {
        OpenOptions::new().write(true).create_new(true).open(path)
    }
}
