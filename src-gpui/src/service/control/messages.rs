//! What the banner says about cooling control, in the words of design 6.3.

use alien_backend::{DisableError, LoopExit};

use super::{Control, Phase};
use crate::service::banner::Action;

const FULL: &str = "The computer may be in manual fan mode: no normal power mode could be \
                    confirmed. The fans are set to full.";
const NOT_FULL: &str = "The computer may be in manual fan mode, and neither a normal power mode \
                        nor fans at full could be confirmed. Watch the temperatures, and \
                        shut down if they keep rising.";
const NOT_OURS: &str = "Manual fan mode is on, but was not set since the app opened. Nothing \
                        was changed; another program may control the fans.";
const UNREADABLE: &str = "The power mode could not be read, so the app cannot tell whether manual \
                          fan mode is on. Nothing was changed.";

const OLD_APP_MAY_BE_WHY: &str =
    " Alienware Fan Control or AlienRGB Control is running and may be the reason.";
const MANUAL_SINCE: &str = "Manual fan mode is on, but the app did not set it, and nothing is \
                            watching the fans. Another program may be controlling them.";

/// `None` when control has nothing that outranks other messages.
pub(in crate::service) fn contents(control: &Control) -> Option<(String, Option<Action>)> {
    if let Phase::StuckInManual { fans_at_full } = control.phase() {
        let text = if fans_at_full == Some(true) {
            FULL
        } else {
            NOT_FULL
        };
        return Some((text.to_owned(), Some(Action::TurnOff)));
    }
    let problem = match control.disable_result() {
        Some(Err(error)) => Some(after_disable(error)),
        _ => None,
    };
    let by_another = control
        .manual_not_ours
        .then(|| (MANUAL_SINCE.to_owned(), Some(Action::Dismiss)));
    problem.or(by_another).or_else(|| {
        let stopped = control.curves_stopped()?;
        let mut text = stopped_text(stopped).to_owned();
        let by_another = matches!(stopped, LoopExit::ModeChanged | LoopExit::WriteFailed);
        if by_another && control.old_app_running {
            text.push_str(OLD_APP_MAY_BE_WHY);
        }
        Some((text, Some(Action::Dismiss)))
    })
}

fn after_disable(error: &DisableError) -> (String, Option<Action>) {
    let retry = Some(Action::TurnOff);
    let (text, action) = match error {
        DisableError::StillInManualMode { fans_at_full: true } => (FULL.to_owned(), retry),
        DisableError::StillInManualMode { .. } => (NOT_FULL.to_owned(), retry),
        DisableError::ManualModeNotOurs { readable: true } => {
            (NOT_OURS.to_owned(), Some(Action::Dismiss))
        }
        DisableError::ManualModeNotOurs { .. } => (UNREADABLE.to_owned(), retry),
        DisableError::GModeNeedsKeyboard { boost_reset } => {
            let boost = if *boost_reset {
                "No fan boost from this app remains."
            } else {
                "Fan boost could not be reset."
            };
            let text = "G-Mode is still on. Turn it off with the G-Mode key on the keyboard.";
            (format!("{text} {boost}"), retry)
        }
        DisableError::CpuBoostNotRestored => {
            ("The CPU boost mode was not restored.".to_owned(), retry)
        }
        DisableError::Incomplete {
            mode_restored,
            boost_reset,
        } => {
            let text = match (mode_restored, boost_reset) {
                (false, true) => {
                    "The power mode was not restored. No fan boost from this app remains."
                }
                (true, _) => "Fan boost could not be reset.",
                (false, false) => "The power mode and fan boost were not restored.",
            };
            (text.to_owned(), retry)
        }
    };
    (text, action)
}

fn stopped_text(exit: LoopExit) -> &'static str {
    match exit {
        LoopExit::ReadFailed => "Fan control stopped because a needed reading failed.",
        LoopExit::WriteFailed => "Fan control stopped because the fans did not follow.",
        LoopExit::ModeChanged => "Fan control stopped because another program changed the mode.",
        LoopExit::GModeOn => "Fan control stopped because G-Mode was turned on.",
        LoopExit::HardwareChanged => "Fan control stopped because the fans or sensors changed.",
        LoopExit::Requested(_)
        | LoopExit::Revoked
        | LoopExit::Panicked
        | LoopExit::PowerMode(_) => "Fan control stopped unexpectedly.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(result: DisableError) -> Option<(String, Option<Action>)> {
        let control = Control {
            disable_result: Some(Err(result)),
            ..Control::default()
        };
        contents(&control)
    }

    #[test]
    fn manual_mode_that_is_not_ours_can_only_be_dismissed() {
        let readable = after(DisableError::ManualModeNotOurs { readable: true });
        let unreadable = after(DisableError::ManualModeNotOurs { readable: false });

        assert_eq!(readable.and_then(|shown| shown.1), Some(Action::Dismiss));
        assert_eq!(unreadable.and_then(|shown| shown.1), Some(Action::TurnOff));
    }

    #[test]
    fn only_what_another_program_can_cause_names_a_running_old_app() {
        let shown = |exit, old_app_running| {
            let control = Control {
                curves_stopped: Some(exit),
                old_app_running,
                ..Control::default()
            };
            contents(&control).map(|shown| shown.0)
        };
        for exit in [LoopExit::ModeChanged, LoopExit::WriteFailed] {
            let without = stopped_text(exit);
            assert_eq!(shown(exit, false).as_deref(), Some(without));
            let with = format!("{without}{OLD_APP_MAY_BE_WHY}");
            assert_eq!(shown(exit, true), Some(with));
        }
        let unrelated = stopped_text(LoopExit::ReadFailed);
        assert_eq!(
            shown(LoopExit::ReadFailed, true).as_deref(),
            Some(unrelated)
        );
    }

    #[test]
    fn being_stuck_outranks_the_last_result() {
        let control = Control {
            phase: Phase::StuckInManual {
                fans_at_full: Some(false),
            },
            disable_result: Some(Err(DisableError::Incomplete {
                mode_restored: true,
                boost_reset: false,
            })),
            ..Control::default()
        };

        let shown = contents(&control);

        assert_eq!(shown, Some((NOT_FULL.to_owned(), Some(Action::TurnOff))));
    }
}
