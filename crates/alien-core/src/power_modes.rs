//! Which power state leads to which mode code, as seen on one machine.

use std::collections::BTreeMap;

use crate::PowerMode;

/// What tells one machine's firmware from another's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    pub model: String,
    /// A BIOS update may reorder the power states.
    pub bios: String,
}

impl Machine {
    /// Spaces and letter case do not count.
    pub fn is(&self, model: &str, bios: &str) -> bool {
        let plain = |text: &str| {
            let kept = text.chars().filter(|c| !c.is_whitespace());
            kept.collect::<String>().to_lowercase()
        };
        plain(&self.model) == plain(model) && plain(&self.bios) == plain(bios)
    }
}

/// The normal power modes seen on a machine, by the index of the power state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RememberedModes {
    machine: Machine,
    power_states: usize,
    codes: BTreeMap<usize, u8>,
}

impl RememberedModes {
    /// Entries may come from a file, so only those that can be true are kept:
    /// no manual mode or G-mode, no index the machine does not have, and no
    /// index or code that two entries claim.
    pub fn new(
        machine: Machine,
        power_states: usize,
        entries: impl IntoIterator<Item = (usize, u8)>,
    ) -> Self {
        let entries: Vec<(usize, u8)> = entries
            .into_iter()
            .filter(|&(index, code)| {
                index != 0 && index < power_states && PowerMode::is_normal(code)
            })
            .collect();
        let claimed_once = |&(index, code): &(usize, u8)| {
            let clashes = entries
                .iter()
                .filter(|&&(other, same)| (other == index) != (same == code));
            clashes.count() == 0
        };
        let codes = entries.iter().copied().filter(claimed_once).collect();
        Self {
            machine,
            power_states,
            codes,
        }
    }

    pub fn machine(&self) -> &Machine {
        &self.machine
    }

    pub fn power_states(&self) -> usize {
        self.power_states
    }

    /// Code by index.
    pub fn codes(&self) -> &BTreeMap<usize, u8> {
        &self.codes
    }

    /// Whether what was seen then holds for `machine` now.
    pub fn fits(&self, machine: &Machine, power_states: usize) -> bool {
        self.power_states == power_states && machine.is(&self.machine.model, &self.machine.bios)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(model: &str, bios: &str) -> Machine {
        Machine {
            model: model.to_owned(),
            bios: bios.to_owned(),
        }
    }

    #[test]
    fn only_entries_that_can_be_true_are_kept() {
        let entries = [
            (0, 0x10),
            (9, 0x11),
            (1, PowerMode::MANUAL_RAW),
            (2, PowerMode::G_MODE_RAW),
            (3, 0xa0),
            // One code on two indexes, and one index with two codes.
            (4, 0xa1),
            (5, 0xa1),
            (6, 0xa2),
            (6, 0xa3),
            // Said twice, the same: nothing clashes.
            (7, 0xa4),
            (7, 0xa4),
        ];

        let kept = RememberedModes::new(machine("m16", "1.0"), 9, entries);

        assert_eq!(kept.codes(), &BTreeMap::from([(3, 0xa0), (7, 0xa4)]));
    }

    #[test]
    fn it_fits_only_the_same_model_bios_and_count() {
        let kept = RememberedModes::new(machine("Alienware m16 R1", "1.37.0"), 5, []);

        assert!(kept.fits(&machine("alienware  M16 r1", "1.37.0"), 5));
        assert!(!kept.fits(&machine("Alienware m16 R2", "1.37.0"), 5));
        assert!(!kept.fits(&machine("Alienware m16 R1", "1.38.0"), 5));
        assert!(!kept.fits(&machine("Alienware m16 R1", "1.37.0"), 6));
    }
}
