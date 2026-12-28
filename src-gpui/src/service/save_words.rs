//! A failed save in words for the person at the computer: that nothing is
//! saved, why, and what to do. No error numbers.

use std::io::ErrorKind;

use alien_store::SaveError;

/// Short, because the banner is one line.
pub(super) fn save_problem(error: &SaveError) -> &'static str {
    match error {
        SaveError::Write(error) if error.kind() == ErrorKind::PermissionDenied => {
            "Your changes are not saved: Windows did not allow it. Check that the settings file \
             is not read-only, then try again."
        }
        SaveError::Write(error) if error.kind() == ErrorKind::StorageFull => {
            "Your changes are not saved: the disk is full. Free some space, then try again."
        }
        SaveError::Folder(_) => {
            "Your changes are not saved: the app's data folder cannot be used. Check that it is \
             a normal folder, then try again."
        }
        SaveError::TooLarge => {
            "Your changes are not saved: there is too much to keep. Remove a profile or a curve, \
             then try again."
        }
        // A file that cannot be used is reported as a load problem instead.
        SaveError::Write(_) | SaveError::ExistingFile(_) => {
            "Your changes are not saved: the settings file could not be written. Close programs \
             that may be using it, then try again."
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    #[test]
    fn a_refused_write_says_what_to_do_without_an_error_number() {
        let denied = SaveError::Write(io::Error::from_raw_os_error(5));
        let words = save_problem(&denied);
        assert!(words.starts_with("Your changes are not saved"));
        assert!(words.contains("read-only"));
        assert!(!words.contains("os error"));
    }
}
