//! Which index selects which power mode code. One index has one code and one
//! code has one index.

use std::collections::BTreeMap;

use alien_core::PowerMode;

#[derive(Debug, Default)]
pub(super) struct KnownModes(BTreeMap<u8, usize>);

impl KnownModes {
    pub(super) fn index_of(&self, code: u8) -> Option<usize> {
        self.0.get(&code).copied()
    }

    pub(super) fn code_at(&self, index: usize) -> Option<u8> {
        let mut entries = self.0.iter();
        entries.find(|&(_, &at)| at == index).map(|(&code, _)| code)
    }

    /// Replaces what was known about either of the two.
    pub(super) fn learn(&mut self, index: usize, code: u8) {
        self.0.retain(|_, &mut at| at != index);
        self.0.insert(code, index);
    }

    pub(super) fn forget(&mut self, code: u8) {
        self.0.remove(&code);
    }

    /// Adds the entries, code by index, that contradict nothing known.
    pub(super) fn fill(&mut self, entries: &BTreeMap<usize, u8>) {
        for (&index, &code) in entries {
            if self.index_of(code).is_none() && self.code_at(index).is_none() {
                self.0.insert(code, index);
            }
        }
    }

    /// The BIOS modes, code by index. Index 0 is manual mode.
    pub(super) fn normal(&self) -> BTreeMap<usize, u8> {
        let kept = self
            .0
            .iter()
            .filter(|&(&code, &index)| index != 0 && PowerMode::is_normal(code));
        kept.map(|(&code, &index)| (index, code)).collect()
    }
}
