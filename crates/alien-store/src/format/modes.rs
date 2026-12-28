//! The power modes seen on this machine. Numbers are read wider than they may
//! be, so that a bad one drops its entry and not the file.

use alien_core::{Machine, RememberedModes};
use serde::{Deserialize, Serialize};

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
    /// `None` if the number of power states cannot be one.
    pub(super) fn checked(self) -> Option<RememberedModes> {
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
