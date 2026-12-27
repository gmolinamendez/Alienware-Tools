use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use alien_core::{
    Capabilities, Celsius, CpuBoost, DetectedDevice, DetectedLight, DetectedZone, FanReading,
    FanRole, LightingInventory, PowerMode, Rpm, TccReading, TemperatureReading, ThermalSnapshot,
};

use crate::control::{
    Action, Command, PlanAction, PlanBoost, PlanWrite, Supply, ThermalWriter, Written,
};
use crate::{BackendError, ReadBackend};

/// Power modes by index, with index 0 as manual mode.
const POWER_MODES: [(u8, &str); 4] = [
    (PowerMode::MANUAL_RAW, "Manual"),
    (0xa0, "Level 160"),
    (0xa1, "Level 161"),
    (0xa3, "Level 163"),
];
/// Where turning G-mode off leads.
const G_MODE_RETURN_INDEX: u8 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MockScenario {
    #[default]
    Normal,
    NoFanDevice,
    NoLightDevice,
    NotAdministrator,
    Unavailable,
}

/// Fixed data for development and tests, which writes change in memory only.
/// Touches nothing on the machine.
#[derive(Debug, Default)]
pub struct MockBackend {
    scenario: MockScenario,
    state: Mutex<MockState>,
}

#[derive(Debug)]
struct MockState {
    power_mode: u8,
    boosts: [u32; 2],
    tcc: u8,
    xmp_profile: u8,
    cpu_boost: CpuBoost,
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            power_mode: 0xa0,
            boosts: [0; 2],
            tcc: 100,
            xmp_profile: 0,
            cpu_boost: CpuBoost {
                plugged_in: 2,
                on_battery: 2,
            },
        }
    }
}

impl MockBackend {
    pub fn new(scenario: MockScenario) -> Self {
        Self {
            scenario,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, MockState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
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
        let state = self.state();
        let [cpu_boost, gpu_boost] = state.boosts;
        Ok(ThermalSnapshot {
            fans: vec![
                fan(0, FanRole::Cpu, 2400, 5200, cpu_boost),
                fan(1, FanRole::Gpu, 2100, 5000, gpu_boost),
            ],
            temperatures: vec![
                temperature("CPU Internal Thermistor", 54.0),
                temperature("GPU Internal Thermistor", 49.0),
            ],
            power_mode: Some(power_mode(state.power_mode)),
            g_mode: Some(state.power_mode == PowerMode::G_MODE_RAW),
            tcc: Some(TccReading {
                current: state.tcc,
                max: 100,
            }),
            xmp_profile: Some(state.xmp_profile),
        })
    }

    fn cpu_boost(&self) -> Result<CpuBoost, BackendError> {
        match self.scenario {
            MockScenario::Unavailable => Err(BackendError::Unavailable),
            _ => Ok(self.state().cpu_boost),
        }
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

impl ThermalWriter for MockBackend {
    fn write(&self, command: &Command) -> Result<Written, BackendError> {
        self.check_thermal()?;
        let mut announced = None;
        let mut state = self.state();
        match &command.0 {
            Action::Manual => state.power_mode = PowerMode::MANUAL_RAW,
            Action::Power(index) => {
                if let Some(&(raw, _)) = POWER_MODES.get(*index) {
                    state.power_mode = raw;
                    announced = Some(raw);
                }
            }
            Action::GMode(true) => state.power_mode = PowerMode::G_MODE_RAW,
            Action::GMode(false) => {
                let (raw, _) = POWER_MODES[usize::from(G_MODE_RETURN_INDEX)];
                state.power_mode = raw;
            }
            Action::FanBoost(boosts) => {
                for (fan, &boost) in state.boosts.iter_mut().zip(boosts) {
                    *fan = u32::from(boost);
                }
            }
            Action::Tcc(celsius) => state.tcc = *celsius,
            Action::Xmp(profile) => state.xmp_profile = profile.get(),
        }
        drop(state);
        Ok(Written {
            sent: Ok(announced),
            after: self.thermal_snapshot(),
        })
    }

    fn plan_boost(&self, _plan: Option<&str>) -> Result<PlanBoost, BackendError> {
        Ok(PlanBoost {
            plan: "mock".to_owned(),
            boost: self.cpu_boost()?,
        })
    }

    fn write_plan(&self, write: &PlanWrite) -> Result<(), BackendError> {
        if let PlanAction::Set { supply, code, .. } = write.0 {
            let boost = &mut self.state().cpu_boost;
            match supply {
                Supply::PluggedIn => boost.plugged_in = code,
                Supply::Battery => boost.on_battery = code,
            }
        }
        Ok(())
    }

    fn settled_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.thermal_snapshot()
    }

    fn loop_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.thermal_snapshot()
    }

    fn max_read_time(&self) -> Duration {
        Duration::ZERO
    }

    fn g_mode_return_index(&self) -> u8 {
        G_MODE_RETURN_INDEX
    }
}

fn power_mode(raw: u8) -> PowerMode {
    let known = POWER_MODES.iter().find(|&&(code, _)| code == raw);
    PowerMode {
        name: known.map_or("G-Mode", |&(_, name)| name).to_owned(),
        raw,
    }
}

fn fan(index: usize, role: FanRole, rpm: u32, max_rpm: u32, boost: u32) -> FanReading {
    FanReading {
        index,
        role,
        rpm: Some(Rpm::new(rpm)),
        max_rpm: Some(Rpm::new(max_rpm)),
        boost: Some(boost),
        raw_boost: Some(boost),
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
