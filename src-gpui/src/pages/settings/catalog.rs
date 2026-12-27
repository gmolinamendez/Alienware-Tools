//! The sections of section 4.5 and the rows in each, with their text.

use super::availability::Need;
use super::draft::{Choice, Number, Toggle};
use super::rows::{ABOUT, APPLICATION, BATTERY, COOLING, LIGHTING, MONITORING, SHORTCUTS, SYSTEM};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Application,
    Monitoring,
    Cooling,
    Lighting,
    Battery,
    Shortcuts,
    System,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Switch(Toggle),
    Select(Choice),
    Input(Number),
    /// Read-only text on the right.
    Text(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: &'static str,
    pub help: &'static str,
    pub need: Need,
    pub control: Control,
}

pub(super) const fn row(
    label: &'static str,
    help: &'static str,
    need: Need,
    control: Control,
) -> Row {
    Row {
        label,
        help,
        need,
        control,
    }
}

pub(super) const fn switch(
    label: &'static str,
    help: &'static str,
    need: Need,
    toggle: Toggle,
) -> Row {
    row(label, help, need, Control::Switch(toggle))
}

pub(super) const fn binding(label: &'static str, help: &'static str, keys: &'static str) -> Row {
    row(label, help, Need::Nothing, Control::Text(keys))
}

impl Section {
    /// In list order; the position is the list index.
    pub const ALL: [Self; 8] = [
        Self::Application,
        Self::Monitoring,
        Self::Cooling,
        Self::Lighting,
        Self::Battery,
        Self::Shortcuts,
        Self::System,
        Self::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Application => "Application",
            Self::Monitoring => "Monitoring",
            Self::Cooling => "Cooling",
            Self::Lighting => "Lighting",
            Self::Battery => "Battery",
            Self::Shortcuts => "Shortcuts",
            Self::System => "System",
            Self::About => "About",
        }
    }

    pub fn rows(self) -> &'static [Row] {
        match self {
            Self::Application => APPLICATION,
            Self::Monitoring => MONITORING,
            Self::Cooling => COOLING,
            Self::Lighting => LIGHTING,
            Self::Battery => BATTERY,
            Self::Shortcuts => SHORTCUTS,
            Self::System => SYSTEM,
            Self::About => ABOUT,
        }
    }
}
