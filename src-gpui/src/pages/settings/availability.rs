//! What the hardware probes say about each side of the machine, and why a row
//! is locked. Section 4.6 of the design.

use alien_backend::BackendError;
use alien_core::{Capabilities, LightingInventory};

use crate::service::Service;

/// Lighting that cannot be read safely is its own state, with no Retry.
const LIGHTING_UNSAFE: &str = "Lighting is unavailable. It cannot be read on this computer \
                               without risking a change to the lights.";
const CHECKING: &str = "Checking hardware…";
const NOT_RUNNING: &str = "Hardware tool not found.";
const UNREADABLE: &str = "Hardware could not be read.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FanSide {
    #[default]
    Probing,
    Ready,
    NoDevice,
    NotAdministrator,
    Unavailable,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightSide {
    #[default]
    Probing,
    Ready,
    NoDevice,
    Unsafe,
    Unavailable,
    Failed,
}

/// What a row depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Nothing,
    Fans,
    Lights,
    Administrator,
    /// A temperature limit or a memory profile that can be set.
    Overclocking,
    /// Kept locked whatever the hardware says, for the given reason.
    Locked(&'static str),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hardware {
    pub fans: FanSide,
    pub lights: LightSide,
    /// The computer has a temperature limit or a memory profile to set.
    pub overclocking: bool,
}

impl FanSide {
    pub fn from_probe(probe: Result<Capabilities, &BackendError>) -> Self {
        match probe {
            Ok(capabilities) if capabilities.fan_count == 0 => Self::NoDevice,
            Ok(_) => Self::Ready,
            Err(BackendError::NoFanDevice) => Self::NoDevice,
            Err(BackendError::NotAdministrator) => Self::NotAdministrator,
            Err(BackendError::Unavailable) => Self::Unavailable,
            Err(_) => Self::Failed,
        }
    }
}

impl LightSide {
    pub fn from_probe(probe: Result<&LightingInventory, &BackendError>) -> Self {
        match probe {
            Ok(inventory) if inventory.devices.is_empty() => Self::NoDevice,
            Ok(_) => Self::Ready,
            Err(BackendError::NoLightDevice) => Self::NoDevice,
            Err(BackendError::LightingUnavailable) => Self::Unsafe,
            Err(BackendError::Unavailable) => Self::Unavailable,
            Err(_) => Self::Failed,
        }
    }
}

impl Hardware {
    /// What the service has read so far. The page reads nothing itself.
    pub fn from_service(service: &Service) -> Self {
        let telemetry = service.telemetry();
        let lighting = service.lighting();
        let fans = match (telemetry.error(), telemetry.capabilities()) {
            (Some(error), _) => FanSide::from_probe(Err(&**error)),
            (None, Some(capabilities)) => FanSide::from_probe(Ok(capabilities)),
            (None, None) => FanSide::Probing,
        };
        let lights = match (lighting.error(), lighting.inventory()) {
            (Some(error), _) => LightSide::from_probe(Err(&**error)),
            (None, Some(inventory)) => LightSide::from_probe(Ok(inventory)),
            (None, None) => LightSide::Probing,
        };
        let overclocking = telemetry
            .capabilities()
            .is_some_and(|capabilities| capabilities.tcc || capabilities.xmp);
        Self {
            fans,
            lights,
            overclocking,
        }
    }

    /// The reason to show on a locked row, or `None` if it can be changed.
    pub fn lock_reason(self, need: Need) -> Option<&'static str> {
        match need {
            Need::Nothing => None,
            Need::Locked(reason) => Some(reason),
            Need::Fans => match self.fans {
                // Fan preferences can be edited without administrator rights.
                FanSide::Ready | FanSide::NotAdministrator => None,
                FanSide::Probing => Some(CHECKING),
                FanSide::NoDevice => Some("No supported fan hardware."),
                FanSide::Unavailable => Some(NOT_RUNNING),
                FanSide::Failed => Some(UNREADABLE),
            },
            Need::Administrator => match self.fans {
                FanSide::Ready | FanSide::NoDevice => None,
                FanSide::Probing => Some(CHECKING),
                FanSide::NotAdministrator => Some("Needs administrator rights."),
                FanSide::Unavailable => Some(NOT_RUNNING),
                FanSide::Failed => Some(UNREADABLE),
            },
            Need::Overclocking => match self.fans {
                FanSide::Ready if self.overclocking => None,
                FanSide::Ready => Some("This computer has neither of the two."),
                FanSide::NotAdministrator => Some("Needs administrator rights."),
                _ => self.lock_reason(Need::Fans),
            },
            Need::Lights => match self.lights {
                LightSide::Ready => None,
                LightSide::Probing => Some(CHECKING),
                LightSide::NoDevice => Some("No lights found."),
                LightSide::Unsafe => Some(LIGHTING_UNSAFE),
                LightSide::Unavailable => Some(NOT_RUNNING),
                LightSide::Failed => Some(UNREADABLE),
            },
        }
    }

    /// Whether a row with this need is locked by a read that can be tried again.
    pub fn read_failed(self, need: Need) -> bool {
        match need {
            Need::Fans | Need::Administrator | Need::Overclocking => self.fans == FanSide::Failed,
            Need::Lights => self.lights == LightSide::Failed,
            Need::Nothing | Need::Locked(_) => false,
        }
    }
}
