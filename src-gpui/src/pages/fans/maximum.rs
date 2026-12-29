//! What the service says while every fan runs at full.

#[cfg(test)]
mod tests {
    use super::super::control_tests::until;
    use crate::components::maximum_fans::flat_out;
    use crate::service::{self, Request};
    use alien_core::{CurveData, FanCurve};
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
}
