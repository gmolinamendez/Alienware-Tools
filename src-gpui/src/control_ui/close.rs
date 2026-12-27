//! What closing the window asks first. Design 6.3.

use alien_backend::{DisableError, DisableReport};
use gpui_kit::{Context, Window};

use super::ControlUi;
use crate::components::confirm::{Confirmation, confirm};
use crate::service::{self, Phase, Request};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closing {
    Close,
    /// Control is on: turn it off, and close once that has worked.
    TurnOffFirst,
    AskManualMode,
    AskCurves,
}

fn closing(
    phase: Phase,
    disable_result: Option<&Result<DisableReport, DisableError>>,
    curves: bool,
) -> Closing {
    let may_be_manual = matches!(
        disable_result,
        Some(Err(DisableError::StillInManualMode { .. }
            | DisableError::ManualModeNotOurs { .. }
            | DisableError::Incomplete {
                mode_restored: false,
                ..
            }))
    );
    match phase {
        Phase::StuckInManual { .. } => Closing::AskManualMode,
        Phase::Off if may_be_manual => Closing::AskManualMode,
        Phase::Off if curves => Closing::AskCurves,
        Phase::Off => Closing::Close,
        _ => Closing::TurnOffFirst,
    }
}

impl ControlUi {
    /// Whether the window may close now. `curves` says whether fan curves
    /// would be lost. A dialog that opens here closes the window itself.
    pub fn may_close(&mut self, curves: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let service = service::state(cx);
        let control = service.read(cx).control();
        match closing(control.phase(), control.disable_result(), curves) {
            Closing::Close => return true,
            Closing::TurnOffFirst => {
                self.close_when_off = Some(curves);
                service::send(Request::DisableControl, cx);
            }
            Closing::AskManualMode => ask(
                "Quit while manual fan mode may still be on?",
                "The fans may stay low. Watch the temperatures.",
                "Quit anyway",
                window,
                cx,
            ),
            Closing::AskCurves => ask_about_curves(window, cx),
        }
        false
    }

    /// Finishes a close that waited for control to be turned off. A failure
    /// keeps the window open, with the banner saying why.
    pub(super) fn close_if_off(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(curves) = self.close_when_off else {
            return;
        };
        let service = service::state(cx);
        let control = service.read(cx).control();
        if control.in_flight() {
            return;
        }
        match (control.phase(), control.disable_result()) {
            (Phase::Off, Some(Ok(_))) if curves => {
                self.close_when_off = None;
                ask_about_curves(window, cx);
            }
            (Phase::Off, Some(Ok(_))) => window.remove_window(),
            _ => self.close_when_off = None,
        }
    }
}

fn ask_about_curves(window: &mut Window, cx: &mut Context<ControlUi>) {
    ask(
        "Quit and lose the fan curves?",
        "Fan curves cannot be saved yet.",
        "Quit",
        window,
        cx,
    );
}

fn ask(
    title: &'static str,
    line: &'static str,
    action: &'static str,
    window: &mut Window,
    cx: &mut Context<ControlUi>,
) {
    let question = Confirmation {
        title: title.into(),
        changes: vec![line.into()],
        action: action.into(),
        destructive: true,
    };
    confirm(question, |window, _| window.remove_window(), window, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELD: DisableError = DisableError::StillInManualMode { fans_at_full: true };

    #[test]
    fn control_is_turned_off_before_the_window_closes() {
        assert_eq!(closing(Phase::On, None, false), Closing::TurnOffFirst);
        assert_eq!(closing(Phase::Starting, None, true), Closing::TurnOffFirst);
    }

    #[test]
    fn a_possible_manual_mode_is_asked_about_before_anything_else() {
        let failed = Err(HELD);

        assert_eq!(
            closing(Phase::Off, Some(&failed), true),
            Closing::AskManualMode
        );
    }

    #[test]
    fn only_curves_in_use_are_asked_about() {
        assert_eq!(closing(Phase::Off, None, true), Closing::AskCurves);
        assert_eq!(closing(Phase::Off, None, false), Closing::Close);
    }
}
