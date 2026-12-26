use alien_core::{Capabilities, LightingInventory, ThermalSnapshot};

use crate::ProcessError;

/// Reads only. Nothing behind this trait changes hardware.
///
/// Calls block, so run them off the UI thread.
pub trait ReadBackend: Send + Sync {
    fn capabilities(&self) -> Result<Capabilities, BackendError>;
    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError>;
    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError>;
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
