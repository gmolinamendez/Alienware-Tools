//! What the app was started with. Anything not understood is refused: a typo
//! in `--data-folder` must not end up on the real settings folder.

use std::ffi::OsString;
use std::fmt;
use std::path::{Component, PathBuf};

use alien_store::Store;

const DATA_FOLDER: &str = "--data-folder";
const HARDWARE: &str = "--hardware";

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    /// Holds this run's settings and single-copy lock instead of the user's.
    data_folder: Option<PathBuf>,
}

#[derive(Debug, PartialEq)]
pub enum OptionsError {
    Unknown(OsString),
    NoFolder,
    Twice,
    NotAbsolute(PathBuf),
    TestFolderWithHardware,
    NoHardwareYet,
}

impl fmt::Display for OptionsError {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(option) => write!(
                to,
                "unknown option {option:?}. The only option is {DATA_FOLDER} <absolute path>"
            ),
            Self::NoFolder => write!(to, "{DATA_FOLDER} needs a folder after it"),
            Self::Twice => write!(to, "{DATA_FOLDER} was given twice"),
            Self::NotAbsolute(folder) => write!(
                to,
                "{DATA_FOLDER} needs an absolute path without \"..\", not \"{}\"",
                folder.display()
            ),
            Self::TestFolderWithHardware => write!(
                to,
                "{DATA_FOLDER} is for test runs and cannot be used with {HARDWARE}"
            ),
            Self::NoHardwareYet => {
                write!(
                    to,
                    "{HARDWARE} is not available yet: this build reads no hardware"
                )
            }
        }
    }
}

impl Options {
    /// `arguments` are those after the program's own name.
    pub fn read(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, OptionsError> {
        let mut arguments = arguments.into_iter();
        let mut options = Self::default();
        let mut hardware = false;
        while let Some(argument) = arguments.next() {
            if argument == HARDWARE {
                hardware = true;
            } else if argument == DATA_FOLDER {
                if options.data_folder.is_some() {
                    return Err(OptionsError::Twice);
                }
                let folder = arguments.next().ok_or(OptionsError::NoFolder)?;
                options.data_folder = Some(absolute(folder.into())?);
            } else {
                return Err(OptionsError::Unknown(argument));
            }
        }
        match (hardware, &options.data_folder) {
            (true, Some(_)) => Err(OptionsError::TestFolderWithHardware),
            (true, None) => Err(OptionsError::NoHardwareYet),
            (false, _) => Ok(options),
        }
    }

    /// The given data folder, or else the user's. Never the user's if a folder
    /// was given, even one that turns out to be unusable.
    pub fn store(self) -> Option<Store> {
        match self.data_folder {
            Some(folder) => Some(Store::new(folder)),
            None => Store::for_current_user(),
        }
    }
}

fn absolute(folder: PathBuf) -> Result<PathBuf, OptionsError> {
    let steps_back = folder.components().any(|part| part == Component::ParentDir);
    if folder.is_absolute() && !steps_back {
        Ok(folder)
    } else {
        Err(OptionsError::NotAbsolute(folder))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &[&str]) -> Result<Options, OptionsError> {
        Options::read(arguments.iter().map(OsString::from))
    }

    fn folder() -> String {
        std::env::temp_dir()
            .join("alien-data")
            .display()
            .to_string()
    }

    #[test]
    fn a_data_folder_takes_the_place_of_the_users() -> Result<(), OptionsError> {
        let store = read(&[DATA_FOLDER, &folder()])?.store();

        assert_eq!(
            store.map(|store| store.path()),
            Some(PathBuf::from(folder()).join("settings.json"))
        );
        assert_eq!(read(&[])?, Options::default());
        Ok(())
    }

    #[test]
    fn a_folder_that_is_not_plainly_absolute_is_refused() {
        let back = format!("{}\\..\\other", folder());
        for given in ["data", "\\data", "C:data", "", back.as_str()] {
            assert_eq!(
                read(&[DATA_FOLDER, given]),
                Err(OptionsError::NotAbsolute(given.into())),
                "{given}"
            );
        }
        assert_eq!(read(&[DATA_FOLDER]), Err(OptionsError::NoFolder));
        assert_eq!(
            read(&[DATA_FOLDER, &folder(), DATA_FOLDER, &folder()]),
            Err(OptionsError::Twice)
        );
    }

    #[test]
    fn a_misspelt_option_is_refused() {
        let joined = format!("{DATA_FOLDER}={}", folder());
        for given in ["--data-foler", "--Data-Folder", joined.as_str()] {
            assert_eq!(read(&[given]), Err(OptionsError::Unknown(given.into())));
        }
    }

    #[test]
    fn a_test_folder_never_goes_with_real_hardware() {
        let folder = folder();
        for arguments in [
            [HARDWARE, DATA_FOLDER, folder.as_str()],
            [DATA_FOLDER, folder.as_str(), HARDWARE],
        ] {
            assert_eq!(
                read(&arguments),
                Err(OptionsError::TestFolderWithHardware),
                "{arguments:?}"
            );
        }
        assert_eq!(read(&[HARDWARE]), Err(OptionsError::NoHardwareYet));
    }
}
