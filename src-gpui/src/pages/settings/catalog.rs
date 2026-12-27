//! The sections of section 4.5 and the rows in each, with their text.

use super::availability::Need;
use super::rows::{ABOUT, APPLICATION, BATTERY, COOLING, LIGHTING, MONITORING, SHORTCUTS, SYSTEM};
use super::values::{Choice, Number, Toggle};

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
    pub shown: Shown,
}

/// Who sees a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Always,
    /// In the part that is closed at first.
    Advanced,
    /// Nothing acts on it yet, so it is not shown.
    NotYet,
}

impl Row {
    pub(super) const fn advanced(mut self) -> Self {
        self.shown = Shown::Advanced;
        self
    }

    pub(super) const fn not_yet(mut self) -> Self {
        self.shown = Shown::NotYet;
        self
    }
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
        shown: Shown::Always,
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

    /// The sections with a row to show.
    pub fn listed() -> impl Iterator<Item = Self> {
        Self::ALL
            .into_iter()
            .filter(|section| section.rows().iter().any(|row| row.shown != Shown::NotYet))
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
