//! The cooling choice. A value this app does not know is "not chosen yet" and
//! costs nothing else.

use alien_core::CoolingChoice;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CoolingFile {
    Quiet,
    Balanced,
    Maximum,
    Custom,
    FullGaming,
}

/// `None` if the value is not one of the choices.
pub(super) fn readable<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<CoolingFile>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(CoolingFile::deserialize(value).ok())
}

impl From<CoolingFile> for CoolingChoice {
    fn from(file: CoolingFile) -> Self {
        match file {
            CoolingFile::Quiet => Self::Quiet,
            CoolingFile::Balanced => Self::Balanced,
            CoolingFile::Maximum => Self::Maximum,
            CoolingFile::Custom => Self::Custom,
            CoolingFile::FullGaming => Self::FullGaming,
        }
    }
}

impl From<CoolingChoice> for CoolingFile {
    fn from(choice: CoolingChoice) -> Self {
        match choice {
            CoolingChoice::Quiet => Self::Quiet,
            CoolingChoice::Balanced => Self::Balanced,
            CoolingChoice::Maximum => Self::Maximum,
            CoolingChoice::Custom => Self::Custom,
            CoolingChoice::FullGaming => Self::FullGaming,
        }
    }
}
