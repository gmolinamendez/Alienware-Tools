//! Every temperature sensor as the Overview and Fans lists name it.

use alien_core::{SensorKind, TemperatureReading, featured_sensors};

/// One sensor of the computer.
#[derive(Debug, PartialEq)]
pub struct SensorRow {
    /// "CPU" or "GPU" for a sensor recognised as that, otherwise its own name.
    pub label: String,
    /// `None` if the sensor was not read.
    pub degrees: Option<f32>,
}

/// Above this no chip or board is still running, so the reading is nonsense.
const HIGHEST_PLAUSIBLE: f32 = 125.;

/// The reading as the lists show it: `None` if the sensor was not read or the
/// value is nonsense. For display only.
pub fn shown_degrees(sensor: &TemperatureReading) -> Option<f32> {
    sensor
        .degrees()
        .filter(|&degrees| degrees <= HIGHEST_PLAUSIBLE)
}

/// All sensors, hottest first. Those without a reading come last, in their own
/// order.
pub fn hottest_first(sensors: &[TemperatureReading]) -> Vec<SensorRow> {
    let featured = featured_sensors(sensors);
    let mut rows: Vec<SensorRow> = sensors
        .iter()
        .enumerate()
        .map(|(index, sensor)| {
            let kind = featured.iter().flatten().find(|place| place.index == index);
            let label = match kind.map(|place| place.kind) {
                Some(SensorKind::Processor) => "CPU".to_owned(),
                Some(SensorKind::Graphics) => "GPU".to_owned(),
                Some(SensorKind::Other) | None => sensor.name.clone(),
            };
            SensorRow {
                label,
                degrees: shown_degrees(sensor),
            }
        })
        .collect();
    rows.sort_by(|first, second| {
        let value = |row: &SensorRow| row.degrees.unwrap_or(f32::NEG_INFINITY);
        value(second).total_cmp(&value(first))
    });
    rows
}

/// "hottest CPU at 72 °C", for the line of a closed list.
pub fn hottest(sensors: &[TemperatureReading]) -> String {
    let rows = hottest_first(sensors);
    match rows.first().and_then(|row| Some((row, row.degrees?))) {
        Some((row, degrees)) => format!("hottest {} at {degrees:.0} °C", row.label),
        None => "no reading".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use alien_core::Celsius;

    use super::*;

    fn sensors(readings: &[(&str, f32)]) -> Vec<TemperatureReading> {
        readings
            .iter()
            .map(|&(name, degrees)| TemperatureReading {
                name: name.to_owned(),
                temperature: Celsius::new(degrees).ok(),
            })
            .collect()
    }

    #[test]
    fn the_hottest_sensor_is_first_and_unread_ones_are_last() {
        let list = sensors(&[
            ("SSD", 0.),
            ("Stuck", 255.),
            ("I9 13900HX", 72.),
            ("Board", 80.),
        ]);
        let shown: Vec<_> = hottest_first(&list)
            .into_iter()
            .map(|row| (row.label, row.degrees))
            .collect();

        assert_eq!(
            shown,
            [
                ("Board".to_owned(), Some(80.)),
                ("CPU".to_owned(), Some(72.)),
                ("SSD".to_owned(), None),
                ("Stuck".to_owned(), None),
            ]
        );
    }

    #[test]
    fn a_closed_list_names_the_hottest_sensor() {
        let list = sensors(&[("I9 13900HX", 72.), ("RTX 4090", 49.)]);
        assert_eq!(hottest(&list), "hottest CPU at 72 °C");
        assert_eq!(hottest(&sensors(&[("SSD", 0.)])), "no reading");
    }
}
