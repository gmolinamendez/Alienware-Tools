//! Writes. Nothing here runs unless the user enables them: thermal and power
//! through [`CoolingControl`], lights through [`LightingControl`].

mod boost_record;
mod cpu_boost;
mod fan_loop;
mod full_gaming;
mod g_mode;
mod hurry;
mod known_modes;
mod lighting;
mod measured_modes;
mod permit;
mod restore;
mod session;
#[cfg(test)]
mod tests;
mod watch;

use std::time::Duration;

use alien_core::{Machine, ThermalSnapshot, XmpProfile};

use crate::{BackendError, ReadBackend};

pub use boost_record::BoostKeeper;
pub(crate) use cpu_boost::{PlanAction, Supply};
pub use cpu_boost::{PlanBoost, PlanWrite};
pub use fan_loop::{
    FanLoop, FanPlan, LoopEvent, LoopExit, LoopReport, LoopSettings, Restore, SensorCurve,
    StartError, StopRequest,
};
pub use known_modes::KnownState;
pub(crate) use lighting::Steps;
pub use lighting::{
    LightCommand, LightRefusal, LightWriteError, LightingControl, LightingDisabled, LightingPermit,
    LightingState, LightingWriter, LightsSent, SentLights, effect_refusal, power_button_refusal,
    power_button_warning,
};
pub use measured_modes::codes_on_start;
pub use permit::{CoolingPermit, OverclockingConfirmer, TccConfirmation, XmpConfirmation};
pub use restore::{DisableError, DisableReport, ModeSource};
pub use session::{CoolingControl, EnableError};
pub use watch::{GivenBack, ManualHold, ManualWatch};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    Manual,
    Power(usize),
    GMode(bool),
    /// One value per fan, each a percentage.
    FanBoost(Vec<u8>),
    Tcc(u8),
    Xmp(XmpProfile),
}

/// A validated write. Only [`CoolingControl`] can make one.
#[derive(Debug)]
pub struct Command(pub(crate) Action);

/// What one write produced.
#[derive(Debug)]
pub struct Written {
    /// For a power mode write, the mode code the tool announced.
    pub(crate) sent: Result<Option<u8>, BackendError>,
    /// The state read after the write, whether or not it succeeded.
    pub(crate) after: Result<ThermalSnapshot, BackendError>,
}

/// The write side of a backend, kept apart from [`ReadBackend`] so that code
/// holding only a reader cannot change anything.
///
/// Its methods take and return types that only this crate can build.
pub trait ThermalWriter: ReadBackend {
    /// Sends one command and reads the state back. Waits for a running read.
    /// An error means nothing was sent.
    fn write(&self, command: &Command) -> Result<Written, BackendError>;

    /// The boost mode stored in `plan`, or in the active plan.
    fn plan_boost(&self, plan: Option<&str>) -> Result<PlanBoost, BackendError>;

    /// Changes a power plan. An error means the change may not have happened.
    fn write_plan(&self, write: &PlanWrite) -> Result<(), BackendError>;

    /// Like `thermal_snapshot`, but waits for a running read.
    fn settled_snapshot(&self) -> Result<ThermalSnapshot, BackendError>;

    /// Like `settled_snapshot`, but gives up on a busy tool sooner, so that a
    /// reading is never long overdue.
    fn loop_snapshot(&self) -> Result<ThermalSnapshot, BackendError>;

    /// The longest one `loop_snapshot` can take once no other call of this
    /// process holds the tool.
    fn max_read_time(&self) -> Duration;

    /// Index of the power mode the tool applies when G-mode is turned off.
    fn g_mode_return_index(&self) -> u8;

    // The three below matter when the computer is about to sleep, and the
    // way out of manual mode must be the next run of the tool. A backend
    // that takes no time may leave them as they are.

    /// Like [`loop_snapshot`](Self::loop_snapshot), but starts no further run
    /// of the tool once `hurried` says so.
    fn loop_snapshot_unless(
        &self,
        hurried: &dyn Fn() -> bool,
    ) -> Result<ThermalSnapshot, BackendError> {
        let _ = hurried;
        self.loop_snapshot()
    }

    /// Like [`write`](Self::write), but once `hurried` says so the command is
    /// not sent if it has not been, and not read back if it has.
    fn write_unless(
        &self,
        command: &Command,
        hurried: &dyn Fn() -> bool,
    ) -> Result<Written, BackendError> {
        let _ = hurried;
        self.write(command)
    }

    /// Like [`write`](Self::write), but with no probe first where this run has
    /// probed before.
    fn write_at_once(&self, command: &Command) -> Result<Written, BackendError> {
        self.write(command)
    }

    /// What the saved power modes are kept for. `None` means they are
    /// neither used nor saved.
    fn machine(&self) -> Option<Machine> {
        None
    }
}
