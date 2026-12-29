//! What each choice would send, and which one the computer is in.

use gpui_kit::App;

use super::result::held_back;
use crate::components::maximum_fans::flat_out;
use crate::components::simple_choices::{BALANCED, QUIET, SimpleChoice};
use crate::service::{self, Control, Phase, Request};

pub(super) const NOT_LEARNED: &str = "Not known yet. In Custom, use each power mode once.";
pub(super) const NO_WAY_BACK: &str =
    "First apply a power mode in Custom, so there is one to go back to.";
/// The same with control off, where nothing can be applied yet.
pub(super) const NO_WAY_BACK_YET: &str = "Turn control on, then apply a power mode in Custom.";
const NO_READING: &str = "No temperature sensor has a reading.";

/// What the computer is doing, read from it and never from the last press.
pub(super) fn in_force(control: &Control, code: Option<u8>) -> Option<SimpleChoice> {
    if control.curves_running() {
        // No mark until the computer has confirmed which curves these are.
        control.curves_confirmed().then(|| {
            if control.fans_at_full() {
                SimpleChoice::MaximumFans
            } else {
                SimpleChoice::Custom
            }
        })
    } else {
        match code {
            Some(QUIET) => Some(SimpleChoice::Quiet),
            Some(BALANCED) => Some(SimpleChoice::Balanced),
            _ => None,
        }
    }
}

/// The choice in force on the computer, by the latest reading.
pub(crate) fn in_force_now(cx: &App) -> Option<SimpleChoice> {
    let service = service::state(cx);
    let service = service.read(cx);
    let mode = service.telemetry().snapshot()?.power_mode.as_ref();
    in_force(service.control(), mode.map(|mode| mode.raw))
}

/// The power state that leads to `code`, if it has been seen to.
fn state_of(control: &Control, count: usize, code: u8) -> Option<usize> {
    (1..count).find(|&index| control.mode_code(index) == Some(code))
}

/// What a press on `choice` would send, or why it cannot be used. `None` for
/// Custom, which only opens the rest of the page, and before the first reading.
pub(crate) fn request_for(choice: SimpleChoice, cx: &App) -> Option<Result<Request, &'static str>> {
    let service = service::state(cx);
    let telemetry = service.read(cx).telemetry();
    let (capabilities, snapshot) = telemetry.capabilities().zip(telemetry.snapshot())?;
    let control = service.read(cx).control();
    if let Some(why) = held_back(control.phase()).filter(|_| choice != SimpleChoice::Custom) {
        return Some(Err(why));
    }
    if let Some(why) = service.read(cx).turn_on_blocked()
        && choice != SimpleChoice::Custom
    {
        return Some(Err(why));
    }
    let mode = |code| {
        state_of(control, capabilities.power_state_count, code)
            .map(|index| Request::ApplyPowerMode { index })
            .ok_or(NOT_LEARNED)
    };
    let full =
        || {
            let curves = flat_out(snapshot.fans.len(), &snapshot.temperatures);
            let curves = curves.ok_or(NO_READING)?;
            // With control off this is a forecast. It is asked again once control
            // is on, before anything is sent.
            service.read(cx).way_back_known().then_some(()).ok_or(
                if control.phase() == Phase::On {
                    NO_WAY_BACK
                } else {
                    NO_WAY_BACK_YET
                },
            )?;
            Ok(Request::ApplyCurves(curves))
        };
    match choice {
        SimpleChoice::Quiet => Some(mode(QUIET)),
        SimpleChoice::Balanced => Some(mode(BALANCED)),
        SimpleChoice::MaximumFans => Some(full()),
        SimpleChoice::Custom => None,
    }
}
