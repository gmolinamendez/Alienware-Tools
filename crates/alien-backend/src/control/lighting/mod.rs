//! Lighting writes. Nothing here runs unless the user enables lighting
//! control: see [`LightingControl`]. It is separate from cooling control.
//!
//! The vendor tool cannot prove that a light changed, so the only results are
//! "sent, not confirmed" and an error.

mod mock;
mod rules;
#[cfg(test)]
mod tests;

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use alien_core::{EffectAction, LightAddress, LightWrite, LightingInventory, Rgb};

use crate::{BackendError, ReadBackend};

pub use mock::SentLights;
pub use rules::{LightRefusal, effect_refusal, power_button_refusal, power_button_warning};

/// What one status read shows right before a write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LightingState {
    pub inventory: LightingInventory,
    /// Dell's LightFX library initialised. The tool then skips the packet that
    /// makes several devices show a colour (backend-contract.md, section 3.3).
    pub dell_software_loaded: bool,
}

/// A checked write. Only [`LightingControl`] can make one.
#[derive(Debug)]
pub struct LightCommand(pub(crate) Steps);

/// Each light is the device number from the status read and the light number.
#[derive(Debug)]
pub(crate) enum Steps {
    Effects {
        speed: u8,
        length: u8,
        actions: Vec<EffectAction>,
        lights: Vec<(usize, u8)>,
    },
    /// Stored in the device.
    PowerButton {
        plugged_in: Rgb,
        on_battery: Rgb,
        lights: Vec<(usize, u8)>,
    },
}

/// The write side of lighting, kept apart from [`ReadBackend`].
pub trait LightingWriter: ReadBackend {
    /// Reads without writing. Waits for a running read.
    fn state_for_write(&self) -> Result<LightingState, BackendError>;

    /// Sends one command. `stopped` is asked after any waiting, right before
    /// the tool starts: `Ok(false)` means it said yes and nothing was run.
    /// `Ok(true)` means only that the tool finished normally.
    fn send(
        &self,
        command: &LightCommand,
        stopped: &dyn Fn() -> bool,
    ) -> Result<bool, BackendError>;
}

#[derive(Debug, thiserror::Error)]
pub enum LightWriteError {
    #[error("lighting control is off")]
    Off,
    #[error("{0}; nothing was sent")]
    Refused(&'static str),
    #[error(transparent)]
    Guard(#[from] alien_core::LightingError),
    #[error("nothing was sent: {0}")]
    NotSent(BackendError),
    #[error("the write failed and may have partly reached the lights: {0}")]
    Failed(BackendError),
}

/// The tool finished. Whether a light changed is not known.
#[derive(Debug, PartialEq, Eq)]
pub struct LightsSent {
    pub dell_software_loaded: bool,
    /// Selected power-button lights that were left alone.
    pub skipped_power_buttons: Vec<LightAddress>,
}

impl fmt::Display for LightsSent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Sent, not confirmed.")?;
        if self.dell_software_loaded {
            formatter
                .write_str(" Dell's lighting software is loaded, so the change may not show.")?;
        }
        Ok(())
    }
}

/// What to tell the user when lighting control is turned off.
#[derive(Debug, PartialEq, Eq)]
pub struct LightingDisabled;

impl fmt::Display for LightingDisabled {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "Lighting control is off. The earlier colours cannot be read back or restored.",
        )
    }
}

/// Allows lighting writes until control is disabled. It is not enough for the
/// power button, which also needs a confirmation inside its [`LightWrite`].
#[derive(Debug)]
pub struct LightingPermit {
    session: u64,
}

/// Shared by all controls, so a permit never matches another control.
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

/// The only way to write lights. Calls block, so make them off the UI thread.
pub struct LightingControl {
    writer: Arc<dyn LightingWriter>,
    /// Held for a whole write, so that writes never interleave.
    session: Mutex<Option<u64>>,
    stopped: AtomicBool,
}

impl LightingControl {
    pub fn new(writer: Arc<dyn LightingWriter>) -> Self {
        Self {
            writer,
            session: Mutex::default(),
            stopped: AtomicBool::new(false),
        }
    }

    /// Call only for an explicit user action. Reads, and writes nothing.
    /// Returns the devices for the user to choose from.
    pub fn enable(&self) -> Result<(LightingPermit, LightingInventory), LightWriteError> {
        let mut active = self.session();
        let state = self
            .writer
            .state_for_write()
            .map_err(LightWriteError::NotSent)?;
        if !state.inventory.devices.iter().any(|d| d.is_present()) {
            return Err(LightWriteError::NotSent(BackendError::NoLightDevice));
        }
        let session = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
        *active = Some(session);
        Ok((LightingPermit { session }, state.inventory))
    }

    /// Waits for a running write, about two minutes behind a stuck one, so
    /// call it off the UI thread.
    pub fn disable(&self) -> LightingDisabled {
        *self.session() = None;
        LightingDisabled
    }

    /// A write that has not reached the tool yet is dropped, and so is every
    /// later one. A running tool is left to finish. Never blocks.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
    }

    /// Writes ordinary lights. `chosen` is the inventory the user chose from.
    pub fn apply(
        &self,
        permit: &LightingPermit,
        chosen: &LightingInventory,
        write: LightWrite,
    ) -> Result<LightsSent, LightWriteError> {
        self.write(permit, chosen, &write, |fresh| {
            rules::effects(fresh, &write)
        })
    }

    /// Writes the confirmed power-button lights. The device stores this.
    pub fn apply_power_button(
        &self,
        permit: &LightingPermit,
        chosen: &LightingInventory,
        write: LightWrite,
    ) -> Result<LightsSent, LightWriteError> {
        self.write(permit, chosen, &write, |fresh| {
            rules::power_button(fresh, &write)
        })
    }

    fn write(
        &self,
        permit: &LightingPermit,
        chosen: &LightingInventory,
        write: &LightWrite,
        build: impl FnOnce(&LightingInventory) -> Result<Steps, LightWriteError>,
    ) -> Result<LightsSent, LightWriteError> {
        let active = self.session();
        if *active != Some(permit.session) {
            return Err(LightWriteError::Off);
        }
        let state = self
            .writer
            .state_for_write()
            .map_err(LightWriteError::NotSent)?;
        rules::unchanged(chosen, &state.inventory, write)?;
        let command = LightCommand(build(&state.inventory)?);
        let stopped = || self.stopped.load(Ordering::SeqCst);
        if !self.writer.send(&command, &stopped).map_err(send_error)? {
            return Err(LightWriteError::Off);
        }
        Ok(LightsSent {
            dell_software_loaded: state.dell_software_loaded,
            skipped_power_buttons: write.skipped_power_buttons().to_vec(),
        })
    }

    fn session(&self) -> MutexGuard<'_, Option<u64>> {
        // The value stays valid if a holder panicked.
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Some errors prove that the tool never ran.
fn send_error(error: BackendError) -> LightWriteError {
    match error {
        BackendError::NotAdministrator
        | BackendError::Unavailable
        | BackendError::LightingUnavailable
        | BackendError::Busy => LightWriteError::NotSent(error),
        _ => LightWriteError::Failed(error),
    }
}
