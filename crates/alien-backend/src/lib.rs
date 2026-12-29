//! Adapter between the UI and the external command-line tools.
//!
//! [`MockBackend`] is the default. [`CliBackend`] has to be chosen explicitly.
//! Reading goes through [`ReadBackend`]. Writing is possible only through
//! [`CoolingControl`] and [`LightingControl`], which nothing enables by itself.

mod backend;
mod cli;
mod control;
mod known_models;
mod mock;
mod power_cfg;
mod process;

pub use backend::{BackendError, ReadBackend};
pub use cli::CliBackend;
pub use control::{
    BoostKeeper, Command, CoolingControl, CoolingPermit, DisableError, DisableReport, EnableError,
    FanLoop, FanPlan, GivenBack, KnownState, LightCommand, LightRefusal, LightWriteError,
    LightingControl, LightingDisabled, LightingPermit, LightingState, LightingWriter, LightsSent,
    LoopEvent, LoopExit, LoopReport, LoopSettings, ManualHold, ManualWatch, ModeSource,
    OverclockingConfirmer, PlanBoost, PlanWrite, Restore, SensorCurve, SentLights, StartError,
    StopRequest, TccConfirmation, ThermalWriter, Written, XmpConfirmation, codes_on_start,
    effect_refusal, power_button_refusal, power_button_warning,
};
pub use known_models::is_light_controller;
pub use mock::{MockBackend, MockScenario};
pub use process::{OutputStream, ProcessError, ProcessLimits, clean_command};
pub(crate) use process::{ProcessOutput, ProcessRunner};
