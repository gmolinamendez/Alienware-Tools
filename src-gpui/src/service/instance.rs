//! One running copy: two could overwrite each other's settings, and later
//! fight over the fans. A second copy asks the first to come forward and
//! leaves. Copies run by different Windows users are not covered.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use alien_store::{FolderError, FolderPin, open_in_place, pin_folder};
use gpui_kit::App;

const LOCK_NAME: &str = "instance.lock";
const SHOW_NAME: &str = "instance.show";
const CHECK_EVERY: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub enum Instance {
    First(Guard),
    /// Another copy is running and has been asked to come forward.
    Second,
}

/// Held for as long as this is the running copy. Windows releases the lock
/// when the process ends, however it ends.
#[derive(Debug)]
pub struct Guard {
    _lock: File,
    /// Keeps the folder in place for as long as the app runs.
    _folder: FolderPin,
    show: PathBuf,
}

impl Guard {
    /// Whether another copy has asked for the window since the last call.
    fn show_requested(&self) -> bool {
        fs::remove_file(&self.show).is_ok()
    }
}

pub fn claim(folder: &Path) -> Result<Instance, FolderError> {
    let pin = pin_folder(folder)?;
    // Never truncated: it could be a hard link to another file.
    let mut options = File::options();
    options.write(true).create(true).truncate(false);
    let lock = open_in_place(&mut options, &folder.join(LOCK_NAME))?;
    let show = folder.join(SHOW_NAME);
    match lock.try_lock() {
        Ok(()) => {
            let guard = Guard {
                _lock: lock,
                _folder: pin,
                show,
            };
            // Left over from before this copy started.
            guard.show_requested();
            Ok(Instance::First(guard))
        }
        Err(TryLockError::WouldBlock) => {
            match File::options().write(true).create_new(true).open(show) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error.into()),
                _ => Ok(Instance::Second),
            }
        }
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

/// Brings the window forward when another copy asks for it.
pub fn watch(guard: Guard, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(CHECK_EVERY).await;
            if guard.show_requested() {
                cx.update(|cx| {
                    cx.activate(true);
                    for window in cx.windows() {
                        // Fails only if the window is closing.
                        let _ = window.update(cx, |_, window, _| window.activate_window());
                    }
                });
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_asks_the_first_and_leaves() -> Result<(), FolderError> {
        let name = format!("alien-instance-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let Instance::First(first) = claim(&folder)? else {
            return Err(io::Error::other("the folder is taken").into());
        };
        assert!(!first.show_requested());

        assert!(matches!(claim(&folder)?, Instance::Second));

        assert!(first.show_requested());
        assert!(!first.show_requested());
        drop(first);
        assert!(matches!(claim(&folder)?, Instance::First(_)));
        fs::remove_dir_all(&folder)?;
        Ok(())
    }
}
