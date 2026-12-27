//! What the last read of the lights said.

use alien_backend::BackendError;
use alien_core::LightingInventory;
use gpui_kit::SharedString;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready,
    NoDevice,
    /// Reading could change the lights, so the page does not retry by itself.
    /// Refresh still reads again.
    Unsafe,
    Unavailable,
    Failed(SharedString),
}

#[derive(Debug)]
pub struct Lights {
    pub status: Status,
    /// The last inventory read. A failed refresh keeps it on screen.
    pub inventory: Option<LightingInventory>,
}

impl Default for Lights {
    fn default() -> Self {
        Self {
            status: Status::Loading,
            inventory: None,
        }
    }
}

impl Lights {
    pub fn accept(&mut self, read: Result<LightingInventory, BackendError>) {
        self.status = match read {
            Ok(inventory) if inventory.devices.is_empty() => Status::NoDevice,
            Ok(inventory) => {
                self.inventory = Some(inventory);
                Status::Ready
            }
            Err(BackendError::NoLightDevice) => Status::NoDevice,
            Err(BackendError::LightingUnavailable) => Status::Unsafe,
            Err(BackendError::Unavailable) => Status::Unavailable,
            Err(error) => Status::Failed(format!("Lights could not be read: {error}.").into()),
        };
        if matches!(self.status, Status::NoDevice | Status::Unsafe) {
            self.inventory = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use alien_backend::{MockBackend, MockScenario, ReadBackend as _};

    use super::*;

    fn read(scenario: MockScenario) -> Result<LightingInventory, BackendError> {
        MockBackend::new(scenario).lighting_inventory()
    }

    #[test]
    fn each_read_result_has_its_own_state() {
        let mut lights = Lights::default();
        assert_eq!(lights.status, Status::Loading);
        for (read, status) in [
            (read(MockScenario::Normal), Status::Ready),
            (read(MockScenario::NotAdministrator), Status::Ready),
            (read(MockScenario::NoLightDevice), Status::NoDevice),
            (read(MockScenario::Unavailable), Status::Unavailable),
            (Err(BackendError::LightingUnavailable), Status::Unsafe),
        ] {
            lights.accept(read);
            assert_eq!(lights.status, status);
        }
    }

    #[test]
    fn a_failed_refresh_keeps_the_last_lights_but_a_lost_device_does_not() {
        let mut lights = Lights::default();
        lights.accept(read(MockScenario::Normal));

        lights.accept(Err(BackendError::Busy));
        assert!(matches!(lights.status, Status::Failed(_)));
        assert!(lights.inventory.is_some());

        lights.accept(read(MockScenario::NoLightDevice));
        assert!(lights.inventory.is_none());
    }
}
