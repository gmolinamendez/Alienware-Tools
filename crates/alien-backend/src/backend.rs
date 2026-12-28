use alien_core::{Capabilities, CpuBoost, LightingInventory, ThermalSnapshot};

use crate::ProcessError;

/// Reads only. Nothing behind this trait changes hardware.
///
/// Calls block, so run them off the UI thread.
pub trait ReadBackend: Send + Sync {
    fn capabilities(&self) -> Result<Capabilities, BackendError>;
    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError>;
    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError>;
    /// The CPU boost mode of the active power plan.
    fn cpu_boost(&self) -> Result<CpuBoost, BackendError> {
        Err(BackendError::Unsupported("CPU boost mode"))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    #[error("no supported fan control device")]
    NoFanDevice,
    #[error("no supported light device")]
    NoLightDevice,
    #[error("lighting cannot be read without risking a write")]
    LightingUnavailable,
    #[error("administrator rights are required")]
    NotAdministrator,
    #[error("cooling control is off")]
    ControlOff,
    #[error("the old CPU boost mode could not be saved")]
    NotRecorded,
    #[error("turn G-mode off first")]
    GModeOn,
    #[error("turn G-mode off with the keyboard key first")]
    GModeNeedsKeyboard,
    #[error("the machine is still in manual mode (fans at full: {fans_at_full})")]
    StillInManualMode { fans_at_full: bool },
    #[error("choose a power mode to return to first")]
    NoReturnMode,
    #[error("this machine has no {0}")]
    Unsupported(&'static str),
    #[error("invalid value: {0}")]
    InvalidValue(&'static str),
    #[error("{0} could not be read, so nothing was changed")]
    Unreadable(&'static str),
    #[error("the tool refused the change")]
    Rejected,
    #[error("the TCC limit must be between {min} and {max}")]
    TccOutOfRange { min: u8, max: u8 },
    #[error("the backend is not available")]
    Unavailable,
    #[error("a read is already running")]
    Busy,
    #[error("the tool crashed (exit code {exit_code:?})")]
    Crashed { exit_code: Option<i32> },
    #[error("unexpected output from the tool: {0}")]
    UnexpectedOutput(&'static str),
    #[error(transparent)]
    Process(ProcessError),
}
