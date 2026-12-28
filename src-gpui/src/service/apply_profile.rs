//! Using a profile: its power mode and its cooling choice. So far only the
//! types a page builds on: every profile is refused, and nothing is written.

use super::Service;

const NOT_YET: &str = "Using a profile is not available yet.";

/// What pressing the button would do to one part of the computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartForecast {
    /// The line for the confirmation dialog.
    Write(String),
    /// Why this part is left as it is.
    Skip(String),
    /// The profile has no such part.
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forecast {
    pub power_mode: PartForecast,
    pub fans: PartForecast,
}

/// How one part went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartResult {
    Done,
    Skipped(String),
    Failed(String),
    /// The profile has no such part.
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileApply {
    pub name: String,
    pub power_mode: PartResult,
    pub fans: PartResult,
}

impl Service {
    /// What [`ApplyProfile`](super::Request) would do, also while control is
    /// off. `Err` is the sentence to show beside the locked button.
    pub fn profile_forecast(&self, _name: &str) -> Result<Forecast, String> {
        Err(NOT_YET.to_owned())
    }

    /// The name of the profile being used right now.
    pub fn applying(&self) -> Option<&str> {
        None
    }

    /// How the latest use of a profile went, until
    /// [`ForgetLastWrite`](super::Request).
    pub fn last_profile_apply(&self) -> Option<&ProfileApply> {
        None
    }
}
