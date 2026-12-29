//! What each choice would send, and which one the computer is in.

use gpui_kit::{App, SharedString};

use super::result::held_back;
use crate::components::maximum_fans::flat_out;
use crate::components::simple_choices::{BALANCED, QUIET, SimpleChoice, absent_mode};
use crate::service::{self, Control, Phase, Request};

pub(super) const NOT_LEARNED: &str = "Not known yet. In Custom, use each power mode once.";
pub(super) const NO_WAY_BACK: &str =
    "First apply a power mode in Custom, so there is one to go back to.";
/// The same with control off, where nothing can be applied yet.
pub(super) const NO_WAY_BACK_YET: &str = "Turn control on, then apply a power mode in Custom.";
const NO_READING: &str = "No temperature sensor has a reading.";

/// What the computer is doing, read from it and never from the last press.
pub(super) fn in_force(control: &Control, code: Option<u8>, g_mode: bool) -> Option<SimpleChoice> {
    // G-Mode runs the fans itself, whatever mode or curves were there before.
    if g_mode {
        Some(SimpleChoice::FullGaming)
    } else if control.curves_running() {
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

/// The power state that leads to `code`, if it has been seen to.
fn state_of(control: &Control, count: usize, code: u8) -> Option<usize> {
    (1..count).find(|&index| control.mode_code(index) == Some(code))
}

/// The mode each power state leads to, as far as known. State 0 is manual mode.
pub(super) fn learned_codes(cx: &App) -> Vec<Option<u8>> {
    let service = service::state(cx);
    let service = service.read(cx);
    let capabilities = service.telemetry().capabilities();
    let count = capabilities.map_or(0, |known| known.power_state_count);
    (1..count)
        .map(|index| service.control().mode_code(index))
        .collect()
}

/// What a press on `choice` would send, or why it cannot be used. `None` for
/// Custom, which only opens the rest of the page, and before the first reading.
pub(crate) fn request_for(choice: SimpleChoice, cx: &App) -> Option<Result<Request, SharedString>> {
    let service = service::state(cx);
    let telemetry = service.read(cx).telemetry();
    let (capabilities, snapshot) = telemetry.capabilities().zip(telemetry.snapshot())?;
    let control = service.read(cx).control();
    if let Some(why) = held_back(control.phase()).filter(|_| choice != SimpleChoice::Custom) {
        return Some(Err(why.into()));
    }
    if let Some(why) = service.read(cx).turn_on_blocked()
        && choice != SimpleChoice::Custom
    {
        return Some(Err(why.into()));
    }
    let mode = |code| {
        state_of(control, capabilities.power_state_count, code)
            .map(|index| Request::ApplyPowerMode { index })
            .ok_or_else(|| absent_mode(code, &learned_codes(cx)).unwrap_or(NOT_LEARNED))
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
            Ok::<_, &'static str>(Request::ApplyCurves(curves))
        };
    let gaming = || match service.read(cx).full_gaming_refusal() {
        Some(why) => Err(SharedString::from(why.to_owned())),
        None => Ok(Request::ApplyFullGaming),
    };
    match choice {
        SimpleChoice::Quiet => Some(mode(QUIET).map_err(Into::into)),
        SimpleChoice::Balanced => Some(mode(BALANCED).map_err(Into::into)),
        SimpleChoice::FullGaming => Some(gaming()),
        SimpleChoice::MaximumFans => Some(full().map_err(Into::into)),
        SimpleChoice::Custom => None,
    }
}
