//! Saved curves made into the plan the fan loop follows, or refused with what
//! is at fault. Nothing is left out or filled in.

use alien_backend::{FanPlan, SensorCurve};
use alien_core::{CurveData, SavedCurve, ThermalSnapshot};

use super::CurveRefusal;

pub(super) fn plan(
    curves: &[SavedCurve],
    snapshot: Option<&ThermalSnapshot>,
) -> Result<FanPlan, CurveRefusal> {
    let snapshot = snapshot.ok_or(CurveRefusal::NoReading)?;
    moved_sensors(curves, snapshot)?;
    let mut fans = vec![Vec::new(); snapshot.fans.len()];
    let mut unusable = Vec::new();
    for saved in curves {
        // A curve for a fan this computer does not have drives nothing.
        let Some((fan, reading)) = fans.get_mut(saved.fan).zip(snapshot.fans.get(saved.fan)) else {
            continue;
        };
        match &saved.curve {
            CurveData::Usable(curve) => fan.push(SensorCurve {
                sensor: saved.sensor,
                curve: curve.clone(),
            }),
            CurveData::Refused { .. } => unusable.push(reading.name()),
        }
    }
    if !unusable.is_empty() {
        unusable.dedup();
        return Err(CurveRefusal::UnusableCurve(unusable));
    }
    let without: Vec<String> = (snapshot.fans.iter().zip(&fans))
        .filter(|(_, curves)| curves.is_empty())
        .map(|(fan, _)| fan.name())
        .collect();
    FanPlan::new(fans).ok_or(CurveRefusal::FansWithoutCurve(without))
}

/// A curve follows a position in the list of sensors, so the name there must
/// still be the one it was made for.
fn moved_sensors(curves: &[SavedCurve], snapshot: &ThermalSnapshot) -> Result<(), CurveRefusal> {
    let mut moved: Vec<String> = curves
        .iter()
        .filter(|saved| {
            let now = snapshot.temperatures.get(saved.sensor);
            now.is_none_or(|sensor| sensor.name != saved.sensor_name)
        })
        .map(|saved| saved.sensor_name.clone())
        .collect();
    moved.sort_unstable();
    moved.dedup();
    if moved.is_empty() {
        Ok(())
    } else {
        Err(CurveRefusal::SensorChanged(moved))
    }
}

#[cfg(test)]
mod tests {
    use alien_backend::{MockBackend, MockScenario, ReadBackend};
    use alien_core::FanCurve;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// The owner's four fans, two of them at 0 RPM.
    fn snapshot() -> Result<ThermalSnapshot, alien_backend::BackendError> {
        MockBackend::new(MockScenario::FourFans).thermal_snapshot()
    }

    fn curve_for(fan: usize, snapshot: &ThermalSnapshot) -> SavedCurve {
        SavedCurve {
            fan,
            sensor: 0,
            sensor_name: snapshot.temperatures[0].name.clone(),
            curve: CurveData::Usable(FanCurve::default()),
        }
    }

    #[test]
    fn every_fan_needs_a_curve_also_one_that_stands_still() -> TestResult {
        let snapshot = snapshot()?;
        let all: Vec<_> = (0..4).map(|fan| curve_for(fan, &snapshot)).collect();
        assert!(plan(&all, Some(&snapshot)).is_ok());

        let refused = plan(&[all[0].clone(), all[2].clone()], Some(&snapshot));

        let names = vec![snapshot.fans[1].name(), snapshot.fans[3].name()];
        assert_eq!(refused.err(), Some(CurveRefusal::FansWithoutCurve(names)));
        Ok(())
    }

    #[test]
    fn a_curve_whose_sensor_moved_is_refused() -> TestResult {
        let snapshot = snapshot()?;
        let mut moved = curve_for(0, &snapshot);
        moved.sensor_name = "Gone".to_owned();

        let refused = plan(&[moved], Some(&snapshot));

        let names = vec!["Gone".to_owned()];
        assert_eq!(refused.err(), Some(CurveRefusal::SensorChanged(names)));
        Ok(())
    }

    #[test]
    fn a_saved_curve_that_cannot_be_used_is_not_left_out() -> TestResult {
        let snapshot = snapshot()?;
        let mut curves: Vec<_> = (0..4).map(|fan| curve_for(fan, &snapshot)).collect();
        curves.push(SavedCurve {
            curve: CurveData::check(vec![(90, 10), (20, 90)]),
            ..curve_for(1, &snapshot)
        });

        let refused = plan(&curves, Some(&snapshot));

        let names = vec![snapshot.fans[1].name()];
        assert_eq!(refused.err(), Some(CurveRefusal::UnusableCurve(names)));
        Ok(())
    }

    #[test]
    fn nothing_starts_before_a_first_reading() {
        assert_eq!(plan(&[], None).err(), Some(CurveRefusal::NoReading));
    }
}
