//! The rows of each section, with the help text under each label.

use super::availability::Need;
use super::catalog::{Control, Row, binding, row, switch};
use super::draft::{Choice, Number, Toggle};

const FORCED_CONTROL_LOCK: Need = Need::Locked(
    "Locked until testing shows that the computer obeys fan commands outside manual mode.",
);

pub(super) const APPLICATION: &[Row] = &[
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

pub(super) const MONITORING: &[Row] = &[
    switch(
        "Enable fan control and monitoring",
        "It never turns control on by itself.",
        Need::Administrator,
        Toggle::Monitoring,
    ),
    row(
        "Polling interval",
        "Milliseconds, 500 to 60000. How often temperatures and fan speeds refresh. \
         1000 is once a second. A lower number uses a little more CPU. It does not change how often \
         manual fan control runs.",
        Need::Nothing,
        Control::Input(Number::PollingMilliseconds),
    ),
    switch(
        "Disk sensors",
        "Include disk temperatures.",
        Need::Fans,
        Toggle::DiskSensors,
    ),
];

pub(super) const COOLING: &[Row] = &[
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

pub(super) const LIGHTING: &[Row] = &[
    switch(
        "Lights on",
        "Turns the computer's lights on or off.",
        Need::Lights,
        Toggle::LightsOn,
    ),
    switch(
        "Keep power and indicator lights on",
        "Leave them lit when the other lights go off.",
        Need::Lights,
        Toggle::KeepPowerLights,
    ),
    switch(
        "Dim lights",
        "Makes the lights less bright, using the dim level.",
        Need::Lights,
        Toggle::Dimmed,
    ),
    row(
        "Dim level",
        "0 to 255.",
        Need::Lights,
        Control::Input(Number::DimLevel),
    ),
    switch(
        "Dim power and indicator lights too",
        "Dims the power and indicator lights along with the others.",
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
        "Adjusts colours so the lights look closer to the colour you picked.",
        Need::Lights,
        Toggle::GammaCorrection,
    ),
    switch(
        "Names on grid",
        "Shows the name of each light on the grid of lights.",
        Need::Lights,
        Toggle::NamesOnGrid,
    ),
    switch(
        "Turn lights off when idle",
        "Switches the lights off when nobody uses the computer for the idle time.",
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

pub(super) const BATTERY: &[Row] = &[
    switch(
        "Lights off",
        "Switches the lights off while the computer runs on battery.",
        Need::Lights,
        Toggle::BatteryLightsOff,
    ),
    switch(
        "Dim lights",
        "Makes the lights less bright while the computer runs on battery.",
        Need::Lights,
        Toggle::BatteryDim,
    ),
    switch(
        "Pause fan control",
        "Turns cooling control off on battery power.",
        Need::Fans,
        Toggle::BatteryPauseFans,
    ),
    switch(
        "Pause effects",
        "Stops the effects the app draws while the computer runs on battery.",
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

pub(super) const SHORTCUTS: &[Row] = &[
    switch(
        "Global hotkeys",
        "Not active yet: this version registers no hotkeys.",
        Need::Nothing,
        Toggle::GlobalHotkeys,
    ),
    binding(
        "Lights on or off",
        "Turns the lights on or off from any app.",
        "Ctrl+Shift+F12",
    ),
    binding(
        "Dim lights",
        "Turns dimming on or off from any app.",
        "Ctrl+Shift+F11",
    ),
    binding(
        "Software effects",
        "Starts or stops the effects the app draws.",
        "Ctrl+Shift+F10",
    ),
    binding(
        "Profile auto switch",
        "Turns automatic profile switching on or off.",
        "Ctrl+Shift+F9",
    ),
    binding(
        "Brightness up or down",
        "Raises or lowers the brightness of the lights.",
        "Ctrl+Shift+Plus or Minus",
    ),
    binding(
        "Switch profile",
        "Picks a profile by its number.",
        "Ctrl+Shift+0 to 9",
    ),
    binding(
        "Switch power mode",
        "Picks a power mode by its number.",
        "Ctrl+Alt+0 to 9",
    ),
    binding(
        "Cycle lights: on, dim, off",
        "Steps the lights through on, dimmed and off.",
        "F18",
    ),
    binding(
        "G-Mode",
        "Turns G-Mode, the full cooling mode, on or off.",
        "F17",
    ),
];

pub(super) const SYSTEM: &[Row] = &[switch(
    "Disable AWCC service while running",
    "Stops Alienware Command Center, Dell's own app, while this app is open.",
    Need::Administrator,
    Toggle::DisableAwcc,
)];

pub(super) const ABOUT: &[Row] = &[
    row(
        "Version",
        "The version of this app.",
        Need::Nothing,
        Control::Text(env!("CARGO_PKG_VERSION")),
    ),
    row(
        "License",
        "The terms under which you may use and change the app.",
        Need::Nothing,
        Control::Text("MIT"),
    ),
    row(
        "Homepage",
        "Where the source code and new versions are.",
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
