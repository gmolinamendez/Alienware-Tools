//! Power modes measured on a real machine, so that a new user of the same
//! model and BIOS does not start from nothing. An entry is added only from
//! what a hardware check printed, never from a guess.

use std::collections::BTreeMap;

use alien_core::{Machine, RememberedModes};

pub(super) struct Measured {
    /// As Windows reports it.
    model: &'static str,
    bios: &'static str,
    power_states: usize,
    /// Index and code.
    codes: &'static [(usize, u8)],
}

pub(super) const MEASURED: &[Measured] = &[
    // Read from the firmware (`Thermal_Information`) on the owner's PC, without
    // setting a mode. Index 0 is manual mode.
    Measured {
        model: "Alienware m16 R1",
        bios: "1.37.0",
        power_states: 6,
        codes: &[(1, 0xa0), (2, 0xa1), (3, 0xa2), (4, 0xa3), (5, 0xa4)],
    },
];

/// The codes by index that are known on `machine` before anything is learned:
/// what was saved for it, filled up with what was measured for its model.
pub fn codes_on_start(
    machine: &Machine,
    power_states: usize,
    saved: Option<&RememberedModes>,
) -> BTreeMap<usize, u8> {
    let saved = saved.filter(|modes| modes.fits(machine, power_states));
    let table = measured(MEASURED, machine, power_states);
    let mut codes = table.map_or_else(BTreeMap::new, |modes| modes.codes().clone());
    // What was seen on this machine goes before what was measured.
    for (&index, &code) in saved.into_iter().flat_map(RememberedModes::codes) {
        codes.retain(|_, &mut other| other != code);
        codes.insert(index, code);
    }
    codes
}

fn measured(table: &[Measured], machine: &Machine, power_states: usize) -> Option<RememberedModes> {
    table
        .iter()
        .filter(|row| machine.is(row.model, row.bios))
        .map(|row| {
            let codes = row.codes.iter().copied();
            RememberedModes::new(machine.clone(), row.power_states, codes)
        })
        .find(|modes| modes.fits(machine, power_states))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_serves_only_its_model_bios_and_count() {
        let table = [Measured {
            model: "Test model",
            bios: "1.0",
            power_states: 3,
            codes: &[(1, 0xa0)],
        }];
        let machine = |bios: &str| Machine {
            model: "test MODEL".to_owned(),
            bios: bios.to_owned(),
        };
        let codes = |bios: &str, count| {
            measured(&table, &machine(bios), count).map(|modes| modes.codes().clone())
        };

        assert_eq!(codes("1.0", 3), Some([(1, 0xa0)].into()));
        assert_eq!(codes("1.1", 3), None);
        assert_eq!(codes("1.0", 4), None);
    }
}
