//! Values that can be written, and what reading them back showed.

use std::collections::{BTreeMap, BTreeSet};

/// Windows processor performance boost mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuBoostMode {
    Disabled,
    Enabled,
    Aggressive,
    Efficient,
    EfficientAggressive,
}

impl CpuBoostMode {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Disabled),
            1 => Some(Self::Enabled),
            2 => Some(Self::Aggressive),
            3 => Some(Self::Efficient),
            4 => Some(Self::EfficientAggressive),
            _ => None,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Self::Disabled => 0,
            Self::Enabled => 1,
            Self::Aggressive => 2,
            Self::Efficient => 3,
            Self::EfficientAggressive => 4,
        }
    }
}

/// The boost mode codes a power plan holds. Windows has codes beyond the five
/// of [`CpuBoostMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuBoost {
    pub plugged_in: u32,
    pub on_battery: u32,
}

/// A memory XMP profile number the firmware accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XmpProfile(u8);

impl XmpProfile {
    pub const MAX: u8 = 2;

    pub fn new(number: u8) -> Option<Self> {
        (number <= Self::MAX).then_some(Self(number))
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

/// One boost value the app changed, as raw codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoostChange {
    /// The value from before the app wrote over it.
    pub original: u32,
    /// Everything the app wrote over it.
    pub written: BTreeSet<u32>,
}

/// The boost values the app changed, by power plan: plugged in, then on
/// battery. Kept on disk so that the old values survive a crash.
pub type BoostRecord = BTreeMap<String, [Option<BoostChange>; 2]>;

/// The values that would come back, `None` where nothing changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BoostReturn {
    pub plugged_in: Option<u32>,
    pub on_battery: Option<u32>,
}

/// What the machine reported after a write. The tool's own success message is
/// never taken as proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Readback<T> {
    Confirmed(T),
    /// The machine reports something else than was asked for.
    Differs(T),
    /// The value could not be read.
    Unknown,
}
