//! Stores the setup program and keeps it as it was checked until it starts.
//! The folder is the app's own under Program Files, which only an
//! administrator can change.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use alien_store::refuse_links;
use sha2::{Digest, Sha256};

use crate::transport::get_at_most;
use crate::{SETUP_FILE, Transport, Update, UpdateError};

/// A checked setup program. While this lives, no program can change, rename
/// or delete the file. Drop it only after the setup program has started.
pub struct ReadySetup {
    path: PathBuf,
    _locked: File,
}

impl ReadySetup {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Downloads the setup program of `update` into `folder` and checks it against
/// the signed size and SHA-256. A file that does not match is removed.
pub fn download(
    transport: &dyn Transport,
    update: &Update,
    folder: &Path,
) -> Result<ReadySetup, UpdateError> {
    remove_downloads(folder)?;
    fs::create_dir_all(folder)?;
    refuse_links(folder)?;
    let path = folder.join(SETUP_FILE);
    let stored = store(transport, update, &path).and_then(|()| lock_and_verify(update, &path));
    match stored {
        Ok(locked) => Ok(ReadySetup {
            path,
            _locked: locked,
        }),
        Err(error) => {
            remove_downloads(folder)?;
            Err(error)
        }
    }
}

/// Removes what an earlier download left, at the start of the app.
pub fn remove_downloads(folder: &Path) -> Result<(), UpdateError> {
    refuse_links(folder)?;
    let file = folder.join(SETUP_FILE);
    refuse_links(&file)?;
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    // Only when empty: nothing else is ever removed.
    let _ = fs::remove_dir(folder);
    Ok(())
}

fn store(transport: &dyn Transport, update: &Update, path: &Path) -> Result<(), UpdateError> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    get_at_most(
        transport,
        &update.setup_address(),
        update.setup.size,
        &mut file,
    )?;
    file.flush()?;
    file.sync_all()?;
    Ok(())
}

/// Opened so that others may only read, then hashed through that very handle.
fn lock_and_verify(update: &Update, path: &Path) -> Result<File, UpdateError> {
    let mut file = read_only_for_others(path)?;
    let mut hash = Sha256::new();
    let mut size = 0;
    let mut block = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut block)?;
        if read == 0 {
            break;
        }
        size += read as u64;
        hash.update(&block[..read]);
    }
    if size == update.setup.size && hash.finalize()[..] == update.setup.sha256 {
        Ok(file)
    } else {
        Err(UpdateError::Damaged)
    }
}

#[cfg(windows)]
fn read_only_for_others(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_SHARE_READ: u32 = 1;
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
}

#[cfg(not(windows))]
fn read_only_for_others(path: &Path) -> io::Result<File> {
    File::open(path)
}
