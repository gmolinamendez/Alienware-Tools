//! The page's side of cooling control: the Apply buttons, what each one asks
//! before it sends, and what became of the latest write.

use std::rc::Rc;

use alien_core::{CurveData, CurvePoint, FanCurve, SavedCurve, TemperatureReading};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, SharedString, Window, div};

use super::{Data, Page};
use crate::components::confirm::{Confirmation, confirm};
use crate::components::locked::locked_control;
use crate::control_ui::written;
use crate::service::{self, Phase, Request, Setting, WriteOutcome};
use crate::theme::size::*;

const NO_RETURN_MODE: &str = "Choose a normal power mode first.";

/// What the page needs to know about cooling control.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cooling {
    pub(super) on: bool,
    pub(super) busy: bool,
    pub(super) curves_running: bool,
    /// Whether a normal power mode to go back to is known.
    pub(super) has_return_mode: bool,
    /// The "Overclocking controls" setting.
    pub(super) overclocking: bool,
    pub(super) tcc_range: Option<(u8, u8)>,
}

pub(super) fn cooling(cx: &App) -> Cooling {
    let service = service::state(cx);
    let service = service.read(cx);
    let control = service.control();
    Cooling {
        on: control.phase() == Phase::On,
        busy: control.in_flight(),
        curves_running: control.curves_running(),
        has_return_mode: control.return_mode().is_some(),
        overclocking: service
            .config()
            .config()
            .settings
            .cooling
            .overclocking_controls,
        tcc_range: control.tcc_range(),
    }
}

/// One change waiting to be applied.
pub(super) struct Change {
    /// Names the action, on the dialog and its button.
    pub(super) action: &'static str,
    pub(super) lines: Vec<SharedString>,
    pub(super) request: Rc<dyn Fn() -> Request>,
}

/// Locked while control is off, and unavailable while there is nothing to
/// apply. It only ever opens the confirmation.
pub(super) fn apply_button(
    id: &'static str,
    label: &'static str,
    change: Option<Change>,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> AnyElement {
    let cooling = cooling(cx);
    if !cooling.on {
        return locked_control(id, label, "Control is off", window, cx).into_any_element();
    }
    Button::new(id)
        .label(label)
        .primary()
        .large()
        .h(CONTROL_HEIGHT)
        .disabled(change.is_none() || cooling.busy)
        .when_some(change, |button, change| {
            button.on_click(move |_, window, cx| ask(&change, window, cx))
        })
        .into_any_element()
}

fn ask(change: &Change, window: &mut Window, cx: &mut App) {
    let confirmation = Confirmation {
        title: change.action.into(),
        changes: change.lines.clone(),
        action: change.action.into(),
        destructive: false,
    };
    let request = change.request.clone();
    confirm(
        confirmation,
        move |_, cx| service::send(request(), cx),
        window,
        cx,
    );
}

/// For the settings the service does not write yet: locked, so that nobody
/// confirms a change that goes nowhere.
pub(super) fn pending_apply_button(
    id: &'static str,
    label: &'static str,
    change: Option<Change>,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> AnyElement {
    if cooling(cx).on {
        return locked_control(id, label, "Not ready yet", window, cx).into_any_element();
    }
    apply_button(id, label, change, window, cx)
}

/// How the latest write of `setting` went, to show beside its control.
pub(super) fn write_line(setting: Setting, cx: &App) -> Option<AnyElement> {
    let service = service::state(cx);
    let write = service.read(cx).control().last_write()?;
    if write.setting != setting {
        return None;
    }
    let color = match write.outcome {
        WriteOutcome::Confirmed => cx.theme().muted_foreground,
        _ => cx.theme().warning,
    };
    let line = div().text_color(color).child(written(write));
    Some(line.into_any_element())
}

/// Every fan at 100 % whatever the temperature. The loop still needs a
/// sensor to follow, so the first one is named.
fn flat_out(fans: usize, sensors: &[TemperatureReading]) -> Option<Vec<SavedCurve>> {
    let full = |temperature| CurvePoint::new(temperature, 100);
    let curve = FanCurve::from_points(&[full(0), full(100)]).ok()?;
    let sensor_name = sensors.first()?.name.clone();
    let curve_of = |fan| SavedCurve {
        fan,
        sensor: 0,
        sensor_name: sensor_name.clone(),
        curve: CurveData::Usable(curve.clone()),
    };
    (fans > 0).then(|| (0..fans).map(curve_of).collect())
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
            return locked_control(id, label, NO_RETURN_MODE, window, cx).into_any_element();
        }
        let curves = flat_out(data.snapshot.fans.len(), &data.snapshot.temperatures);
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

    /// Sends every curve in use. The loop needs a mode to go back to first.
    pub(super) fn apply_curves(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cooling = cooling(cx);
        if cooling.on && !cooling.has_return_mode {
            return locked_control("apply-curve", "Apply", NO_RETURN_MODE, window, cx)
                .into_any_element();
        }
        let curves = self.draft.saved(&data.snapshot.temperatures);
        let fans = &data.snapshot.fans;
        let lines = fans.iter().enumerate().filter_map(|(position, fan)| {
            let sensors: Vec<&str> = curves
                .iter()
                .filter(|curve| curve.fan == position)
                .map(|curve| curve.sensor_name.as_str())
                .collect();
            (!sensors.is_empty())
                .then(|| format!("{} follows {}", fan.name(), sensors.join(", ")).into())
        });
        let lines: Vec<SharedString> = lines.collect();
        let change = (!curves.is_empty()).then(|| Change {
            action: "Apply fan curve",
            lines,
            request: Rc::new(move || Request::ApplyCurves(curves.clone())),
        });
        apply_button("apply-curve", "Apply", change, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{Empty, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Empty
        }
    }

    /// Control on, then the dialog for another power mode, answered with `keys`.
    fn mode_after(keys: &'static str, cx: &mut TestAppContext) -> Option<bool> {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
            crate::backend::init(cx);
            service::init(None, cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            gpui_kit::component::Root::new(host, window, cx)
        });
        cx.update(|_, cx| {
            service::single_copy_held(cx);
            service::send(Request::EnableControl, cx);
        });
        cx.run_until_parked();
        let change = Change {
            action: "Apply power mode",
            lines: vec!["Power mode: Balanced → Power state 2".into()],
            request: Rc::new(|| Request::ApplyPowerMode { index: 2 }),
        };
        cx.update(|window, cx| ask(&change, window, cx));
        press(keys, cx);
        cx.update(|_, cx| {
            let service = service::state(cx);
            let write = service.read(cx).control().last_write();
            write.map(|write| matches!(write.outcome, WriteOutcome::Confirmed))
        })
    }

    fn press(keys: &'static str, cx: &mut VisualTestContext) {
        cx.run_until_parked();
        // A focused button clicks on key up, so each press needs both halves.
        for key in keys.split(' ') {
            cx.simulate_keystrokes(key);
            if let Ok(keystroke) = Keystroke::parse(key) {
                cx.simulate_event(KeyUpEvent { keystroke });
            }
        }
        cx.run_until_parked();
    }

    #[test]
    fn maximum_fans_is_full_at_every_temperature() {
        let sensors = [TemperatureReading {
            name: "CPU".into(),
            temperature: None,
        }];

        let curves = flat_out(4, &sensors).unwrap_or_default();

        assert_eq!(
            curves.iter().map(|curve| curve.fan).collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        assert!(curves.iter().all(|curve| matches!(
            &curve.curve,
            CurveData::Usable(curve) if [0, 50, 100].map(|at| curve.boost_at(at)) == [100; 3]
        )));
        assert_eq!(flat_out(4, &[]), None);
    }

    #[gpui_kit::test]
    fn cancel_sends_nothing(cx: &mut TestAppContext) {
        assert_eq!(mode_after("enter", cx), None);
    }

    #[gpui_kit::test]
    fn the_action_button_sends_the_change(cx: &mut TestAppContext) {
        assert_eq!(mode_after("tab enter", cx), Some(true));
    }
}
