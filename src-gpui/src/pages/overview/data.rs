//! What the page reads and keeps, without any drawing.

use std::collections::VecDeque;

use alien_backend::{BackendError, ReadBackend};
use alien_core::{
    Capabilities, FanReading, FanRole, LightingInventory, PowerMode, ThermalSnapshot,
};

use crate::components::power_mode::{PowerModeOption, sample_modes};

/// Samples kept per series for the history chart.
pub const HISTORY_SAMPLES: usize = 300;

/// Why a read gave nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NoDevice,
    NotAdministrator,
    Unavailable,
    /// Lighting cannot be read without risking a change to the lights.
    LightingUnsafe,
    Failed,
}

impl From<BackendError> for Problem {
    fn from(error: BackendError) -> Self {
        match error {
            BackendError::NoFanDevice | BackendError::NoLightDevice => Self::NoDevice,
            BackendError::NotAdministrator => Self::NotAdministrator,
            BackendError::Unavailable => Self::Unavailable,
            BackendError::LightingUnavailable => Self::LightingUnsafe,
            _ => Self::Failed,
        }
    }
}

pub struct Thermal {
    pub snapshot: ThermalSnapshot,
    pub capabilities: Capabilities,
}

pub struct Reading {
    pub thermal: Result<Thermal, Problem>,
    pub lighting: Result<LightingInventory, Problem>,
}

impl Reading {
    /// Blocks, so call it off the UI thread.
    pub fn take(backend: &dyn ReadBackend) -> Self {
        let thermal = backend.capabilities().and_then(|capabilities| {
            Ok(Thermal {
                snapshot: backend.thermal_snapshot()?,
                capabilities,
            })
        });
        Self {
            thermal: thermal.map_err(Problem::from),
            lighting: backend.lighting_inventory().map_err(Problem::from),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sensor {
    Cpu,
    Gpu,
    Board,
}

impl Sensor {
    pub const ALL: [Self; 3] = [Self::Cpu, Self::Gpu, Self::Board];

    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Board => "Board",
        }
    }

    /// The BIOS gives sensors free text names only.
    fn of(name: &str) -> Self {
        let name = name.to_ascii_uppercase();
        if name.contains("CPU") {
            Self::Cpu
        } else if name.contains("GPU") {
            Self::Gpu
        } else {
            Self::Board
        }
    }

    /// The first reading of this kind, in degrees Celsius.
    pub fn read(self, snapshot: &ThermalSnapshot) -> Option<f32> {
        snapshot
            .temperatures
            .iter()
            .filter(|reading| Self::of(&reading.name) == self)
            .find_map(|reading| reading.temperature)
            .map(|temperature| temperature.get())
    }
}

/// The cards to show and which one is current. "Max (G-Mode)" shows only where
/// G-Mode is supported, and the current mode is listed even if the sample list
/// lacks it.
pub fn listed_modes(g_mode: bool, current: Option<u8>) -> (Vec<PowerModeOption>, Option<usize>) {
    let mut modes = sample_modes();
    modes.retain(|mode| g_mode || mode.raw != PowerMode::G_MODE_RAW);
    let selected = current.map(|raw| {
        modes
            .iter()
            .position(|mode| mode.raw == raw)
            .unwrap_or_else(|| {
                modes.push(PowerModeOption::from_raw(raw));
                modes.len() - 1
            })
    });
    (modes, selected)
}

pub fn fan_name(fan: &FanReading) -> String {
    match fan.role {
        FanRole::Cpu => "CPU fan".to_owned(),
        FanRole::Gpu => "GPU fan".to_owned(),
        FanRole::Other => format!("Fan {}", fan.index + 1),
    }
}

/// "2400 RPM · 46 % of BIOS maximum", as far as the machine reported it.
pub fn fan_text(fan: &FanReading) -> String {
    match (fan.rpm, fan.percent_of_max()) {
        (Some(rpm), Some(percent)) => {
            format!("{} RPM · {percent} % of BIOS maximum", rpm.get())
        }
        (Some(rpm), None) => format!("{} RPM", rpm.get()),
        (None, _) => "--".to_owned(),
    }
}

/// One series, oldest first. A missed reading stays as a gap.
#[derive(Default)]
pub struct Series {
    samples: VecDeque<Option<f32>>,
    pub session_max: Option<f32>,
}

impl Series {
    fn push(&mut self, value: Option<f32>) {
        if self.samples.len() == HISTORY_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(value);
        self.session_max = match (self.session_max, value) {
            (Some(max), Some(value)) => Some(max.max(value)),
            (max, value) => max.or(value),
        };
    }

    pub fn samples(&self) -> impl Iterator<Item = Option<f32>> + '_ {
        self.samples.iter().copied()
    }

    pub fn known(&self) -> Vec<f32> {
        self.samples().flatten().collect()
    }
}

#[derive(Default)]
pub struct History {
    temperatures: [Series; Sensor::ALL.len()],
    /// Speed of the fastest fan, percent of its BIOS maximum.
    pub fans: Series,
}

impl History {
    pub fn record(&mut self, reading: &Reading) {
        let snapshot = reading.thermal.as_ref().ok().map(|read| &read.snapshot);
        for (sensor, series) in Sensor::ALL.iter().zip(&mut self.temperatures) {
            series.push(snapshot.and_then(|snapshot| sensor.read(snapshot)));
        }
        let fastest = snapshot.and_then(|snapshot| {
            let percents = snapshot.fans.iter().filter_map(FanReading::percent_of_max);
            percents.max().map(|percent| percent as f32)
        });
        self.fans.push(fastest);
    }

    pub fn temperature(&self, sensor: Sensor) -> &Series {
        &self.temperatures[sensor as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alien_backend::{MockBackend, MockScenario};

    fn read(scenario: MockScenario) -> Reading {
        Reading::take(&MockBackend::new(scenario))
    }

    #[test]
    fn each_scenario_becomes_the_matching_problem() {
        use MockScenario as S;
        let problems = |scenario| {
            let reading = read(scenario);
            (reading.thermal.err(), reading.lighting.err())
        };
        assert_eq!(problems(S::Normal), (None, None));
        assert_eq!(problems(S::NoFanDevice), (Some(Problem::NoDevice), None));
        assert_eq!(problems(S::NoLightDevice), (None, Some(Problem::NoDevice)));
        assert_eq!(
            problems(S::NotAdministrator),
            (Some(Problem::NotAdministrator), None)
        );
        assert_eq!(
            problems(S::Unavailable),
            (Some(Problem::Unavailable), Some(Problem::Unavailable))
        );
    }

    #[test]
    fn a_failed_read_leaves_a_gap_and_keeps_the_session_maximum() {
        let mut history = History::default();
        history.record(&read(MockScenario::Normal));
        let max = history.temperature(Sensor::Cpu).session_max;
        history.record(&read(MockScenario::Unavailable));

        let cpu = history.temperature(Sensor::Cpu);
        assert!(max.is_some());
        assert_eq!(cpu.session_max, max);
        assert_eq!(cpu.samples().last(), Some(None));
        assert_eq!(cpu.known().len(), 1);
    }

    #[test]
    fn g_mode_card_needs_support() {
        let has_g_mode = |supported| {
            let (modes, _) = listed_modes(supported, None);
            modes.iter().any(|mode| mode.raw == PowerMode::G_MODE_RAW)
        };
        assert!(has_g_mode(true));
        assert!(!has_g_mode(false));
    }

    #[test]
    fn a_current_mode_outside_the_sample_list_gets_its_own_card() {
        let (modes, selected) = listed_modes(true, Some(165));
        assert_eq!(selected.map(|index| modes[index].raw), Some(165));
    }

    #[test]
    fn history_is_bounded() {
        let mut series = Series::default();
        for value in 0..=HISTORY_SAMPLES {
            series.push(Some(value as f32));
        }
        assert_eq!(series.known().len(), HISTORY_SAMPLES);
        assert_eq!(series.known().first(), Some(&1.));
    }
}
