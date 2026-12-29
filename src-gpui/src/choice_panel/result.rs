//! The line under the cards: how the latest press went.

use gpui_kit::{App, SharedString};

use super::{ChoicePanel, request_for};
use crate::components::simple_choices::SimpleChoice;
use crate::control_ui::{written, written_as};
use crate::service::{self, Control, FullGaming, PartResult, Phase, Setting, WriteOutcome};

/// What a press on `choice` writes.
fn setting_of(choice: SimpleChoice) -> Option<Setting> {
    match choice {
        SimpleChoice::Quiet | SimpleChoice::Balanced => Some(Setting::PowerMode),
        SimpleChoice::MaximumFans => Some(Setting::Curves),
        // It has its own result, part by part.
        SimpleChoice::FullGaming | SimpleChoice::Custom => None,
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

/// A boost mode that could not be put back on leaving Full Gaming. The cards
/// and Profiles say it, as the Processor section does.
pub(crate) fn boost_problem(control: &Control) -> Option<String> {
    control
        .last_write_of(Setting::CpuBoost)
        .filter(|write| !matches!(write.outcome, WriteOutcome::Confirmed))
        .map(written)
}

fn with_problem(line: Option<(String, bool)>, problem: Option<String>) -> Option<(String, bool)> {
    match (line, problem) {
        (Some((line, _)), Some(problem)) => Some((format!("{line} {problem}"), false)),
        (None, Some(problem)) => Some((problem, false)),
        (line, None) => line,
    }
}

/// How a Full Gaming press went, and whether no part of it went wrong.
pub(crate) fn gaming_result(last: &FullGaming) -> (String, bool) {
    let parts = [
        ("Fan curves", &last.curves),
        ("CPU boost", &last.cpu_boost),
        ("G-Mode", &last.g_mode),
    ];
    let problems: Vec<String> = parts
        .into_iter()
        .filter_map(|(part, result)| match result {
            PartResult::Skipped(why) => Some(format!("{part} not changed. {why}")),
            PartResult::Failed(why) => Some(format!("{part} failed. {why}")),
            PartResult::Done | PartResult::Nothing => None,
        })
        .collect();
    let name = SimpleChoice::FullGaming.name();
    if problems.is_empty() {
        (format!("{name} applied."), true)
    } else {
        (format!("{name}: {}", problems.join(" ")), false)
    }
}

/// A success is only news while control is on. A failure always is.
fn worth_saying(confirmed: bool, phase: Phase) -> bool {
    !confirmed || phase == Phase::On
}

impl ChoicePanel {
    /// Shown while "Custom", which says it beside its controls, is closed. The
    /// flag says whether nothing went wrong.
    pub(crate) fn result_below_cards(&self, cx: &App) -> Option<(String, bool)> {
        if self.custom_open {
            return None;
        }
        let service = service::state(cx);
        let control = service.read(cx).control();
        let pressed = self.presses.read(cx).pressed;
        // A Full Gaming result names its own boost part.
        let boost = (pressed != Some(SimpleChoice::FullGaming))
            .then(|| boost_problem(control))
            .flatten();
        let line = match pressed {
            Some(choice) => self.card_result(choice, control, cx),
            None => control
                .last_write()
                .filter(|write| matches!(write.setting, Setting::PowerMode | Setting::Curves))
                .map(|write| {
                    let confirmed = matches!(write.outcome, WriteOutcome::Confirmed);
                    (written(write), confirmed)
                }),
        };
        let line = line.filter(|&(_, confirmed)| worth_saying(confirmed, control.phase()));
        with_problem(line, boost)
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
        if choice == SimpleChoice::FullGaming {
            let service = service::state(cx);
            let service = service.read(cx);
            if !service.full_gaming_running()
                && let Some(last) = service.last_full_gaming()
            {
                return Some(gaming_result(last));
            }
        }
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
        let gaming = service::state(cx).read(cx).full_gaming_running();
        let waiting = self.presses.read(cx).pending.is_some() || gaming;
        if waiting || control.in_flight() || curves_busy {
            // Shown in the plain colour; `worth_saying` needs control on or a
            // failure, and control may still be coming on.
            return Some((format!("Applying {name}…"), control.phase() != Phase::On));
        }
        // Why control did not start, or why the choice was refused once on.
        let refusal = || request_for(choice, cx)?.err();
        let why = control
            .start_problem()
            .map(|problem| SharedString::from(problem.to_owned()))
            .or_else(refusal)
            .map_or_else(String::new, |problem| format!(" {problem}"));
        Some((format!("{name} was not applied.{why}"), false))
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
    fn full_gaming_names_only_the_parts_that_went_wrong() {
        let mut last = FullGaming {
            curves: PartResult::Nothing,
            cpu_boost: PartResult::Done,
            g_mode: PartResult::Done,
        };
        assert_eq!(gaming_result(&last), ("Full Gaming applied.".into(), true));

        last.cpu_boost = PartResult::Failed("Not sent.".into());
        let said = "Full Gaming: CPU boost failed. Not sent.";
        assert_eq!(gaming_result(&last), (said.into(), false));
    }

    #[test]
    fn a_boost_problem_is_added_to_the_line_as_a_warning() {
        let done = Some(("Quiet applied.".to_owned(), true));
        let problem = Some("Boost stayed.".to_owned());

        assert_eq!(with_problem(done.clone(), None), done);
        assert_eq!(
            with_problem(done, problem.clone()),
            Some(("Quiet applied. Boost stayed.".into(), false))
        );
        assert_eq!(
            with_problem(None, problem),
            Some(("Boost stayed.".into(), false))
        );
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
