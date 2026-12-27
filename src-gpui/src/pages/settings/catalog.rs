//! The sections of section 4.5 and the rows in each, with their text.

use super::availability::Need;
use super::draft::{Choice, Number, Toggle};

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

const fn row(label: &'static str, help: &'static str, need: Need, control: Control) -> Row {
    Row {
        label,
        help,
        need,
        control,
    }
}

const fn switch(label: &'static str, help: &'static str, need: Need, toggle: Toggle) -> Row {
    row(label, help, need, Control::Switch(toggle))
}

const fn binding(label: &'static str, keys: &'static str) -> Row {
    row(label, "", Need::Nothing, Control::Text(keys))
}

const FORCED_CONTROL_LOCK: Need = Need::Locked(
    "Locked until testing shows that the computer obeys fan commands outside manual mode.",
);

const APPLICATION: &[Row] = &[
    switch(
        "Start with Windows",
        "Open the app when you sign in.",
        Need::Nothing,
        Toggle::StartWithWindows,
    ),
    switch(
        "Start minimised",
        "Open without showing the window.",
        Need::Nothing,
        Toggle::StartMinimised,
    ),
    switch(
        "Check for updates",
        "Look for a new version when the app starts.",
        Need::Nothing,
        Toggle::CheckForUpdates,
    ),
    switch(
        "Switch profiles automatically",
        "Follow each profile's triggers.",
        Need::Nothing,
        Toggle::SwitchProfiles,
    ),
    switch(
        "Ignore desktop",
        "Keep the profile when the desktop gets focus.",
        Need::Nothing,
        Toggle::IgnoreDesktop,
    ),
    switch(
        "Blink CapsLock on power mode change",
        "Flashes the CapsLock light when the power mode changes.",
        Need::Nothing,
        Toggle::CapsLockBlink,
    ),
];

const MONITORING: &[Row] = &[
    switch(
        "Enable fan control and monitoring",
        "Needs administrator rights. It never turns control on by itself.",
        Need::Administrator,
        Toggle::Monitoring,
    ),
    row(
        "Polling interval",
        "How often readings refresh. It does not change how often manual fan control runs.",
        Need::Nothing,
        Control::Select(Choice::PollingInterval),
    ),
    switch(
        "Disk sensors",
        "Include disk temperatures.",
        Need::Fans,
        Toggle::DiskSensors,
    ),
];

const COOLING: &[Row] = &[
    switch(
        "Forced control",
        "Curves also act outside manual mode.",
        FORCED_CONTROL_LOCK,
        Toggle::ForcedControl,
    ),
    switch(
        "Restore previous power mode",
        "When off, the app goes to the power mode you picked. It always tries to leave manual \
         fan mode, and says so if it could not.",
        Need::Fans,
        Toggle::RestorePowerMode,
    ),
    switch(
        "Overclocking controls",
        "Show TCC and XMP on the Fans tab. Each change still asks for confirmation.",
        Need::Fans,
        Toggle::Overclocking,
    ),
];

const LIGHTING: &[Row] = &[
    switch("Lights on", "", Need::Lights, Toggle::LightsOn),
    switch(
        "Keep power and indicator lights on",
        "Leave them lit when the other lights go off.",
        Need::Lights,
        Toggle::KeepPowerLights,
    ),
    switch("Dim lights", "", Need::Lights, Toggle::Dimmed),
    row(
        "Dim level",
        "0 to 255.",
        Need::Lights,
        Control::Input(Number::DimLevel),
    ),
    switch(
        "Dim power and indicator lights too",
        "",
        Need::Lights,
        Toggle::DimPowerLights,
    ),
    switch(
        "Follow screen state",
        "Lights go off with the screen.",
        Need::Lights,
        Toggle::FollowScreen,
    ),
    switch(
        "Gamma correction",
        "",
        Need::Lights,
        Toggle::GammaCorrection,
    ),
    switch("Names on grid", "", Need::Lights, Toggle::NamesOnGrid),
    switch(
        "Turn lights off when idle",
        "",
        Need::Lights,
        Toggle::OffWhenIdle,
    ),
    row(
        "Idle time",
        "Seconds, 1 to 3600.",
        Need::Lights,
        Control::Input(Number::OffAfterSeconds),
    ),
    switch(
        "Software effects",
        "Master switch for effects the app draws.",
        Need::Lights,
        Toggle::SoftwareEffects,
    ),
];

const BATTERY: &[Row] = &[
    switch("Lights off", "", Need::Lights, Toggle::BatteryLightsOff),
    switch("Dim lights", "", Need::Lights, Toggle::BatteryDim),
    switch(
        "Pause fan control",
        "Turns cooling control off on battery power.",
        Need::Fans,
        Toggle::BatteryPauseFans,
    ),
    switch(
        "Pause effects",
        "",
        Need::Lights,
        Toggle::BatteryPauseEffects,
    ),
    row(
        "Display refresh rate",
        "Rate to use on battery power.",
        Need::Nothing,
        Control::Select(Choice::BatteryRefreshRate),
    ),
];

const SHORTCUTS: &[Row] = &[
    switch(
        "Global hotkeys",
        "Not active yet: this version registers no hotkeys.",
        Need::Nothing,
        Toggle::GlobalHotkeys,
    ),
    binding("Lights on or off", "Ctrl+Shift+F12"),
    binding("Dim lights", "Ctrl+Shift+F11"),
    binding("Software effects", "Ctrl+Shift+F10"),
    binding("Profile auto switch", "Ctrl+Shift+F9"),
    binding("Brightness up or down", "Ctrl+Shift+Plus or Minus"),
    binding("Switch profile", "Ctrl+Shift+0 to 9"),
    binding("Switch power mode", "Ctrl+Alt+0 to 9"),
    binding("Cycle lights: on, dim, off", "F18"),
    binding("G-Mode", "F17"),
];

const SYSTEM: &[Row] = &[switch(
    "Disable AWCC service while running",
    "Needs administrator rights.",
    Need::Administrator,
    Toggle::DisableAwcc,
)];

const ABOUT: &[Row] = &[
    row(
        "Version",
        "",
        Need::Nothing,
        Control::Text(env!("CARGO_PKG_VERSION")),
    ),
    row("License", "", Need::Nothing, Control::Text("MIT")),
    row(
        "Homepage",
        "",
        Need::Nothing,
        Control::Text("github.com/gmolinamendez/Alienware-Tools"),
    ),
    row(
        "Check for updates now",
        "Not available yet.",
        Need::Nothing,
        Control::Text("--"),
    ),
];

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
