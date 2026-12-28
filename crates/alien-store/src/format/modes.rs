//! The power modes seen on this machine. The app learns them again, so nothing
//! wrong here costs the rest of the file: a bad number drops its entry, and
//! anything else drops the section. Numbers are read wider than they may be.

use alien_core::{Machine, RememberedModes};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// A code is one byte and names one power state, so a true list is no longer.
/// The clash check compares every entry with every other.
const MOST_ENTRIES: usize = 256;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ModesFile {
    model: String,
    bios: String,
    power_states: i64,
    /// Index and code.
    codes: Vec<(i64, i64)>,
}

impl ModesFile {
    /// `None` if the number of power states cannot be one, or the list is too
    /// long to be true.
    pub(super) fn checked(self) -> Option<RememberedModes> {
        if self.codes.len() > MOST_ENTRIES {
            return None;
        }
        let power_states = usize::try_from(self.power_states).ok()?;
        let machine = Machine {
            model: self.model,
            bios: self.bios,
        };
        let entries = self.codes.into_iter().filter_map(|(index, code)| {
            Some((usize::try_from(index).ok()?, u8::try_from(code).ok()?))
        });
        Some(RememberedModes::new(machine, power_states, entries))
    }
}

/// `None` if the section does not have the shape of one.
pub(super) fn readable<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ModesFile>, D::Error> {
    let section = Value::deserialize(deserializer)?;
    Ok(ModesFile::deserialize(section).ok())
}

impl From<&RememberedModes> for ModesFile {
    fn from(modes: &RememberedModes) -> Self {
        let codes = modes
            .codes()
            .iter()
            .filter_map(|(&index, &code)| Some((i64::try_from(index).ok()?, i64::from(code))));
        Self {
            model: modes.machine().model.clone(),
            bios: modes.machine().bios.clone(),
            power_states: i64::try_from(modes.power_states()).unwrap_or(i64::MAX),
            codes: codes.collect(),
        }
    }
}
