//! "Maximum fans": every fan at full, as one choice.

use super::{CurveData, SavedCurve};
use crate::{CurvePoint, FanCurve, TemperatureReading};

/// Every fan at 100 % whatever the temperature. The loop still needs a
/// sensor to follow, and gives up on one it cannot read, so this takes the
/// first that has a reading.
pub fn flat_out(fans: usize, sensors: &[TemperatureReading]) -> Option<Vec<SavedCurve>> {
    let full = |temperature| CurvePoint::new(temperature, 100);
    let curve = FanCurve::from_points(&[full(0), full(100)]).ok()?;
    let (sensor, reading) = sensors
        .iter()
        .enumerate()
        .find(|(_, reading)| reading.degrees().is_some())?;
    let curve_of = |fan| SavedCurve {
        fan,
        sensor,
        sensor_name: reading.name.clone(),
        curve: CurveData::Usable(curve.clone()),
    };
    (fans > 0).then(|| (0..fans).map(curve_of).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Celsius;

    fn sensor(name: &str, degrees: f32) -> TemperatureReading {
        TemperatureReading {
            name: name.into(),
            temperature: Celsius::new(degrees).ok(),
        }
    }

    #[test]
    fn maximum_fans_is_full_at_every_temperature_and_follows_a_sensor_that_reads() {
        // A reading of 0 means the sensor has none.
        let sensors = [sensor("Silent", 0.), sensor("CPU", 50.)];

        let curves = flat_out(4, &sensors).unwrap_or_default();

        assert_eq!(
            curves
                .iter()
                .map(|curve| (curve.fan, curve.sensor))
                .collect::<Vec<_>>(),
            [(0, 1), (1, 1), (2, 1), (3, 1)]
        );
        assert!(curves.iter().all(|curve| matches!(
            &curve.curve,
            CurveData::Usable(curve) if [0, 50, 100].map(|at| curve.boost_at(at)) == [100; 3]
        )));
        assert_eq!(flat_out(4, &sensors[..1]), None);
    }
}
