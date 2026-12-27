//! What selects a profile. A trigger is data only: it never starts a program
//! and never enables control. Paths are untrusted text that is compared, never
//! opened or run.

use std::num::NonZeroU8;

pub const MAX_PATH_CHARACTERS: usize = 1024;
pub const MAX_APPLICATIONS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TriggerError {
    #[error("an application path must be at most {MAX_PATH_CHARACTERS} characters")]
    PathTooLong,
    #[error("an application path must start with a drive, such as C:\\")]
    PathNotAbsolute,
    #[error("an application path holds a character Windows does not allow")]
    PathCharacter,
    #[error("a profile can name at most {MAX_APPLICATIONS} applications")]
    TooManyApplications,
}

/// An application or folder on a local drive. Network paths are refused.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "String", into = "String"))]
pub struct ApplicationPath(String);

impl ApplicationPath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ApplicationPath {
    type Error = TriggerError;

    fn try_from(path: String) -> Result<Self, TriggerError> {
        if path.chars().count() > MAX_PATH_CHARACTERS {
            return Err(TriggerError::PathTooLong);
        }
        let Some((drive, rest)) = path.split_once(":\\") else {
            return Err(TriggerError::PathNotAbsolute);
        };
        if !matches!(drive.as_bytes(), [letter] if letter.is_ascii_alphabetic()) {
            return Err(TriggerError::PathNotAbsolute);
        }
        let forbidden = |c: char| c.is_control() || "<>:\"|?*".contains(c);
        if rest.chars().any(forbidden) {
            return Err(TriggerError::PathCharacter);
        }
        Ok(Self(path))
    }
}

impl From<ApplicationPath> for String {
    fn from(path: ApplicationPath) -> Self {
        path.0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(try_from = "Vec<String>", into = "Vec<String>")
)]
pub struct Applications(Vec<ApplicationPath>);

impl Applications {
    pub fn paths(&self) -> &[ApplicationPath] {
        &self.0
    }
}

impl TryFrom<Vec<String>> for Applications {
    type Error = TriggerError;

    fn try_from(paths: Vec<String>) -> Result<Self, TriggerError> {
        if paths.len() > MAX_APPLICATIONS {
            return Err(TriggerError::TooManyApplications);
        }
        let paths = paths.into_iter().map(ApplicationPath::try_from);
        paths.collect::<Result<_, _>>().map(Self)
    }
}

impl From<Applications> for Vec<String> {
    fn from(applications: Applications) -> Self {
        applications.0.into_iter().map(String::from).collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Triggers {
    pub ac_power: bool,
    pub battery_power: bool,
    /// A Windows virtual-key code.
    pub key: Option<NonZeroU8>,
    pub applications: Applications,
    /// An application counts only while its window is the active one.
    pub only_when_active: bool,
    pub lock_screen: bool,
}
