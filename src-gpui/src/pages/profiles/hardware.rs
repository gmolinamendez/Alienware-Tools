//! What this computer offers, as far as the service has read it, to say why an
//! option cannot be used. Profiles stay editable whatever it says. The page
//! reads nothing itself.

use alien_backend::BackendError;
use alien_core::FanReading;

use crate::service::Service;

/// `None` in a reason field means there is nothing to say.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Hardware {
    pub fans: Option<&'static str>,
    pub lights: Option<&'static str>,
    /// Why a profile cannot keep Full Gaming on this computer.
    pub g_mode: Option<&'static str>,
    /// In the order saved curves count fans. Empty if they were not read.
    pub fan_names: Vec<String>,
}

impl Hardware {
    pub fn from_service(service: &Service) -> Self {
        let telemetry = service.telemetry();
        Self {
            fans: telemetry.error().map(|error| reason(error)),
            lights: service.lighting().error().map(|error| reason(error)),
            g_mode: telemetry
                .capabilities()
                .filter(|known| !known.g_mode)
                .map(|_| NO_G_MODE),
            fan_names: telemetry
                .snapshot()
                .map(|snapshot| snapshot.fans.iter().map(FanReading::name).collect())
                .unwrap_or_default(),
        }
    }
}

const NO_G_MODE: &str = "This computer does not report G-Mode.";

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
