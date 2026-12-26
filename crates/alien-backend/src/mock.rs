use alien_core::{
    Capabilities, Celsius, DetectedDevice, DetectedLight, DetectedZone, FanReading, FanRole,
    LightingInventory, PowerMode, Rpm, TccReading, TemperatureReading, ThermalSnapshot,
};

use crate::{BackendError, ReadBackend};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MockScenario {
    #[default]
    Normal,
    NoFanDevice,
    NoLightDevice,
    NotAdministrator,
    Unavailable,
}

/// Fixed data for development and tests. Touches nothing on the machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct MockBackend {
    scenario: MockScenario,
}

impl MockBackend {
    pub fn new(scenario: MockScenario) -> Self {
        Self { scenario }
    }

    fn check_thermal(&self) -> Result<(), BackendError> {
        match self.scenario {
            MockScenario::Normal | MockScenario::NoLightDevice => Ok(()),
            MockScenario::NoFanDevice => Err(BackendError::NoFanDevice),
            MockScenario::NotAdministrator => Err(BackendError::NotAdministrator),
            MockScenario::Unavailable => Err(BackendError::Unavailable),
        }
    }
}

impl ReadBackend for MockBackend {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        self.check_thermal()?;
        Ok(Capabilities {
            fan_count: 2,
            sensor_count: 2,
            power_state_count: 4,
            g_mode: true,
            tcc: true,
            xmp: true,
            lights: false,
        })
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.check_thermal()?;
        Ok(ThermalSnapshot {
            fans: vec![
                fan(0, FanRole::Cpu, 2400, 5200),
                fan(1, FanRole::Gpu, 2100, 5000),
            ],
            temperatures: vec![
                temperature("CPU Internal Thermistor", 54.0),
                temperature("GPU Internal Thermistor", 49.0),
            ],
            power_mode: Some(PowerMode {
                name: "Level 160".to_owned(),
                raw: 0xa0,
            }),
            g_mode: Some(false),
            tcc: Some(TccReading {
                current: 100,
                max: 100,
            }),
            xmp_profile: Some(0),
        })
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        match self.scenario {
            MockScenario::NoLightDevice => return Err(BackendError::NoLightDevice),
            MockScenario::Unavailable => return Err(BackendError::Unavailable),
            _ => {}
        }
        Ok(LightingInventory {
            devices: vec![DetectedDevice {
                index: 0,
                name: "Mock chassis lights".to_owned(),
                vendor_id: 0x187c,
                product_id: 0x0550,
                api_version: Some(4),
                lights: vec![light(0, "Rear ring", false), light(1, "Power button", true)],
            }],
            zones: vec![DetectedZone {
                id: 1,
                name: "Chassis".to_owned(),
                light_count: 1,
            }],
        })
    }
}

fn fan(index: usize, role: FanRole, rpm: u32, max_rpm: u32) -> FanReading {
    FanReading {
        index,
        role,
        rpm: Some(Rpm::new(rpm)),
        max_rpm: Some(Rpm::new(max_rpm)),
        boost: Some(0),
        raw_boost: Some(0),
    }
}

fn temperature(name: &str, degrees: f32) -> TemperatureReading {
    TemperatureReading {
        name: name.to_owned(),
        temperature: Celsius::new(degrees).ok(),
    }
}

fn light(id: u8, name: &str, power_button: bool) -> DetectedLight {
    DetectedLight {
        id,
        name: name.to_owned(),
        power_button,
        indicator: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_the_normal_deterministic_state() -> Result<(), BackendError> {
        let backend = MockBackend::default();

        assert_eq!(backend.thermal_snapshot()?, backend.thermal_snapshot()?);
        assert!(!backend.lighting_inventory()?.devices.is_empty());
        Ok(())
    }

    #[test]
    fn each_scenario_fails_only_the_side_it_names() {
        use MockScenario as S;
        let outcome = |scenario| {
            let backend = MockBackend::new(scenario);
            (
                backend.thermal_snapshot().is_ok(),
                backend.lighting_inventory().is_ok(),
            )
        };

        assert_eq!(outcome(S::NoFanDevice), (false, true));
        assert_eq!(outcome(S::NotAdministrator), (false, true));
        assert_eq!(outcome(S::NoLightDevice), (true, false));
        assert_eq!(outcome(S::Unavailable), (false, false));
    }
}
