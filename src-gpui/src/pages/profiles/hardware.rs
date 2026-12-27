//! What this computer offers, to say why an option cannot be used. Profiles
//! stay editable whatever it says.

use alien_backend::{BackendError, ReadBackend};
use alien_core::FanReading;

/// `None` in a field means the options can be used.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Hardware {
    pub fans: Option<&'static str>,
    pub lights: Option<&'static str>,
    /// In the order saved curves count fans. Empty if they cannot be read.
    pub fan_names: Vec<String>,
}

/// Blocks, so call it off the UI thread.
pub fn probe(backend: &dyn ReadBackend) -> Hardware {
    Hardware {
        fans: backend.capabilities().err().map(|error| reason(&error)),
        lights: backend
            .lighting_inventory()
            .err()
            .map(|error| reason(&error)),
        fan_names: backend
            .thermal_snapshot()
            .map(|snapshot| snapshot.fans.iter().map(FanReading::name).collect())
            .unwrap_or_default(),
    }
}

fn reason(error: &BackendError) -> &'static str {
    match error {
        BackendError::NoFanDevice => "No supported fan hardware.",
        BackendError::NoLightDevice => "No lights found.",
        BackendError::NotAdministrator => "Fan data needs administrator.",
        BackendError::Unavailable => "Hardware tool not found.",
        BackendError::LightingUnavailable => {
            "Lighting is unavailable. It cannot be read on this computer without risking a change \
             to the lights."
        }
        _ => "The hardware could not be read.",
    }
}
