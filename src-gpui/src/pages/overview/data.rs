//! What the page reads and keeps, without any drawing.

use std::collections::VecDeque;

use alien_backend::{BackendError, ReadBackend};
use alien_core::{
    Capabilities, FanReading, LightingInventory, PowerMode, Rpm, TemperatureReading,
    ThermalSnapshot, featured_sensors,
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

/// Temperature tiles and chart series, one per featured sensor.
pub const SENSOR_SLOTS: usize = 3;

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

/// "2400 RPM · 46 % of BIOS maximum", as far as the machine reported it. 0 is a
/// real reading, so it is never "--".
pub fn fan_text(fan: &FanReading) -> String {
    match (fan.rpm.map(Rpm::get), fan.percent_of_max()) {
        (Some(0), _) => "0 RPM · Not spinning".to_owned(),
        (Some(rpm), Some(percent)) => format!("{rpm} RPM · {percent} % of BIOS maximum"),
        (Some(rpm), None) => format!("{rpm} RPM"),
        (None, _) => "--".to_owned(),
    }
}

/// The line under the fan tile. More than two fans do not fit as a list; the
/// cooling card names each one.
pub fn fan_summary(fans: &[FanReading]) -> String {
    let speed = |fan: &FanReading| fan.rpm.map(Rpm::get);
    if fans.is_empty() {
        "No reading".to_owned()
    } else if fans.len() > 2 {
        let stopped = fans.iter().filter(|fan| speed(fan) == Some(0)).count();
        match stopped {
            0 => format!("{} fans", fans.len()),
            _ => format!("{} fans · {stopped} not spinning", fans.len()),
        }
    } else {
        let list: Vec<String> = fans
            .iter()
            .map(|fan| {
                let rpm = speed(fan).map_or_else(|| "--".to_owned(), |rpm| rpm.to_string());
                format!("{} {rpm}", fan.name())
            })
            .collect();
        list.join(" · ")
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

/// The history of one featured place, under the name of the sensor in it.
#[derive(Default)]
pub struct Slot {
    /// `None` until a sensor was read into this place.
    name: Option<String>,
    pub series: Series,
}

impl Slot {
    pub fn name(&self) -> &str {
        self.name.as_deref().unwrap_or("Temperature")
    }

    /// Starts a new series if another sensor takes the place, so that no
    /// reading ever shows under another sensor's name.
    fn record(&mut self, sensor: Option<&TemperatureReading>) {
        if let Some(sensor) = sensor
            && self.name.as_deref() != Some(sensor.name.as_str())
        {
            self.name = Some(sensor.name.clone());
            self.series = Series::default();
        }
        self.series
            .push(sensor.and_then(TemperatureReading::degrees));
    }
}

#[derive(Default)]
pub struct History {
    pub slots: [Slot; SENSOR_SLOTS],
    /// Speed of the fastest fan, percent of its BIOS maximum.
    pub fans: Series,
}

impl History {
    pub fn record(&mut self, reading: &Reading) {
        let snapshot = reading.thermal.as_ref().ok().map(|read| &read.snapshot);
        let sensors = snapshot.map_or(&[][..], |snapshot| &snapshot.temperatures);
        for (slot, position) in self.slots.iter_mut().zip(featured_sensors(sensors)) {
            slot.record(position.and_then(|position| sensors.get(position)));
        }
        let fastest = snapshot.and_then(|snapshot| {
            let percents = snapshot.fans.iter().filter_map(FanReading::percent_of_max);
            percents.max().map(|percent| percent as f32)
        });
        self.fans.push(fastest);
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
        let max = history.slots[0].series.session_max;
        history.record(&read(MockScenario::Unavailable));

        let cpu = &history.slots[0].series;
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
    fn each_tile_carries_its_sensors_own_name() {
        let mut history = History::default();
        history.record(&read(MockScenario::FourFans));
        let names = history.slots.each_ref().map(Slot::name);
        assert_eq!(names, ["I9 13900HX", "RTX 4090", "ESIF sensor 0"]);
    }

    #[test]
    fn another_sensor_in_a_place_starts_a_new_series() {
        let mut history = History::default();
        history.record(&read(MockScenario::Normal));
        history.record(&read(MockScenario::FourFans));
        assert_eq!(history.slots[0].series.known().len(), 1);
    }

    #[test]
    fn a_fan_at_0_rpm_reads_as_not_spinning() {
        let Ok(thermal) = read(MockScenario::FourFans).thermal else {
            unreachable!("the mock has fans");
        };
        let fans = thermal.snapshot.fans;
        assert_eq!(fan_text(&fans[1]), "0 RPM · Not spinning");
        assert_eq!(fan_summary(&fans), "4 fans · 2 not spinning");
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
