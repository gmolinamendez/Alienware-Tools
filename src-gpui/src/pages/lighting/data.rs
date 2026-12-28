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

#[derive(Debug, PartialEq, Eq)]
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
    /// What the page shows for the state of the service's lighting read.
    pub fn new(
        loading: bool,
        inventory: Option<&LightingInventory>,
        error: Option<&BackendError>,
    ) -> Self {
        let status = match error {
            _ if loading => Status::Loading,
            Some(BackendError::NoLightDevice) => Status::NoDevice,
            Some(BackendError::LightingUnavailable) => Status::Unsafe,
            Some(BackendError::Unavailable) => Status::Unavailable,
            Some(error) => Status::Failed(format!("Lights could not be read: {error}.").into()),
            None => match inventory {
                Some(inventory) if !inventory.devices.is_empty() => Status::Ready,
                Some(_) => Status::NoDevice,
                None => Status::Loading,
            },
        };
        // Not from `status`: a new read must not bring back lights that the
        // last one lost.
        let lost = matches!(
            error,
            Some(BackendError::NoLightDevice | BackendError::LightingUnavailable)
        ) || inventory.is_some_and(|inventory| inventory.devices.is_empty());
        Self {
            status,
            inventory: inventory.filter(|_| !lost).cloned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use alien_backend::{MockBackend, MockScenario, ReadBackend as _};

    use super::*;

    fn status(scenario: MockScenario) -> Status {
        match MockBackend::new(scenario).lighting_inventory() {
            Ok(inventory) => Lights::new(false, Some(&inventory), None).status,
            Err(error) => Lights::new(false, None, Some(&error)).status,
        }
    }

    #[test]
    fn each_read_result_has_its_own_state() {
        assert_eq!(Lights::new(true, None, None).status, Status::Loading);
        for (scenario, expected) in [
            (MockScenario::Normal, Status::Ready),
            (MockScenario::NotAdministrator, Status::Ready),
            (MockScenario::NoLightDevice, Status::NoDevice),
            (MockScenario::Unavailable, Status::Unavailable),
        ] {
            assert_eq!(status(scenario), expected);
        }
        let unsafe_read = Lights::new(false, None, Some(&BackendError::LightingUnavailable));
        assert_eq!(unsafe_read.status, Status::Unsafe);
    }

    #[test]
    fn a_failed_refresh_keeps_the_last_lights_but_a_lost_device_does_not()
    -> Result<(), BackendError> {
        let inventory = MockBackend::new(MockScenario::Normal).lighting_inventory()?;

        let failed = Lights::new(false, Some(&inventory), Some(&BackendError::Busy));
        assert!(matches!(failed.status, Status::Failed(_)));
        assert!(failed.inventory.is_some());

        let lost = Lights::new(false, Some(&inventory), Some(&BackendError::NoLightDevice));
        assert!(lost.inventory.is_none());

        let reading = Lights::new(true, Some(&inventory), Some(&BackendError::NoLightDevice));
        assert!(reading.inventory.is_none());
        Ok(())
    }
}
