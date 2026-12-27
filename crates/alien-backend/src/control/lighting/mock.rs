//! Test data: the mock accepts every checked write and changes nothing.

use super::{LightCommand, LightingState, LightingWriter};
use crate::{BackendError, MockBackend, ReadBackend};

impl LightingWriter for MockBackend {
    fn state_for_write(&self) -> Result<LightingState, BackendError> {
        Ok(LightingState {
            inventory: self.lighting_inventory()?,
            dell_software_loaded: false,
        })
    }

    fn send(&self, _command: &LightCommand) -> Result<(), BackendError> {
        Ok(())
    }
}
