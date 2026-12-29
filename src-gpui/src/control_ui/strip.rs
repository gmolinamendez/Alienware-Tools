//! The strip on Overview and Fans: where control stands, and the one button that
//! changes it.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context};

use super::{ControlUi, enable};
use crate::components::banner::{BannerKind, banner};
use crate::components::button::secondary_button;
use crate::service::{self, Phase, Request};

const LOOKING: &str = "You can look, but not change anything yet.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Offer {
    TurnOn,
    TurnOff,
}

#[derive(Debug, PartialEq, Eq)]
struct Content {
    /// The warning colour, only while control is on.
    on: bool,
    message: String,
    offer: Option<Offer>,
}

/// `None` while manual mode is stuck: the service's banner says that.
fn content(phase: Phase, start_problem: Option<&str>) -> Option<Content> {
    let plain = |message: String, offer| Content {
        on: false,
        message,
        offer,
    };
    Some(match phase {
        Phase::Off => {
            let message = start_problem.map_or_else(
                || LOOKING.to_owned(),
                |problem| format!("Control did not start. {problem}"),
            );
            plain(message, Some(Offer::TurnOn))
        }
        Phase::Starting => plain("Turning control on.".into(), None),
        Phase::Stopping => plain("Turning control off.".into(), None),
        Phase::On => Content {
            on: true,
            message: "Cooling control is on.".into(),
            offer: Some(Offer::TurnOff),
        },
        Phase::StuckInManual { .. } => return None,
    })
}

impl ControlUi {
    /// The window shows it where there are choices: without a banner from the
    /// service, and also under one while control is on.
    pub fn strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let service = service::state(cx);
        // Nothing can be turned on, and the page's banner says why.
        if service.read(cx).turn_on_blocked().is_some() {
            return None;
        }
        let control = service.read(cx).control();
        let shown = content(control.phase(), control.start_problem())?;
        let button = shown.offer.map(|offer| match offer {
            Offer::TurnOn => secondary_button("strip-turn-on", "Turn control on", cx)
                .debug_selector(|| "strip-turn-on".into())
                .on_click(|_, window, cx| enable::open(window, cx))
                .into_any_element(),
            Offer::TurnOff => secondary_button("strip-turn-off", "Turn control off", cx)
                .debug_selector(|| "strip-turn-off".into())
                .on_click(|_, _, cx| service::send(Request::DisableControl, cx))
                .into_any_element(),
        });
        let kind = if shown.on {
            BannerKind::ControlEnabled
        } else {
            BannerKind::Info
        };
        Some(banner(kind, shown.message, button, cx).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_phase_offers_at_most_the_one_step_it_allows() {
        let offered = |phase| content(phase, None).map(|shown| (shown.on, shown.offer));

        assert_eq!(offered(Phase::Off), Some((false, Some(Offer::TurnOn))));
        assert_eq!(offered(Phase::Starting), Some((false, None)));
        assert_eq!(offered(Phase::On), Some((true, Some(Offer::TurnOff))));
        assert_eq!(offered(Phase::Stopping), Some((false, None)));
        assert_eq!(offered(Phase::StuckInManual { fans_at_full: None }), None);
    }

    #[test]
    fn a_failed_start_says_why_and_can_be_tried_again() {
        let shown = content(Phase::Off, Some("Turn monitoring on first."));

        assert_eq!(
            shown.map(|shown| (shown.message, shown.offer)),
            Some((
                "Control did not start. Turn monitoring on first.".to_owned(),
                Some(Offer::TurnOn)
            ))
        );
    }
}
