use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use alien_core::{
    Capabilities, Celsius, CpuBoost, DetectedDevice, DetectedLight, DetectedZone, FanReading,
    FanRole, LightingInventory, Machine, PowerMode, Rpm, TccReading, TemperatureReading,
    ThermalSnapshot,
};

use crate::control::SentLights;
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
/// The same as measured on an Alienware m16 R1.
const M16_R1_MODES: [(u8, &str); 6] = [
    (PowerMode::MANUAL_RAW, "Manual"),
    (0xa0, "Level 160"),
    (0xa1, "Level 161"),
    (0xa2, "Level 162"),
    (0xa3, "Level 163"),
    (0xa4, "Level 164"),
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
    /// The owner's PC as the old app shows it: four fans, two of them at 0
    /// RPM, and eleven sensors under the user's names.
    FourFans,
}

/// Fixed data for development and tests, which writes change in memory only.
/// Touches nothing on the machine.
#[derive(Debug, Default)]
pub struct MockBackend {
    scenario: MockScenario,
    state: Mutex<MockState>,
    /// `None` unless a test names one, so that a mock run never touches the
    /// power modes saved for the real computer.
    machine: Option<Machine>,
    /// Power modes by index, if not [`POWER_MODES`].
    modes: Option<&'static [(u8, &'static str)]>,
    /// Lights other than the usual ones, for a test.
    pub(crate) lights: Mutex<Option<LightingInventory>>,
    /// What was sent to the lights, oldest first.
    pub(crate) light_writes: Mutex<Vec<SentLights>>,
    pub(crate) light_sends_fail: bool,
}

#[derive(Debug)]
struct MockState {
    power_mode: u8,
    boosts: [u32; 4],
    tcc: u8,
    xmp_profile: u8,
    cpu_boost: CpuBoost,
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            power_mode: 0xa0,
            boosts: [0; 4],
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
            machine: None,
            modes: None,
            lights: Mutex::default(),
            light_writes: Mutex::default(),
            light_sends_fail: false,
        }
    }

    /// The owner's PC as measured: model, BIOS, four fans and six power
    /// states. For tests of a first start there.
    pub fn like_the_m16_r1() -> Self {
        let machine = Machine {
            model: "Alienware m16 R1".to_owned(),
            bios: "1.37.0".to_owned(),
        };
        Self {
            modes: Some(&M16_R1_MODES),
            machine: Some(machine),
            ..Self::new(MockScenario::FourFans)
        }
    }

    fn modes(&self) -> &'static [(u8, &'static str)] {
        self.modes.unwrap_or(&POWER_MODES)
    }

    fn power_mode(&self, raw: u8) -> PowerMode {
        let known = self.modes().iter().find(|&&(code, _)| code == raw);
        PowerMode {
            name: known.map_or("G-Mode", |&(_, name)| name).to_owned(),
            raw,
        }
    }

    /// For tests of what is kept from one run to the next.
    pub fn on_machine(machine: Machine) -> Self {
        Self {
            machine: Some(machine),
            ..Self::default()
        }
    }

    fn state(&self) -> MutexGuard<'_, MockState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn check_thermal(&self) -> Result<(), BackendError> {
        match self.scenario {
            MockScenario::Normal | MockScenario::NoLightDevice | MockScenario::FourFans => Ok(()),
            MockScenario::NoFanDevice => Err(BackendError::NoFanDevice),
            MockScenario::NotAdministrator => Err(BackendError::NotAdministrator),
            MockScenario::Unavailable => Err(BackendError::Unavailable),
        }
    }
}

impl ReadBackend for MockBackend {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        self.check_thermal()?;
        let (fan_count, sensor_count) = match self.scenario {
            MockScenario::FourFans => (4, 11),
            _ => (2, 2),
        };
        Ok(Capabilities {
            fan_count,
            sensor_count,
            power_state_count: self.modes().len(),
            g_mode: true,
            tcc: true,
            xmp: true,
            lights: false,
        })
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.check_thermal()?;
        let state = self.state();
        let (fans, temperatures) = match self.scenario {
            MockScenario::FourFans => (four_fans(state.boosts), eleven_sensors()),
            _ => (two_fans(state.boosts), two_sensors()),
        };
        Ok(ThermalSnapshot {
            fans,
            temperatures,
            power_mode: Some(self.power_mode(state.power_mode)),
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
        let lights = self.lights.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(lights) = lights.as_ref() {
            return Ok(lights.clone());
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
            keyboard_not_found: false,
            names_unchecked: false,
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
                if let Some(&(raw, _)) = self.modes().get(*index) {
                    state.power_mode = raw;
                    announced = Some(raw);
                }
            }
            Action::GMode(true) => state.power_mode = PowerMode::G_MODE_RAW,
            Action::GMode(false) => {
                let (raw, _) = self.modes()[usize::from(G_MODE_RETURN_INDEX)];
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

    fn machine(&self) -> Option<Machine> {
        self.machine.clone()
    }

    fn g_mode_return_index(&self) -> u8 {
        G_MODE_RETURN_INDEX
    }
}

fn two_fans([cpu, gpu, ..]: [u32; 4]) -> Vec<FanReading> {
    vec![
        fan(0, FanRole::Cpu, 2400, 5200, cpu),
        fan(1, FanRole::Gpu, 2100, 5000, gpu),
    ]
}

/// The second and fourth fan read 0 RPM whatever their boost: why they do on
/// the real PC is not known.
fn four_fans([first, second, third, fourth]: [u32; 4]) -> Vec<FanReading> {
    vec![
        fan(0, FanRole::Cpu, 2249, 5200, first),
        fan(1, FanRole::Cpu, 0, 5200, second),
        fan(2, FanRole::Gpu, 2134, 5000, third),
        fan(3, FanRole::Gpu, 0, 5000, fourth),
    ]
}

fn two_sensors() -> Vec<TemperatureReading> {
    vec![
        temperature("CPU Internal Thermistor", 54.0),
        temperature("GPU Internal Thermistor", 49.0),
    ]
}

/// The last sensor reads 0, which counts as unread.
fn eleven_sensors() -> Vec<TemperatureReading> {
    let esif = [55.0, 52.0, 47.0, 45.0, 44.0, 41.0, 39.0, 36.0, 0.0];
    let named = [
        temperature("I9 13900HX", 54.0),
        temperature("RTX 4090", 49.0),
    ];
    let numbered = esif
        .iter()
        .enumerate()
        .map(|(number, &degrees)| temperature(&format!("ESIF sensor {number}"), degrees));
    named.into_iter().chain(numbered).collect()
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
    fn four_fan_scenario_matches_the_owners_pc() -> Result<(), BackendError> {
        let backend = MockBackend::new(MockScenario::FourFans);
        let capabilities = backend.capabilities()?;
        let snapshot = backend.thermal_snapshot()?;

        assert_eq!(snapshot.fans.len(), capabilities.fan_count);
        assert_eq!(snapshot.temperatures.len(), capabilities.sensor_count);
        let fans: Vec<_> = snapshot
            .fans
            .iter()
            .map(|fan| (fan.name(), fan.rpm.map(Rpm::get)))
            .collect();
        assert_eq!(
            fans,
            [
                ("CPU fan 1".to_owned(), Some(2249)),
                ("CPU fan 2".to_owned(), Some(0)),
                ("GPU fan 3".to_owned(), Some(2134)),
                ("GPU fan 4".to_owned(), Some(0)),
            ]
        );
        let names = alien_core::featured_sensors(&snapshot.temperatures)
            .map(|place| place.map(|place| snapshot.temperatures[place.index].name.as_str()));
        assert_eq!(
            names,
            [Some("I9 13900HX"), Some("RTX 4090"), Some("ESIF sensor 0")]
        );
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
