//! Test data: the mock changes nothing and records what it was sent.

use std::sync::PoisonError;

use alien_core::{DetectedDevice, LightingInventory, Rgb};

use super::{LightCommand, LightingState, LightingWriter, Steps};
use crate::known_models;
use crate::{BackendError, MockBackend, MockScenario, ReadBackend};

impl LightingWriter for MockBackend {
    fn state_for_write(&self) -> Result<LightingState, BackendError> {
        Ok(LightingState {
            inventory: self.lighting_inventory()?,
            dell_software_loaded: false,
        })
    }

    fn send(
        &self,
        command: &LightCommand,
        stopped: &dyn Fn() -> bool,
    ) -> Result<bool, BackendError> {
        if stopped() {
            return Ok(false);
        }
        let sent = match &command.0 {
            Steps::Effects {
                actions, lights, ..
            } => SentLights {
                lights: lights.clone(),
                colour: actions.first().map(|action| action.colour),
            },
            Steps::PowerButton {
                plugged_in, lights, ..
            } => SentLights {
                lights: lights.clone(),
                colour: Some(*plugged_in),
            },
        };
        let writes = self.light_writes.lock();
        writes.unwrap_or_else(PoisonError::into_inner).push(sent);
        if self.light_sends_fail {
            return Err(BackendError::UnexpectedOutput("write not completed"));
        }
        Ok(true)
    }
}

/// One command the mock was asked to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentLights {
    /// Device number and light number.
    pub lights: Vec<(usize, u8)>,
    /// The first colour.
    pub colour: Option<Rgb>,
}

impl MockBackend {
    /// The mock with these lights in place of its own.
    pub fn with_lights(lights: LightingInventory) -> Self {
        let mock = Self::new(MockScenario::Normal);
        mock.replace_lights(lights);
        mock
    }

    /// Other lights from now on, as after a device came or went.
    pub fn replace_lights(&self, lights: LightingInventory) {
        let mut now = self.lights.lock().unwrap_or_else(PoisonError::into_inner);
        *now = Some(lights);
    }

    /// The lights of an m16 R1 whose registry names none of them, so that the
    /// names come from the app's list for the model.
    pub fn with_m16_r1_lights() -> Self {
        let mut lights = LightingInventory {
            devices: vec![DetectedDevice {
                index: 0,
                name: "Mock light controller".to_owned(),
                vendor_id: 0x187c,
                product_id: 0x0551,
                api_version: Some(4),
                lights: Vec::new(),
            }],
            zones: Vec::new(),
            keyboard_not_found: false,
            names_unchecked: false,
        };
        known_models::complete(Some("Alienware m16 R1"), &mut lights);
        Self::with_lights(lights)
    }

    /// The mock whose light commands fail.
    pub fn failing_light_sends() -> Self {
        let mut mock = Self::new(MockScenario::Normal);
        mock.light_sends_fail = true;
        mock
    }

    /// What was sent to the lights, oldest first.
    pub fn light_writes(&self) -> Vec<SentLights> {
        let writes = self.light_writes.lock();
        writes.unwrap_or_else(PoisonError::into_inner).clone()
    }
}
