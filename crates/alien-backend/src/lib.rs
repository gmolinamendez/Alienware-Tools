//! Adapter between the UI and the external command-line tools.
//!
//! [`MockBackend`] is the default. [`CliBackend`] has to be chosen explicitly.
//! Reading goes through [`ReadBackend`]. Writing is possible only through
//! [`CoolingControl`], which nothing enables by itself.

mod backend;
mod cli;
mod control;
mod mock;
mod power_cfg;
mod process;

pub use backend::{BackendError, ReadBackend};
pub use cli::CliBackend;
pub use control::{
    Command, CoolingControl, CoolingPermit, DisableError, DisableReport, EnableError, FanLoop,
    FanPlan, LoopEvent, LoopExit, LoopReport, LoopSettings, ModeSource, OverclockingConfirmer,
    PlanBoost, PlanWrite, Restore, SensorCurve, StartError, StopRequest, TccConfirmation,
    ThermalWriter, Written, XmpConfirmation,
};
pub use mock::{MockBackend, MockScenario};
pub use process::{OutputStream, ProcessError, ProcessLimits};
pub(crate) use process::{ProcessOutput, ProcessRunner};
