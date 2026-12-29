//! One press: its confirmation, turning control on, and sending.

use gpui_kit::{App, Context, SharedString, Window};

use super::presses::{Presses, shared};
use super::result::gaming_result;
use super::{ChoicePanel, Custom, request_for};
use crate::app::ShowFans;
use crate::components::confirm::{Confirmation, confirm};
use crate::components::simple_choices::SimpleChoice;
use crate::service::{self, Phase, Request};

const G_MODE_LINE: &str = "Turns G-Mode on: the fans run at the highest speed and are loud.";
const BOOST_LINE: &str = "The processor runs faster while the computer is plugged in (CPU boost \
                          Aggressive).";
/// Said with control on; turning it on says the same in [`HANDS_BACK`].
const WAY_BACK_LINE: &str = "To get back, press Balanced, or turn control off.";
const HANDS_BACK: &str = "Turning control off or exiting the app gives the fans back to the \
                          computer, and says so if it cannot.";

/// What the question says will be written.
fn change_lines(choice: SimpleChoice, curves_running: bool, on: bool) -> Vec<SharedString> {
    let mut lines: Vec<SharedString> = if choice == SimpleChoice::FullGaming {
        vec![G_MODE_LINE.into(), BOOST_LINE.into()]
    } else {
        vec![choice.sentence().into()]
    };
    let ends_curves = matches!(
        choice,
        SimpleChoice::Quiet | SimpleChoice::Balanced | SimpleChoice::FullGaming
    );
    if curves_running && ends_curves {
        lines.push("The fan curves stop.".into());
    }
    if !on {
        lines.push(HANDS_BACK.into());
    } else if choice == SimpleChoice::FullGaming {
        lines.push(WAY_BACK_LINE.into());
    }
    lines
}

/// Goes to the list of power modes under "Custom" on the Fans page, from any
/// page. The user picks and confirms there; nothing is sent from here.
pub(crate) fn set_up_power_modes(window: &mut Window, cx: &mut App) {
    super::presses::shared(cx).update(cx, |presses, cx| {
        presses.pressed = None;
        presses.wants_modes = true;
        cx.notify();
    });
    window.dispatch_action(Box::new(ShowFans), cx);
}

impl ChoicePanel {
    /// "Custom" opens the rest of the Fans page, from here or from elsewhere.
    pub(super) fn pick_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let custom = self.custom;
        self.presses.update(cx, |presses, cx| {
            // What is changed under "Custom" is not a card's doing.
            presses.pressed = None;
            presses.wants_custom = custom == Custom::OnFans;
            cx.notify();
        });
        match custom {
            Custom::Here => self.custom_open = !self.custom_open,
            Custom::OnFans => window.dispatch_action(Box::new(ShowFans), cx),
        }
        cx.notify();
    }

    /// One press, one confirmation. With control off it also turns it on.
    pub(crate) fn pick(
        &mut self,
        choice: SimpleChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if choice == SimpleChoice::Custom {
            self.pick_custom(window, cx);
            return;
        }
        let service = service::state(cx);
        let control = service.read(cx).control();
        let on = control.phase() == Phase::On;
        let busy = control.in_flight() || service.read(cx).full_gaming_running();
        let curves_running = control.curves_running();
        if busy || !matches!(request_for(choice, cx), Some(Ok(_))) {
            return;
        }
        let name = choice.name();
        let (title, action) = if on {
            (format!("Use {name}?"), format!("Use {name}"))
        } else {
            (
                format!("Turn control on and use {name}?"),
                format!("Turn on and use {name}"),
            )
        };
        let lines = change_lines(choice, curves_running, on);
        let confirmation = Confirmation {
            title: title.into(),
            changes: lines,
            action: action.into(),
            destructive: false,
        };
        let presses = self.presses.clone();
        let apply = move |_: &mut Window, cx: &mut App| {
            presses.update(cx, |presses, cx| presses.confirmed(choice, on, cx));
        };
        confirm(confirmation, apply, window, cx);
    }
}

/// A choice made without a panel or a question, such as from the tray. Only
/// with control on; turning it on is always asked about, through `pick`.
pub(crate) fn apply_now(choice: SimpleChoice, cx: &mut App) {
    let service = service::state(cx);
    let control = service.read(cx).control();
    let busy = control.in_flight() || service.read(cx).full_gaming_running();
    if control.phase() != Phase::On || busy {
        return;
    }
    shared(cx).update(cx, |presses, cx| presses.confirmed(choice, true, cx));
}

impl Presses {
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
        let gaming_failed = service.read(cx).last_full_gaming();
        let gaming_failed = gaming_failed.is_some_and(|last| !gaming_result(last).1);
        let quiet = control.last_write().is_none() && !gaming_failed;
        if ended && std::mem::take(&mut self.was_on) && quiet {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_gaming_says_what_it_writes_before_asking() {
        let lines = change_lines(SimpleChoice::FullGaming, true, false);
        let lines: Vec<&str> = lines.iter().map(|line| line.as_ref()).collect();

        let expected = [G_MODE_LINE, BOOST_LINE, "The fan curves stop.", HANDS_BACK];
        assert_eq!(lines, expected);
    }
}
