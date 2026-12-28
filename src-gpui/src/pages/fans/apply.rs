//! The page's side of cooling control: the Apply buttons, what each one asks
//! before it sends, and what became of the latest write.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, SharedString, Window, div};

use super::all_fans::missing_curves;
use super::{Data, Page};
use crate::components::confirm::{Confirmation, confirm};
use crate::components::explain::explain;
use crate::components::explanations::fans as texts;
use crate::components::locked::{explained_locked_control, locked_control};
use crate::control_ui::written;
use crate::service::{self, Phase, Request, Setting, WriteOutcome};
use crate::theme::size::*;

pub(super) const NO_RETURN_MODE: &str = "Choose a normal power mode first.";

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

/// [`apply_button`], saying what it does also while it is locked.
pub(super) fn explained_apply_button(
    id: &'static str,
    explanation: &'static str,
    change: Option<Change>,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> AnyElement {
    if !cooling(cx).on {
        let locked =
            explained_locked_control(id, "Apply", explanation, "Control is off", window, cx);
        return locked.into_any_element();
    }
    let button = apply_button(id, "Apply", change, window, cx);
    explain((id, 0usize), "Apply", explanation, button)
        .above()
        .into_any_element()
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

/// Why curves cannot be applied, said before anyone is asked to confirm.
fn curve_lock(cooling: Cooling, missing: bool) -> Option<&'static str> {
    if !cooling.on {
        return None;
    }
    if !cooling.has_return_mode {
        return Some(NO_RETURN_MODE);
    }
    missing.then_some("Every fan needs a curve first.")
}

impl Page {
    /// Sends every curve in use. The loop needs a mode to go back to first.
    pub(super) fn apply_curves(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let missing = missing_curves(&self.draft, &data.snapshot.fans).is_some();
        if let Some(why) = curve_lock(cooling(cx), missing) {
            let text = texts::APPLY_CURVE;
            let locked = explained_locked_control("apply-curve", "Apply", text, why, window, cx);
            return locked.into_any_element();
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
        explained_apply_button("apply-curve", texts::APPLY_CURVE, change, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::super::control_tests::until;
    use super::*;
    use alien_core::{CurveData, FanCurve, SavedCurve};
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

    #[gpui_kit::test]
    fn a_mode_chosen_while_curves_run_is_remembered_too(cx: &mut TestAppContext) {
        mode_after("tab enter", cx);
        let flat = SavedCurve {
            fan: 0,
            sensor: 0,
            sensor_name: "CPU Internal Thermistor".into(),
            curve: CurveData::Usable(FanCurve::default()),
        };
        let both = vec![flat.clone(), SavedCurve { fan: 1, ..flat }];
        cx.update(|cx| service::send(Request::ApplyCurves(both), cx));
        until(cx, |control| {
            control.curves_running() && !control.in_flight()
        });

        cx.update(|cx| service::send(Request::ApplyPowerMode { index: 1 }, cx));
        until(cx, |control| {
            !control.curves_running() && control.mode_code(1).is_some()
        });
    }

    #[test]
    fn curves_are_locked_before_the_question_when_a_fan_has_none() {
        let with = |on, has_return_mode| Cooling {
            on,
            busy: false,
            curves_running: false,
            has_return_mode,
            overclocking: false,
            tcc_range: None,
        };

        assert_eq!(
            curve_lock(with(true, true), true),
            Some("Every fan needs a curve first.")
        );
        assert_eq!(curve_lock(with(true, true), false), None);
        assert_eq!(curve_lock(with(true, false), true), Some(NO_RETURN_MODE));
        // With control off the button is locked for that already.
        assert_eq!(curve_lock(with(false, false), true), None);
    }

    #[gpui_kit::test]
    fn cancel_sends_nothing(cx: &mut TestAppContext) {
        assert_eq!(mode_after("enter", cx), None);
    }

    #[gpui_kit::test]
    fn the_action_button_sends_the_change(cx: &mut TestAppContext) {
        assert_eq!(mode_after("tab enter", cx), Some(true));
    }

    #[gpui_kit::test]
    fn a_confirmed_mode_is_remembered_by_its_power_state(cx: &mut TestAppContext) {
        mode_after("tab enter", cx);

        let known = cx.update(|cx| {
            let service = service::state(cx);
            let control = service.read(cx).control();
            [control.mode_code(1), control.mode_code(2)]
        });

        assert_eq!(known, [None, Some(161)]);
    }
}
