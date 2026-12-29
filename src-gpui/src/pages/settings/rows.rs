//! The rows of each section, with the help text under each label.

use super::availability::Need;
use super::catalog::{Control, Row, binding, row, switch};
use super::values::{Choice, Number, Toggle};

const FORCED_CONTROL_LOCK: Need = Need::Locked(
    "Locked until testing shows that the computer obeys fan commands outside manual mode.",
);

pub(super) const APPLICATION: &[Row] = &[
    switch(
        "Keep running next to the clock when I close the window",
        "To close the app completely, right-click the icon and choose Exit.",
        Need::Nothing,
        Toggle::KeepRunning,
    ),
    switch(
        "Start with Windows",
        "Open the app when you sign in.",
        Need::Nothing,
        Toggle::StartWithWindows,
    )
    .not_yet(),
    switch(
        "Start minimised",
        "Open without showing the window.",
        Need::Nothing,
        Toggle::StartMinimised,
    )
    .not_yet(),
    switch(
        "Check for updates",
        "Look for a new version when the app starts.",
        Need::Nothing,
        Toggle::CheckForUpdates,
    )
    .not_yet(),
    switch(
        "Switch profiles automatically",
        "Follow each profile's triggers.",
        Need::Nothing,
        Toggle::SwitchProfiles,
    )
    .not_yet(),
    switch(
        "Ignore desktop",
        "Keep the profile when the desktop gets focus.",
        Need::Nothing,
        Toggle::IgnoreDesktop,
    )
    .not_yet(),
    switch(
        "Blink CapsLock on power mode change",
        "Flashes the CapsLock light when the power mode changes.",
        Need::Nothing,
        Toggle::CapsLockBlink,
    )
    .not_yet(),
];

pub(super) const MONITORING: &[Row] = &[
    switch(
        "Read temperatures and fan speeds",
        "Turn this off to stop all readings. Fan control needs it.",
        Need::Nothing,
        Toggle::Monitoring,
    ),
    row(
        "Update every",
        "How often temperatures and fan speeds are read, from 0.5 to 60 seconds. A shorter time \
         uses a little more CPU. It does not change how often manual fan control runs.",
        Need::Nothing,
        Control::Input(Number::PollingInterval),
    ),
    switch(
        "Disk sensors",
        "Include disk temperatures.",
        Need::Fans,
        Toggle::DiskSensors,
    )
    .not_yet(),
];

pub(super) const COOLING: &[Row] = &[
    switch(
        "Forced control",
        "Curves also act outside manual mode.",
        FORCED_CONTROL_LOCK,
        Toggle::ForcedControl,
    )
    .not_yet(),
    switch(
        "Restore previous power mode",
        "When off, the app goes to the power mode you picked. It always tries to leave manual \
         fan mode, and says so if it could not.",
        Need::Fans,
        Toggle::RestorePowerMode,
    )
    .not_yet(),
    switch(
        "Overclocking controls",
        "Shows the CPU temperature limit and the memory profile on the Fans page. For experienced \
         users. Each change asks first.",
        Need::Overclocking,
        Toggle::Overclocking,
    ),
];

pub(super) const LIGHTING: &[Row] = &[
    switch(
        "Lights on",
        "Turns the computer's lights on or off.",
        Need::Lights,
        Toggle::LightsOn,
    )
    .not_yet(),
    switch(
        "Keep power and indicator lights on",
        "Leave them lit when the other lights go off.",
        Need::Lights,
        Toggle::KeepPowerLights,
    )
    .not_yet(),
    switch(
        "Dim lights",
        "Makes the lights less bright, using the dim level.",
        Need::Lights,
        Toggle::Dimmed,
    )
    .not_yet(),
    row(
        "Dim level",
        "0 to 255.",
        Need::Lights,
        Control::Input(Number::DimLevel),
    )
    .not_yet(),
    switch(
        "Dim power and indicator lights too",
        "Dims the power and indicator lights along with the others.",
        Need::Lights,
        Toggle::DimPowerLights,
    )
    .not_yet(),
    switch(
        "Follow screen state",
        "Lights go off with the screen.",
        Need::Lights,
        Toggle::FollowScreen,
    )
    .not_yet(),
    switch(
        "Gamma correction",
        "Adjusts colours so the lights look closer to the colour you picked.",
        Need::Lights,
        Toggle::GammaCorrection,
    )
    .not_yet(),
    switch(
        "Names on grid",
        "Shows the name of each light on the grid of lights.",
        Need::Lights,
        Toggle::NamesOnGrid,
    )
    .not_yet(),
    switch(
        "Turn lights off when idle",
        "Switches the lights off when nobody uses the computer for the idle time.",
        Need::Lights,
        Toggle::OffWhenIdle,
    )
    .not_yet(),
    row(
        "Idle time",
        "Seconds, 1 to 3600.",
        Need::Lights,
        Control::Input(Number::OffAfterSeconds),
    )
    .not_yet(),
    switch(
        "Software effects",
        "Master switch for effects the app draws.",
        Need::Lights,
        Toggle::SoftwareEffects,
    )
    .not_yet(),
];

pub(super) const BATTERY: &[Row] = &[
    switch(
        "Lights off",
        "Switches the lights off while the computer runs on battery.",
        Need::Lights,
        Toggle::BatteryLightsOff,
    )
    .not_yet(),
    switch(
        "Dim lights",
        "Makes the lights less bright while the computer runs on battery.",
        Need::Lights,
        Toggle::BatteryDim,
    )
    .not_yet(),
    switch(
        "Pause fan control",
        "Turns cooling control off on battery power.",
        Need::Fans,
        Toggle::BatteryPauseFans,
    )
    .not_yet(),
    switch(
        "Pause effects",
        "Stops the effects the app draws while the computer runs on battery.",
        Need::Lights,
        Toggle::BatteryPauseEffects,
    )
    .not_yet(),
    row(
        "Display refresh rate",
        "Rate to use on battery power.",
        Need::Nothing,
        Control::Select(Choice::BatteryRefreshRate),
    )
    .not_yet(),
];

pub(super) const SHORTCUTS: &[Row] = &[
    switch(
        "Global hotkeys",
        "Not active yet: this version registers no hotkeys.",
        Need::Nothing,
        Toggle::GlobalHotkeys,
    )
    .not_yet(),
    binding(
        "Lights on or off",
        "Turns the lights on or off from any app.",
        "Ctrl+Shift+F12",
    )
    .not_yet(),
    binding(
        "Dim lights",
        "Turns dimming on or off from any app.",
        "Ctrl+Shift+F11",
    )
    .not_yet(),
    binding(
        "Software effects",
        "Starts or stops the effects the app draws.",
        "Ctrl+Shift+F10",
    )
    .not_yet(),
    binding(
        "Profile auto switch",
        "Turns automatic profile switching on or off.",
        "Ctrl+Shift+F9",
    )
    .not_yet(),
    binding(
        "Brightness up or down",
        "Raises or lowers the brightness of the lights.",
        "Ctrl+Shift+Plus or Minus",
    )
    .not_yet(),
    binding(
        "Switch profile",
        "Picks a profile by its number.",
        "Ctrl+Shift+0 to 9",
    )
    .not_yet(),
    binding(
        "Switch power mode",
        "Picks a power mode by its number.",
        "Ctrl+Alt+0 to 9",
    )
    .not_yet(),
    binding(
        "Cycle lights: on, dim, off",
        "Steps the lights through on, dimmed and off.",
        "F18",
    )
    .not_yet(),
    binding(
        "G-Mode",
        "Turns G-Mode, the full cooling mode, on or off.",
        "F17",
    )
    .not_yet(),
];

pub(super) const SYSTEM: &[Row] = &[switch(
    "Disable AWCC service while running",
    "Stops Alienware Command Center, Dell's own app, while this app is open.",
    Need::Administrator,
    Toggle::DisableAwcc,
)
.not_yet()];

pub(super) const ABOUT: &[Row] = &[
    row(
        "About this app",
        "An unofficial project, not from Dell. This is a test version.",
        Need::Nothing,
        Control::Text("Preview"),
    ),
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
        Control::Link("github.com/gmolinamendez/Alienware-Tools"),
    ),
    row(
        "Check for updates now",
        "Not available yet.",
        Need::Nothing,
        Control::Text("--"),
    )
    .not_yet(),
];
