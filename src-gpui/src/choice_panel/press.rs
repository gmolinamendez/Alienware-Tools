//! One press: its confirmation, turning control on, and sending.

use gpui_kit::{App, Context, SharedString, Window};

use super::{ChoicePanel, request_for};
use crate::components::confirm::{Confirmation, confirm};
use crate::components::simple_choices::SimpleChoice;
use crate::service::{self, Phase, Request};

const HANDS_BACK: &str = "Turning control off or closing the app gives the fans back to the \
                          computer, and says so if it cannot.";

impl ChoicePanel {
    /// One press, one confirmation. With control off it also turns it on.
    pub(crate) fn pick(
        &mut self,
        choice: SimpleChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if choice == SimpleChoice::Custom {
            self.custom_open = !self.custom_open;
            // What is changed under "Custom" is not a card's doing.
            self.pressed = None;
            cx.notify();
            return;
        }
        let service = service::state(cx);
        let control = service.read(cx).control();
        let on = control.phase() == Phase::On;
        let (busy, curves_running) = (control.in_flight(), control.curves_running());
        if busy || !matches!(request_for(choice, cx), Some(Ok(_))) {
            return;
        }
        let name = choice.name();
        let (title, action) = if on {
            (format!("Use {name}?"), format!("Use {name}"))
        } else {
            (
                format!("Turn control on and use {name}?"),
                "Turn control on".to_owned(),
            )
        };
        let mut lines: Vec<SharedString> = vec![choice.sentence().into()];
        if curves_running && matches!(choice, SimpleChoice::Quiet | SimpleChoice::Balanced) {
            lines.push("The fan curves stop.".into());
        }
        if !on {
            lines.push(HANDS_BACK.into());
        }
        let confirmation = Confirmation {
            title: title.into(),
            changes: lines,
            action: action.into(),
            destructive: false,
        };
        let panel = cx.entity();
        let apply = move |_: &mut Window, cx: &mut App| {
            panel.update(cx, |panel, cx| panel.confirmed(choice, on, cx));
        };
        confirm(confirmation, apply, window, cx);
    }

    pub(super) fn send_choice(&mut self, choice: SimpleChoice, cx: &mut App) {
        if let Some(Ok(request)) = request_for(choice, cx) {
            service::send(request, cx);
        }
    }

    /// Applies what was asked for together with turning control on, and drops
    /// it if control did not come on.
    pub(super) fn apply_pending(&mut self, cx: &mut Context<Self>) {
        let service = service::state(cx);
        let control = service.read(cx).control();
        if control.in_flight() {
            return;
        }
        let on = control.phase() == Phase::On;
        if let Some(choice) = self.pending.take().filter(|_| on) {
            self.send_choice(choice, cx);
        }
    }

    /// Once control has gone off, the press belongs to a session that is over.
    /// Only its failure is still worth reading.
    pub(super) fn forget_press_when_off(&mut self, cx: &App) {
        let service = service::state(cx);
        let control = service.read(cx).control();
        if control.phase() == Phase::On {
            self.was_on = true;
            return;
        }
        let ended = control.phase() == Phase::Off && !control.in_flight();
        if ended && std::mem::take(&mut self.was_on) && control.last_write().is_none() {
            self.pressed = None;
        }
    }

    /// The card's dialog was confirmed. The reading is looked at again, because
    /// it may have changed while the dialog was open.
    pub(super) fn confirmed(&mut self, choice: SimpleChoice, on: bool, cx: &mut Context<Self>) {
        if !matches!(request_for(choice, cx), Some(Ok(_))) {
            return;
        }
        self.pressed = Some(choice);
        service::send(Request::ForgetLastWrite, cx);
        if on {
            self.send_choice(choice, cx);
        } else {
            // Sent once control is on, so that a start which fails asks for
            // nothing more and keeps its reason.
            self.pending = Some(choice);
            service::send(Request::EnableControl, cx);
        }
    }
}
