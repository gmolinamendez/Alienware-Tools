//! The top of the page: how the computer is doing, the four choices and what
//! is in force. Everything else opens under "Custom".

use alien_core::{SensorKind, featured_sensors};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, SharedString, Window, div};

use super::apply::{Cooling, cooling};
use super::maximum::flat_out;
use super::{Data, Page};
use crate::components::confirm::{Confirmation, confirm};
use crate::components::power_mode::PowerModeOption;
use crate::components::simple_choices::{SimpleChoice, simple_choices};
use crate::service::{self, Control, Request};
use crate::theme::size::*;

/// The firmware's codes for the two named choices.
const QUIET: u8 = 163;
const BALANCED: u8 = 160;

const NOT_LEARNED: &str = "Not known yet. In Custom, use each power mode once so its name shows.";
const NO_WAY_BACK: &str =
    "First open Custom and apply a power mode, so there is one to go back to.";
const NO_READING: &str = "No temperature sensor has a reading.";
const HANDS_BACK: &str = "Turning control off or closing the app gives the fans back to the \
                          computer, and says so if it cannot.";

/// What the computer is doing, read from it and never from the last press.
fn in_force(control: &Control, code: Option<u8>) -> Option<SimpleChoice> {
    if control.fans_at_full() {
        Some(SimpleChoice::MaximumFans)
    } else if control.curves_running() {
        Some(SimpleChoice::Custom)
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

fn request_for(choice: SimpleChoice, data: &Data, cx: &App) -> Result<Request, &'static str> {
    let service = service::state(cx);
    let control = service.read(cx).control();
    let mode = |code| {
        state_of(control, data.capabilities.power_state_count, code)
            .map(|index| Request::ApplyPowerMode { index })
            .ok_or(NOT_LEARNED)
    };
    match choice {
        SimpleChoice::Quiet => mode(QUIET),
        SimpleChoice::Balanced => mode(BALANCED),
        SimpleChoice::MaximumFans if control.return_mode().is_none() => Err(NO_WAY_BACK),
        SimpleChoice::MaximumFans => {
            flat_out(data.snapshot.fans.len(), &data.snapshot.temperatures)
                .map(Request::ApplyCurves)
                .ok_or(NO_READING)
        }
        // Opens the rest of the page; it applies nothing.
        SimpleChoice::Custom => Ok(Request::Refresh),
    }
}

/// "CPU 54 °C · GPU 49 °C · Fans 2400 RPM".
fn summary(data: &Data) -> String {
    let temperatures = &data.snapshot.temperatures;
    let mut parts: Vec<String> = featured_sensors(temperatures)
        .into_iter()
        .flatten()
        .filter_map(|featured| {
            let label = match featured.kind {
                SensorKind::Processor => "CPU",
                SensorKind::Graphics => "GPU",
                SensorKind::Other => return None,
            };
            let degrees = temperatures.get(featured.index)?.degrees()?;
            Some(format!("{label} {degrees:.0} °C"))
        })
        .collect();
    let fans = data.snapshot.fans.iter();
    let fastest = fans.filter_map(|fan| fan.rpm.map(|rpm| rpm.get())).max();
    parts.extend(fastest.map(|rpm| format!("Fans up to {rpm} RPM")));
    parts.join("  ·  ")
}

impl Page {
    pub(super) fn simple_top(
        &mut self,
        data: &Data,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let code = data.snapshot.power_mode.as_ref().map(|mode| mode.raw);
        let service = service::state(cx);
        let selected = in_force(service.read(cx).control(), code);
        let now = selected.map_or_else(
            || {
                code.map_or_else(
                    || "--".to_owned(),
                    |code| PowerModeOption::from_raw(code).plain_name.to_string(),
                )
            },
            |choice| choice.name().to_owned(),
        );
        let reasons = SimpleChoice::ALL.map(|choice| request_for(choice, data, cx).err());
        let page = cx.entity();
        let cards = simple_choices(
            selected,
            |choice| reasons[choice as usize].map(SharedString::from),
            move |choice, window, cx| {
                page.update(cx, |page, cx| page.pick(choice, window, cx));
            },
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(summary(data))
            .child(cards)
            .child(format!("Now: {now}"))
    }

    /// One press, one confirmation. With control off it also turns it on.
    fn pick(&mut self, choice: SimpleChoice, window: &mut Window, cx: &mut Context<Self>) {
        if choice == SimpleChoice::Custom {
            self.custom_open = !self.custom_open;
            cx.notify();
            return;
        }
        let Some(data) = self.data.clone() else {
            return;
        };
        let Cooling { on, busy, .. } = cooling(cx);
        if busy || request_for(choice, &data, cx).is_err() {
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
        if !on {
            lines.push(HANDS_BACK.into());
        }
        let confirmation = Confirmation {
            title: title.into(),
            changes: lines,
            action: action.into(),
            destructive: false,
        };
        let apply = move |_: &mut Window, cx: &mut App| {
            if !on {
                service::send(Request::EnableControl, cx);
            }
            if let Ok(request) = request_for(choice, &data, cx) {
                service::send(request, cx);
            }
        };
        confirm(confirmation, apply, window, cx);
    }
}
