//! "Use this profile": the button, the question before it and how it went.

use alien_core::Profile;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, SharedString, Window, div};

use super::Page;
use super::apply_words::{confirm_line, result_line};
use super::detail::{column, note, row, section};
use crate::choice_panel::{boost_problem, forget_press, set_up_power_modes, setting_up_helps};
use crate::components::button::secondary_button;
use crate::components::confirm::{Confirmation, confirm};
use crate::components::explain::explain;
use crate::components::explanations::profiles as texts;
use crate::service::{
    self, FULL_GAMING_CPU_NOTE, Forecast, NO_WAY_BACK, NOT_LEARNED, PartForecast, PartResult,
    Phase, ProfileApply, Request,
};

const USE: &str = "Use this profile";
const SET_UP: &str = "Set up power modes";
const BUSY: &str = "Wait until the change now being written is done.";
/// The same promise the Fans cards make when they turn control on.
const HANDS_BACK: &str = "Turning control off or exiting the app gives the fans back to the \
                          computer, and says so if it cannot.";

/// A confirmed press that is not over yet, or that never got sent.
#[derive(Default)]
pub(super) struct Using {
    /// The profile to use once control is on.
    waiting: Option<String>,
    /// Why the latest press sent nothing.
    problem: Option<String>,
    was_on: bool,
    /// Control went off after the latest use, so its successes are old news.
    ended: bool,
}

impl Using {
    pub(super) fn forget_problem(&mut self) {
        self.problem = None;
    }
}

impl Page {
    pub(super) fn use_section(
        &self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let service = service::state(cx);
        let service = service.read(cx);
        let locked = service.profile_forecast(&profile.name).err();
        let running = service.applying().is_some() || self.using.waiting.is_some();
        let busy = running || service.control().in_flight();
        let set_up = locked
            .as_deref()
            .is_some_and(|reason| set_up_helps(reason, cx));
        let lines = self.shown_result(&profile.name, cx);
        let problem = self.using.problem.clone();

        let label = if running { "Using it..." } else { USE };
        let button = secondary_button("profile-use", label, cx)
            .primary()
            .debug_selector(|| "profile-use".into())
            .disabled(busy || locked.is_some())
            .on_click(cx.listener(|page, _, window, cx| page.press_use(window, cx)));
        let button = explain("explain-use", USE, texts::USE_PROFILE, button).above();
        let line = row()
            .child(button)
            .children(
                locked
                    .as_deref()
                    .map(|reason| note(reason.to_owned(), cx).into_any_element()),
            )
            .children(set_up.then(|| set_up_button(cx)));
        let line = self.revealed("reveal-use", line, window, cx);

        let theme = cx.theme();
        let (plain, warning) = (theme.foreground, theme.warning);
        let lines = lines.into_iter().chain(problem.map(|why| (why, false)));
        let lines = lines.map(|(text, fine)| {
            let colour = if fine { plain } else { warning };
            div().text_color(colour).child(SharedString::from(text))
        });
        section("On this computer", column().child(line).children(lines), cx)
    }

    /// The lines about the latest use of the profile `name`.
    pub(super) fn shown_result(&self, name: &str, cx: &App) -> Vec<(String, bool)> {
        let service = service::state(cx);
        let service = service.read(cx);
        let last = service.last_profile_apply();
        let last = last.filter(|last| last.name == name);
        let mut lines = last.map_or_else(Vec::new, result_lines);
        let boost = last
            .filter(|last| last.cpu_boost == PartResult::Nothing)
            .and_then(|_| boost_problem(service.control()));
        lines.extend(boost.map(|problem| (problem, false)));
        // As under the cards: a success is over with control, a failure is not.
        if self.using.ended {
            lines.retain(|(_, fine)| !fine);
        }
        lines
    }

    /// One press, one question. With control off it also turns it on.
    pub(super) fn press_use(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A name still in the field is the name the user means.
        if !self.rename(window, cx) {
            return;
        }
        let name = self.selected.clone();
        let Some((forecast, on)) = ready(&name, cx) else {
            return;
        };
        let parts = [
            confirm_line("Power mode", &forecast.power_mode),
            confirm_line("Fans", &forecast.fans),
            confirm_line("CPU boost", &forecast.cpu_boost),
        ];
        let mut changes: Vec<SharedString> = parts.into_iter().flatten().map(Into::into).collect();
        if matches!(forecast.cpu_boost, PartForecast::Write(_)) {
            changes.push(FULL_GAMING_CPU_NOTE.into());
        }
        let (title, action) = if on {
            (format!("Use {name}?"), format!("Use {name}"))
        } else {
            changes.push(HANDS_BACK.into());
            let title = format!("Turn control on and use {name}?");
            (title, format!("Turn on and use {name}"))
        };
        let confirmation = Confirmation {
            title: title.into(),
            changes,
            action: action.into(),
            destructive: false,
        };
        let page = cx.entity();
        let apply = move |_: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| page.confirmed_use(name.clone(), cx));
        };
        confirm(confirmation, apply, window, cx);
    }

    /// Asks again, because things may have changed while the question was open.
    pub(super) fn confirmed_use(&mut self, name: String, cx: &mut Context<Self>) {
        let Some((_, on)) = ready(&name, cx) else {
            let service = service::state(cx);
            let why = service.read(cx).profile_forecast(&name).err();
            let why = why.unwrap_or_else(|| BUSY.to_owned());
            self.using.problem = Some(format!("{name} was not used. {why}"));
            cx.notify();
            return;
        };
        self.using.problem = None;
        self.using.ended = false;
        forget_press(cx);
        service::send(Request::ForgetLastWrite, cx);
        if on {
            service::send(Request::ApplyProfile { name }, cx);
        } else {
            self.using.waiting = Some(name);
            service::send(Request::EnableControl, cx);
        }
        cx.notify();
    }

    pub(super) fn forget_result_when_off(&mut self, cx: &App) {
        let service = service::state(cx);
        let control = service.read(cx).control();
        if control.phase() == Phase::On {
            self.using.was_on = true;
        } else if control.phase() == Phase::Off && !control.in_flight() {
            self.using.ended |= std::mem::take(&mut self.using.was_on);
        }
    }

    /// Sends a press that waited for control, or says why it was dropped.
    pub(super) fn send_waiting_use(&mut self, cx: &mut Context<Self>) {
        let service = service::state(cx);
        let control = service.read(cx).control();
        if control.in_flight() {
            return;
        }
        let on = control.phase() == Phase::On;
        let why = control.start_problem().map(|problem| format!(" {problem}"));
        let Some(name) = self.using.waiting.take() else {
            return;
        };
        if on {
            service::send(Request::ApplyProfile { name }, cx);
        } else {
            let why = why.unwrap_or_default();
            self.using.problem = Some(format!("{name} was not used.{why}"));
        }
    }
}

/// Refused only until the power modes have been used once.
fn set_up_helps(reason: &str, cx: &App) -> bool {
    let not_learned = reason == NOT_LEARNED;
    (not_learned || reason == NO_WAY_BACK) && setting_up_helps(not_learned, cx)
}

fn set_up_button(cx: &App) -> AnyElement {
    let button = secondary_button("profile-set-up", SET_UP, cx)
        .debug_selector(|| "profile-set-up".into())
        .on_click(|_, window, cx| set_up_power_modes(window, cx));
    explain("explain-set-up", SET_UP, texts::SET_UP_MODES, button)
        .above()
        .into_any_element()
}

/// The forecast, and whether control is already on. `None` while locked.
fn ready(name: &str, cx: &mut App) -> Option<(Forecast, bool)> {
    let service = service::state(cx);
    let service = service.read(cx);
    let forecast = service.profile_forecast(name).ok()?;
    let control = service.control();
    let free = service.applying().is_none() && !control.in_flight();
    free.then(|| (forecast, control.phase() == Phase::On))
}

fn result_lines(last: &ProfileApply) -> Vec<(String, bool)> {
    let parts = [
        result_line("Power mode", &last.power_mode),
        result_line("Fans", &last.fans),
        result_line("CPU boost", &last.cpu_boost),
    ];
    parts.into_iter().flatten().collect()
}
