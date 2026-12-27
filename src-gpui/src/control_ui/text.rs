//! What cooling control says to the user. Plain functions of the service's
//! state, so that every sentence can be tested.

use alien_backend::{DisableError, DisableReport, LoopExit};

use crate::components::status_pill::{ControlState, Domains};
use crate::service::{Control, Phase};

/// What a banner offers besides its sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Offer {
    /// Turn control off again, which retries the restore.
    Retry,
    /// Nothing to do but close the message.
    Dismiss,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Notice {
    pub(super) message: String,
    pub(super) offer: Offer,
}

/// The parts of [`Control`] a banner depends on.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Facts<'a> {
    pub(super) phase: Phase,
    pub(super) disable_result: Option<&'a Result<DisableReport, DisableError>>,
    pub(super) start_problem: Option<&'a str>,
    pub(super) curves_stopped: Option<LoopExit>,
}

impl<'a> From<&'a Control> for Facts<'a> {
    fn from(control: &'a Control) -> Self {
        Self {
            phase: control.phase(),
            disable_result: control.disable_result(),
            start_problem: control.start_problem(),
            curves_stopped: control.curves_stopped(),
        }
    }
}

pub(super) fn pill(phase: Phase) -> ControlState {
    match phase {
        Phase::Off => ControlState::ReadOnly,
        Phase::Starting => ControlState::Starting,
        Phase::On => ControlState::Enabled(Domains {
            cooling: true,
            ..Domains::default()
        }),
        Phase::Stopping => ControlState::Stopping,
        Phase::StuckInManual { .. } => ControlState::Stuck,
    }
}

/// The one thing worth a banner, the most serious first.
pub(super) fn notice(facts: Facts) -> Option<Notice> {
    let retry = |message: String| Notice {
        message,
        offer: Offer::Retry,
    };
    let dismiss = |message: String| Notice {
        message,
        offer: Offer::Dismiss,
    };
    if let Phase::StuckInManual { fans_at_full } = facts.phase {
        return Some(retry(stuck(fans_at_full == Some(true))));
    }
    if let Some(Err(error)) = facts.disable_result {
        let message = not_restored(error);
        return Some(match error {
            DisableError::ManualModeNotOurs { readable: true } => dismiss(message),
            _ => retry(message),
        });
    }
    if let Some(problem) = facts.start_problem {
        return Some(dismiss(format!("Cooling control is off. {problem}")));
    }
    match facts.curves_stopped? {
        LoopExit::Requested(_) | LoopExit::PowerMode(_) => None,
        LoopExit::ReadFailed => Some(dismiss(
            "Fan control stopped because a needed reading failed.".into(),
        )),
        _ => Some(dismiss("Fan control stopped by itself.".into())),
    }
}

/// The most serious message: the fans may be low.
pub(super) fn stuck(fans_at_full: bool) -> String {
    let fans = if fans_at_full {
        "The fans are set to full."
    } else {
        "The fans may be low. Watch the temperatures, and shut the computer down if they keep \
         rising."
    };
    format!(
        "The computer is, or may be, in manual fan mode. {fans} Try again, or use the G-Mode key \
         on the keyboard."
    )
}

/// Design 6.3.
fn not_restored(error: &DisableError) -> String {
    let boost = |reset: bool| {
        if reset {
            "No fan boost from this app remains."
        } else {
            "Fan boost could not be reset."
        }
    };
    match *error {
        DisableError::ManualModeNotOurs { readable: true } => {
            "The computer is in manual fan mode, \
            which was not set since the app opened. Nothing was changed; another program may be \
            controlling the fans."
                .into()
        }
        DisableError::ManualModeNotOurs { readable: false } => "The power mode could not be read, \
            so the app cannot tell whether manual fan mode is on. Nothing was changed."
            .into(),
        DisableError::GModeNeedsKeyboard { boost_reset } => format!(
            "G-Mode is still on. Turn it off with the G-Mode key on the keyboard. {}",
            boost(boost_reset)
        ),
        DisableError::StillInManualMode { fans_at_full } => stuck(fans_at_full),
        DisableError::Incomplete {
            mode_restored,
            boost_reset,
        } => match (mode_restored, boost_reset) {
            (false, false) => "The power mode and fan boost were not restored.".into(),
            (false, true) => format!("The power mode was not restored. {}", boost(true)),
            _ => boost(false).into(),
        },
        #[allow(unreachable_patterns, reason = "a later error has a general sentence")]
        _ => "Not everything was restored.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELD: DisableError = DisableError::StillInManualMode {
        fans_at_full: false,
    };

    #[test]
    fn a_stuck_fan_mode_comes_before_everything_else() {
        let failed = Err(DisableError::Incomplete {
            mode_restored: false,
            boost_reset: false,
        });
        let facts = Facts {
            phase: Phase::StuckInManual { fans_at_full: None },
            disable_result: Some(&failed),
            start_problem: Some("Turn monitoring on first."),
            curves_stopped: Some(LoopExit::ReadFailed),
        };

        let shown = notice(facts);

        assert!(shown.is_some_and(|notice| {
            notice.offer == Offer::Retry && notice.message.contains("The fans may be low.")
        }));
    }

    #[test]
    fn a_failed_disable_can_be_retried_unless_nothing_was_ours() {
        let offer = |error| {
            let result = Err(error);
            let facts = Facts {
                disable_result: Some(&result),
                ..Facts::default()
            };
            notice(facts).map(|notice| notice.offer)
        };

        assert_eq!(offer(HELD), Some(Offer::Retry));
        assert_eq!(
            offer(DisableError::ManualModeNotOurs { readable: true }),
            Some(Offer::Dismiss)
        );
    }

    #[test]
    fn says_nothing_after_a_clean_end() {
        let done = Ok(DisableReport::default());
        let facts = Facts {
            disable_result: Some(&done),
            ..Facts::default()
        };

        assert_eq!(notice(facts), None);
    }
}
