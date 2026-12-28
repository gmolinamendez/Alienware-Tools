//! The top of the page: how the computer is doing, the four choices and what
//! is in force. Everything else opens under "Custom".

use alien_core::{SensorKind, featured_sensors};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, SharedString, Window, div};

use super::apply::{Cooling, cooling};
use super::maximum::flat_out;
use super::{Data, Page};
use crate::components::button::secondary_button;
use crate::components::confirm::{Confirmation, confirm};
use crate::components::power_mode::PowerModeOption;
use crate::components::simple_choices::{Blocked, Shown, SimpleChoice, simple_choices};
use crate::control_ui::{written, written_as};
use crate::service::{self, Control, Phase, Request, Setting, WriteOutcome};
use crate::theme::size::*;

/// The firmware's codes for the two named choices.
const QUIET: u8 = 163;
const BALANCED: u8 = 160;

const NOT_LEARNED: &str = "Not known yet. In Custom, use each power mode once.";
const NEITHER_LEARNED: &str = "The app does not know yet how to switch to Quiet or Balanced. In \
                               Custom, use each power mode once.";
const NO_WAY_BACK: &str = "First apply a power mode in Custom, so there is one to go back to.";
const NO_READING: &str = "No temperature sensor has a reading.";
const HANDS_BACK: &str = "Turning control off or closing the app gives the fans back to the \
                          computer, and says so if it cannot.";

/// What the computer is doing, read from it and never from the last press.
fn in_force(control: &Control, code: Option<u8>) -> Option<SimpleChoice> {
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

/// What a press on `choice` writes.
fn setting_of(choice: SimpleChoice) -> Option<Setting> {
    match choice {
        SimpleChoice::Quiet | SimpleChoice::Balanced => Some(Setting::PowerMode),
        SimpleChoice::MaximumFans => Some(Setting::Curves),
        SimpleChoice::Custom => None,
    }
}

/// The power state that leads to `code`, if it has been seen to.
fn state_of(control: &Control, count: usize, code: u8) -> Option<usize> {
    (1..count).find(|&index| control.mode_code(index) == Some(code))
}

/// What a press on `choice` would send, or why it cannot be used. `None` for
/// Custom, which only opens the rest of the page.
pub(super) fn request_for(
    choice: SimpleChoice,
    data: &Data,
    cx: &App,
) -> Option<Result<Request, &'static str>> {
    let service = service::state(cx);
    let control = service.read(cx).control();
    let mode = |code| {
        state_of(control, data.capabilities.power_state_count, code)
            .map(|index| Request::ApplyPowerMode { index })
            .ok_or(NOT_LEARNED)
    };
    let full = || {
        let curves = flat_out(data.snapshot.fans.len(), &data.snapshot.temperatures);
        let curves = curves.ok_or(NO_READING)?;
        control.return_mode().ok_or(NO_WAY_BACK)?;
        Ok(Request::ApplyCurves(curves))
    };
    match choice {
        SimpleChoice::Quiet => Some(mode(QUIET)),
        SimpleChoice::Balanced => Some(mode(BALANCED)),
        SimpleChoice::MaximumFans => Some(full()),
        SimpleChoice::Custom => None,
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
    /// The choice in force on the computer.
    pub(super) fn selected_choice(&self, cx: &App) -> Option<SimpleChoice> {
        let code = self.data.as_ref()?.snapshot.power_mode.as_ref();
        let service = service::state(cx);
        in_force(service.read(cx).control(), code.map(|mode| mode.raw))
    }

    /// How the latest power mode or curve write went, shown under the cards
    /// while "Custom", which says it beside its controls, is closed.
    pub(super) fn result_below_cards(&self, cx: &App) -> Option<(String, bool)> {
        if self.custom_open {
            return None;
        }
        let service = service::state(cx);
        let write = service.read(cx).control().last_write()?;
        let name = self
            .pressed
            .filter(|choice| setting_of(*choice) == Some(write.setting));
        matches!(write.setting, Setting::PowerMode | Setting::Curves).then(|| {
            let confirmed = matches!(write.outcome, WriteOutcome::Confirmed);
            let text = name.map_or_else(|| written(write), |name| written_as(write, name.name()));
            (text, confirmed)
        })
    }

    pub(super) fn simple_top(
        &mut self,
        data: &Data,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = self.selected_choice(cx);
        let now = selected.map_or_else(
            || {
                data.snapshot.power_mode.as_ref().map_or_else(
                    || "--".to_owned(),
                    |mode| PowerModeOption::from_raw(mode.raw).plain_name.to_string(),
                )
            },
            |choice| choice.name().to_owned(),
        );
        let reasons =
            SimpleChoice::ALL.map(|choice| request_for(choice, data, cx).and_then(Result::err));
        // One line under the row instead of the same text on two cards.
        let neither = reasons[..2] == [Some(NOT_LEARNED); 2];
        let page = cx.entity();
        let shown = Shown {
            selected,
            custom_open: self.custom_open,
        };
        let cards = simple_choices(
            shown,
            |choice| {
                let why = reasons[choice as usize]?;
                Some(if neither && why == NOT_LEARNED {
                    Blocked::SaidElsewhere
                } else {
                    Blocked::Because(why.into())
                })
            },
            move |choice, window, cx| {
                page.update(cx, |page, cx| page.pick(choice, window, cx));
            },
            cx,
        );
        let open = secondary_button("open-custom", "Open Custom", cx).on_click(cx.listener(
            |page, _, _, cx| {
                page.custom_open = true;
                page.pressed = None;
                cx.notify();
            },
        ));
        let explanation = neither.then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(SPACE_3)
                .child(div().child(NEITHER_LEARNED))
                .when(!self.custom_open, |line| line.child(open))
        });
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let result = self.result_below_cards(cx).map(|(text, confirmed)| {
            let color = if confirmed { muted } else { warning };
            div().text_color(color).child(text)
        });
        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(summary(data))
            .child(cards)
            .children(explanation)
            .child(format!("Now: {now}"))
            .children(result)
    }

    /// One press, one confirmation. With control off it also turns it on.
    pub(super) fn pick(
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
        let Some(data) = self.data.clone() else {
            return;
        };
        let Cooling {
            on,
            busy,
            curves_running,
            ..
        } = cooling(cx);
        if busy || !matches!(request_for(choice, &data, cx), Some(Ok(_))) {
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
        let page = cx.entity();
        let apply = move |_: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| {
                if on {
                    page.send_choice(choice, cx);
                } else {
                    // Sent once control is on, so that a start which fails
                    // asks for nothing more and keeps its reason.
                    page.pending = Some(choice);
                    service::send(Request::EnableControl, cx);
                }
            });
        };
        confirm(confirmation, apply, window, cx);
    }

    fn send_choice(&mut self, choice: SimpleChoice, cx: &mut App) {
        let Some(data) = self.data.clone() else {
            return;
        };
        if let Some(Ok(request)) = request_for(choice, &data, cx) {
            self.pressed = Some(choice);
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
}
