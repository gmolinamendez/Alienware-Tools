//! The line under the cards: how the latest press went.

use gpui_kit::{App, Context};

use super::Page;
use crate::components::simple_choices::SimpleChoice;
use crate::control_ui::{written, written_as};
use crate::service::{self, Control, Phase, Request, Setting, WriteOutcome};

/// What a press on `choice` writes.
fn setting_of(choice: SimpleChoice) -> Option<Setting> {
    match choice {
        SimpleChoice::Quiet | SimpleChoice::Balanced => Some(Setting::PowerMode),
        SimpleChoice::MaximumFans => Some(Setting::Curves),
        SimpleChoice::Custom => None,
    }
}

/// Why no card may be applied in this phase.
pub(super) fn held_back(phase: Phase) -> Option<&'static str> {
    match phase {
        Phase::StuckInManual { .. } => {
            Some("Manual fan mode is stuck. Use \"Try again\" in the banner first.")
        }
        Phase::Starting => Some("Control is turning on."),
        Phase::Stopping => Some("Control is turning off."),
        Phase::Off | Phase::On => None,
    }
}

/// A success is only news while control is on. A failure always is.
fn worth_saying(confirmed: bool, phase: Phase) -> bool {
    !confirmed || phase == Phase::On
}

impl Page {
    /// Shown while "Custom", which says it beside its controls, is closed. The
    /// flag says whether nothing went wrong.
    pub(super) fn result_below_cards(&self, cx: &App) -> Option<(String, bool)> {
        if self.custom_open {
            return None;
        }
        let service = service::state(cx);
        let control = service.read(cx).control();
        let line = match self.pressed {
            Some(choice) => self.card_result(choice, control, cx),
            None => control
                .last_write()
                .filter(|write| matches!(write.setting, Setting::PowerMode | Setting::Curves))
                .map(|write| {
                    let confirmed = matches!(write.outcome, WriteOutcome::Confirmed);
                    (written(write), confirmed)
                }),
        };
        line.filter(|&(_, confirmed)| worth_saying(confirmed, control.phase()))
    }

    /// The last result was forgotten when the card was confirmed, so whatever
    /// is there now belongs to this press.
    fn card_result(
        &self,
        choice: SimpleChoice,
        control: &Control,
        cx: &App,
    ) -> Option<(String, bool)> {
        let name = choice.name();
        let write = control
            .last_write()
            .filter(|write| Some(write.setting) == setting_of(choice));
        if let Some(write) = write {
            let confirmed = matches!(write.outcome, WriteOutcome::Confirmed);
            return Some((written_as(write, name), confirmed));
        }
        // Stuck while control was going off: the card may well have been
        // applied, and the banner says what matters now.
        if matches!(control.phase(), Phase::StuckInManual { .. }) {
            return None;
        }
        // Curves answer with their first step, and leaving them takes one too.
        let curves_busy = control.curves_running()
            && (choice != SimpleChoice::MaximumFans || !control.curves_confirmed());
        if self.pending.is_some() || control.in_flight() || curves_busy {
            // Shown in the plain colour; `worth_saying` needs control on or a
            // failure, and control may still be coming on.
            return Some((format!("Applying {name}…"), control.phase() != Phase::On));
        }
        // Why control did not start, or why the choice was refused once on.
        let refusal = || {
            let data = self.data.as_ref()?;
            super::choices::request_for(choice, data, cx)?.err()
        };
        let why = control
            .start_problem()
            .or_else(refusal)
            .map_or_else(String::new, |problem| format!(" {problem}"));
        Some((format!("{name} was not applied.{why}"), false))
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

    /// The card's dialog was confirmed. The page is looked at again, because
    /// it may have changed while the dialog was open.
    pub(super) fn confirmed(&mut self, choice: SimpleChoice, on: bool, cx: &mut Context<Self>) {
        let Some(data) = self.data.clone() else {
            return;
        };
        if !matches!(super::choices::request_for(choice, &data, cx), Some(Ok(_))) {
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
    fn no_card_is_applied_while_control_is_between_states_or_stuck() {
        let stuck = Phase::StuckInManual { fans_at_full: None };

        assert!(held_back(stuck).is_some_and(|why| why.contains("Try again")));
        assert!(held_back(Phase::Starting).is_some());
        assert!(held_back(Phase::Stopping).is_some());
        assert_eq!(held_back(Phase::Off), None);
        assert_eq!(held_back(Phase::On), None);
    }

    #[test]
    fn an_old_success_is_not_shown_once_control_is_not_on() {
        let stuck = Phase::StuckInManual { fans_at_full: None };

        assert!(!worth_saying(true, stuck));
        assert!(!worth_saying(true, Phase::Off));
        assert!(worth_saying(true, Phase::On));
        assert!(worth_saying(false, stuck));
    }
}
