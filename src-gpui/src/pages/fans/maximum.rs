//! "Maximum fans": every fan at full, as one choice.

use std::rc::Rc;

use alien_core::{CurveData, CurvePoint, FanCurve, SavedCurve, TemperatureReading};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Window, div};

use super::apply::{Change, NO_RETURN_MODE, apply_button, cooling};
use super::{Data, Page};
use crate::components::locked::locked_control;
use crate::service::Request;
use crate::theme::size::*;

const NO_READING: &str = "No temperature sensor has a reading.";

/// Every fan at 100 % whatever the temperature. The loop still needs a
/// sensor to follow, and gives up on one it cannot read, so this takes the
/// first that has a reading.
fn flat_out(fans: usize, sensors: &[TemperatureReading]) -> Option<Vec<SavedCurve>> {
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

/// The button, with the reason it is locked written beside it.
fn locked(
    id: &'static str,
    label: &'static str,
    why: &'static str,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> AnyElement {
    let button = locked_control(id, label, why, window, cx).into_any_element();
    let muted = cx.theme().muted_foreground;
    div()
        .flex()
        .items_center()
        .gap(SPACE_2)
        .child(button)
        .child(div().text_size(TYPE_LABEL).text_color(muted).child(why))
        .into_any_element()
}

impl Page {
    /// The one-press choice for all fans at full, through the normal fan loop
    /// and its safety rules.
    pub(super) fn maximum_fans(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cooling = cooling(cx);
        let (id, label) = ("maximum-fans", "Maximum fans");
        if cooling.on && !cooling.has_return_mode {
            return locked(id, label, NO_RETURN_MODE, window, cx);
        }
        let curves = flat_out(data.snapshot.fans.len(), &data.snapshot.temperatures);
        if cooling.on && curves.is_none() {
            return locked(id, label, NO_READING, window, cx);
        }
        let change = curves.map(|curves| Change {
            action: "Run all fans at maximum",
            lines: vec![
                "Every fan runs at 100 % until you apply something else or turn control off."
                    .into(),
                "This is not G-Mode and does not change the power limits.".into(),
            ],
            request: Rc::new(move || Request::ApplyCurves(curves.clone())),
        });
        apply_button(id, label, change, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service;
    use alien_core::Celsius;
    use gpui_kit::TestAppContext;

    /// Lets the loop, on its own thread, take a few steps.
    fn settle(cx: &mut TestAppContext) {
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(200));
            cx.run_until_parked();
        }
    }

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
            settle(cx);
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
