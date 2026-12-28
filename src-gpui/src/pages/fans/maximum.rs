//! "Maximum fans": every fan at full, as one choice.

use alien_core::{CurveData, CurvePoint, FanCurve, SavedCurve, TemperatureReading};

/// Every fan at 100 % whatever the temperature. The loop still needs a
/// sensor to follow, and gives up on one it cannot read, so this takes the
/// first that has a reading.
pub(super) fn flat_out(fans: usize, sensors: &[TemperatureReading]) -> Option<Vec<SavedCurve>> {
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
    use super::super::control_tests::until;
    use super::*;
    use crate::service::{self, Request};
    use alien_core::Celsius;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn the_state_says_when_every_fan_runs_at_full(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::backend::init(cx);
            service::init(None, cx);
            service::single_copy_held(cx);
            service::send(Request::EnableControl, cx);
        });
        cx.run_until_parked();
        cx.update(|cx| service::send(Request::ApplyPowerMode { index: 2 }, cx));
        cx.run_until_parked();
        let apply = |boost: u8, cx: &mut TestAppContext| {
            cx.update(|cx| {
                let service = service::state(cx);
                let snapshot = service.read(cx).telemetry().snapshot().cloned();
                let snapshot = snapshot.unwrap_or_else(|| panic!("nothing read"));
                let fans = snapshot.fans.len();
                let mut curves = flat_out(fans, &snapshot.temperatures).unwrap_or_default();
                if boost < 100 {
                    for curve in &mut curves {
                        curve.curve = CurveData::Usable(FanCurve::default());
                    }
                }
                service::send(Request::ApplyCurves(curves), cx);
            });
            // The loop takes new curves at its next step.
            until(cx, |control| {
                control.curves_running() && control.fans_at_full() == (boost == 100)
            });
            cx.update(|cx| {
                let service = service::state(cx);
                let control = service.read(cx).control();
                (control.curves_running(), control.fans_at_full())
            })
        };

        assert_eq!(apply(100, cx), (true, true));
        assert_eq!(apply(50, cx), (true, false));
    }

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
