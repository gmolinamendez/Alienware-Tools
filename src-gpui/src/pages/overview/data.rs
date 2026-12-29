//! What the page reads and keeps, without any drawing.

use std::collections::VecDeque;

use alien_backend::BackendError;
use alien_core::{
    Capabilities, FanReading, LightingInventory, Rpm, SensorKind, TemperatureReading,
    ThermalSnapshot, featured_sensors,
};

use crate::service::{Lighting, Telemetry};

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

impl From<&BackendError> for Problem {
    fn from(error: &BackendError) -> Self {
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
    /// `None` if the machine has not told yet, though it can be read.
    pub capabilities: Option<Capabilities>,
}

/// The last good reading, or why there has never been one.
pub fn thermal(telemetry: &Telemetry) -> Option<Result<Thermal, Problem>> {
    match telemetry.snapshot() {
        Some(snapshot) => Some(Ok(Thermal {
            snapshot: snapshot.clone(),
            capabilities: telemetry.capabilities(),
        })),
        None => telemetry.error().map(|error| Err(Problem::from(&**error))),
    }
}

/// A failed read of the lights is shown, even after an earlier one worked.
pub fn lighting(lighting: &Lighting) -> Option<Result<LightingInventory, Problem>> {
    match (lighting.error(), lighting.inventory()) {
        (Some(error), _) => Some(Err(Problem::from(&**error))),
        (None, inventory) => inventory.cloned().map(Ok),
    }
}

/// Temperature tiles and chart series, one per featured sensor.
pub const SENSOR_SLOTS: usize = 3;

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
    kind: Option<SensorKind>,
    pub series: Series,
}

impl Slot {
    /// Whether a value was ever read here, however long ago.
    pub fn has_reading(&self) -> bool {
        self.series.session_max.is_some()
    }

    pub fn name(&self) -> &str {
        self.name.as_deref().unwrap_or("Temperature")
    }

    /// "CPU" or "GPU" for a sensor recognised as that, whatever the machine
    /// calls it; otherwise its own name.
    pub fn label(&self) -> &str {
        match self.kind {
            Some(SensorKind::Processor) => "CPU",
            Some(SensorKind::Graphics) => "GPU",
            Some(SensorKind::Other) | None => self.name(),
        }
    }

    /// Starts a new series if another sensor takes the place, so that no
    /// reading ever shows under another sensor's name.
    fn record(&mut self, sensor: Option<&TemperatureReading>, kind: Option<SensorKind>) {
        if let Some(sensor) = sensor
            && self.name.as_deref() != Some(sensor.name.as_str())
        {
            self.name = Some(sensor.name.clone());
            self.kind = kind;
            self.series = Series::default();
        }
        self.series
            .push(sensor.and_then(TemperatureReading::shown_degrees));
    }
}

#[derive(Default)]
pub struct History {
    pub slots: [Slot; SENSOR_SLOTS],
    /// Speed of the fastest fan, percent of the listed maximum.
    pub fans: Series,
}

impl History {
    /// One sample. `None`, a failed read, leaves a gap.
    pub fn record(&mut self, snapshot: Option<&ThermalSnapshot>) {
        let sensors = snapshot.map_or(&[][..], |snapshot| &snapshot.temperatures);
        for (slot, position) in self.slots.iter_mut().zip(featured_sensors(sensors)) {
            let sensor = position.and_then(|place| sensors.get(place.index));
            slot.record(sensor, position.map(|place| place.kind));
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
    use alien_backend::{MockBackend, MockScenario, ReadBackend};

    fn read(scenario: MockScenario) -> Option<ThermalSnapshot> {
        MockBackend::new(scenario).thermal_snapshot().ok()
    }

    #[test]
    fn a_nonsense_value_is_never_drawn_nor_picked_as_a_tile() {
        let mut snapshot = read(MockScenario::FourFans).unwrap_or_else(|| unreachable!());
        snapshot.temperatures[0].temperature = alien_core::Celsius::new(130.).ok();
        let mut history = History::default();
        history.record(Some(&snapshot));

        let nonsense = snapshot.temperatures[0].name.as_str();
        assert!(history.slots.iter().all(|slot| slot.name() != nonsense));
        let drawn = history.slots.iter().flat_map(|slot| slot.series.known());
        assert!(drawn.into_iter().all(|degrees| degrees <= 125.));
    }

    #[test]
    fn a_failed_read_leaves_a_gap_and_keeps_the_session_maximum() {
        let mut history = History::default();
        history.record(read(MockScenario::Normal).as_ref());
        let max = history.slots[0].series.session_max;
        history.record(read(MockScenario::Unavailable).as_ref());

        let cpu = &history.slots[0].series;
        assert!(max.is_some());
        assert_eq!(cpu.session_max, max);
        assert_eq!(cpu.samples().last(), Some(None));
        assert_eq!(cpu.known().len(), 1);
    }

    #[test]
    fn a_recognised_sensor_is_called_cpu_or_gpu_and_keeps_its_own_name() {
        let mut history = History::default();
        history.record(read(MockScenario::FourFans).as_ref());
        let names = history.slots.each_ref().map(Slot::name);
        let labels = history.slots.each_ref().map(Slot::label);
        assert_eq!(names, ["I9 13900HX", "RTX 4090", "ESIF sensor 0"]);
        assert_eq!(labels, ["CPU", "GPU", "ESIF sensor 0"]);
    }

    #[test]
    fn another_sensor_in_a_place_starts_a_new_series() {
        let mut history = History::default();
        history.record(read(MockScenario::Normal).as_ref());
        history.record(read(MockScenario::FourFans).as_ref());
        assert_eq!(history.slots[0].series.known().len(), 1);
    }

    #[test]
    fn a_fan_at_0_rpm_reads_as_not_spinning() {
        let Some(snapshot) = read(MockScenario::FourFans) else {
            unreachable!("the mock has fans");
        };
        let fans = snapshot.fans;
        assert_eq!(fans[1].speed_text(), "0 RPM · Not spinning");
        assert_eq!(fan_summary(&fans), "4 fans · 2 not spinning");
    }

    #[test]
    fn a_sensor_that_stops_answering_still_counts_as_read() {
        let mut history = History::default();
        history.record(read(MockScenario::Normal).as_ref());
        for _ in 0..HISTORY_SAMPLES {
            history.record(None);
        }

        let slot = &history.slots[0];
        assert!(slot.series.known().is_empty() && slot.has_reading());
        assert!(!history.slots[2].has_reading());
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
