//! What the panel shows: the cards, the mode the computer is in and the result.

use alien_core::{CurveData, PowerMode};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, IntoElement, SharedString, Window, div};

use super::request::{
    NO_WAY_BACK, NO_WAY_BACK_YET, NOT_LEARNED, in_force, learned_codes, request_for,
};
use super::{ChoicePanel, set_up_power_modes};
use crate::components::button::secondary_button;
use crate::components::explain::explain;
use crate::components::explanations::choices as texts;
use crate::components::power_mode::{PowerModeOption, compact_ratings, mode_explanation};
use crate::components::simple_choices::{
    BALANCED, Blocked, QUIET, Shown, SimpleChoice, simple_choices,
};
use crate::service::{self, Phase};
use crate::theme::size::*;

/// The one line while a card waits for a power mode to be set up.
const SET_EACH: &str = "This app does not know all power modes of this laptop yet. \
                        Set each one once, then these cards work.";
const THEN_WITH_CONTROL_OFF: &str = "Turn control on, then set them up.";
/// What such a card says itself.
const NOT_SET_UP: &str = "Not set up yet.";
const TO_LEAVE: &str = "To leave, turn control off. If the fans stay loud, press the G-Mode key on \
                        the keyboard.";
/// Says that there is one, not that it runs.
const SAVED_CURVE: &str = "You have a saved fan curve, not in use.";

/// A curve of the user's own is saved and is not what the computer is doing.
fn saved_curve_note(cx: &App) -> Option<&'static str> {
    let service = service::state(cx);
    let service = service.read(cx);
    let control = service.control();
    let running = control.curves_running() && !control.fans_at_full();
    let curves = service.config().config().shared_fans.curves();
    let saved = curves
        .iter()
        .any(|saved| matches!(saved.curve, CurveData::Usable(_)));
    (saved && !running).then_some(SAVED_CURVE)
}

/// Then what the computer does now is not known from here.
fn reading_is_old(cx: &App) -> bool {
    let service = service::state(cx);
    let service = service.read(cx);
    !service.config().config().settings.monitoring.enabled || service.old_reading_age().is_some()
}

fn mode_code(cx: &App) -> Option<u8> {
    let service = service::state(cx);
    let snapshot = service.read(cx).telemetry().snapshot()?;
    snapshot.power_mode.as_ref().map(|mode| mode.raw)
}

/// The choice in force on the computer. `None` while the reading is too old to
/// say.
pub(crate) fn choice_in_force(cx: &App) -> Option<SimpleChoice> {
    if reading_is_old(cx) {
        return None;
    }
    let code = mode_code(cx);
    let service = service::state(cx);
    in_force(service.read(cx).control(), code, g_mode_on(cx))
}

fn g_mode_on(cx: &App) -> bool {
    let service = service::state(cx);
    let snapshot = service.read(cx).telemetry().snapshot();
    snapshot.is_some_and(|snapshot| snapshot.g_mode == Some(true))
}

impl ChoicePanel {
    pub(crate) fn selected_choice(&self, cx: &App) -> Option<SimpleChoice> {
        choice_in_force(cx)
    }

    /// "Now: ...", also for a mode that is none of the four.
    pub(crate) fn now(&self, cx: &App) -> String {
        if reading_is_old(cx) {
            return "Now: not known, the last reading is old".to_owned();
        }
        let now = self.selected_choice(cx).map_or_else(
            || {
                mode_code(cx).map_or_else(
                    || "--".to_owned(),
                    |raw| PowerModeOption::from_raw(raw).plain_name.to_string(),
                )
            },
            |choice| choice.name().to_owned(),
        );
        if only_control_off_leaves(cx) {
            return format!("Now: {now}. {TO_LEAVE}");
        }
        format!("Now: {now}")
    }
}

/// The mode the computer is in, if the reading can be trusted to name it.
fn trusted_code(cx: &App) -> Option<u8> {
    mode_code(cx).filter(|_| !reading_is_old(cx) && !g_mode_on(cx))
}

/// Whether setting up power modes can help where something is refused for a
/// mode that was never used, or else for want of a mode to go back to. Another
/// page asks this with its own words for the two.
pub(crate) fn setting_up_helps(not_learned: bool, cx: &App) -> bool {
    let why = if not_learned {
        NOT_LEARNED
    } else {
        NO_WAY_BACK
    };
    let possible = service::state(cx).read(cx).cannot_turn_on().is_none();
    possible && waits_for_setup(why, &learned_codes(cx), trusted_code(cx))
}

/// Whether a card refused for `why` is off only until power modes are set up.
/// `present` is the mode the computer is in, if that can be trusted. A way back
/// is missing for this reason only while that very mode is still unlearned.
fn waits_for_setup(why: &str, learned: &[Option<u8>], present: Option<u8>) -> bool {
    let unknown = learned.contains(&None);
    if why == NOT_LEARNED {
        return unknown;
    }
    (why == NO_WAY_BACK || why == NO_WAY_BACK_YET)
        && unknown
        && present.is_some_and(|code| PowerMode::is_normal(code) && !learned.contains(&Some(code)))
}

/// Full Gaming with control on, and neither power mode to go back to is known
/// yet, so no card leads out of it. A write that is running does not count.
fn only_control_off_leaves(cx: &App) -> bool {
    let on = service::state(cx).read(cx).control().phase() == Phase::On;
    let learned = learned_codes(cx);
    let unlearned = |code| !learned.contains(&Some(code));
    on && g_mode_on(cx) && unlearned(QUIET) && unlearned(BALANCED)
}

/// What a locked card shows of `why`. `said_off`: the page's banner has it.
/// `waiting`: the line under the cards has it, and the card of the mode in use
/// says only that it is in use.
fn blocked(why: SharedString, said_off: bool, waiting: bool, in_use: bool) -> Blocked {
    if said_off || (waiting && in_use) {
        Blocked::SaidElsewhere
    } else if waiting {
        Blocked::Because(NOT_SET_UP.into())
    } else {
        Blocked::Because(why)
    }
}

/// The mode of a reading that can still be trusted. G-Mode, while on, is the
/// mode whatever code is read beside it.
pub(super) fn present_mode(cx: &App) -> Option<PowerModeOption> {
    let code = if g_mode_on(cx) {
        Some(PowerMode::G_MODE_RAW)
    } else {
        mode_code(cx)
    };
    code.filter(|_| !reading_is_old(cx))
        .map(PowerModeOption::from_raw)
}

/// The "Now:" line, which explains the mode, and the ratings of that mode.
/// Curves have no estimate, whatever the last reading says, unless G-Mode has
/// taken the fans from them.
fn mode_lines(now: String, cx: &App) -> impl IntoElement + use<> {
    let mode = present_mode(cx);
    let curves_run = service::state(cx).read(cx).control().curves_running();
    let ratings = mode
        .as_ref()
        .filter(|_| !curves_run || g_mode_on(cx))
        .and_then(|mode| compact_ratings(mode, cx));
    let line = match &mode {
        Some(mode) => explain(
            "explain-mode",
            now.clone(),
            mode_explanation(mode),
            div().child(now),
        )
        .tab_stop()
        .above()
        .into_any_element(),
        None => div().child(now).into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .gap(SPACE_2)
        .child(line)
        .children(ratings)
}

impl Render for ChoicePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let reasons = SimpleChoice::ALL.map(|choice| request_for(choice, cx).and_then(Result::err));
        // The cards that are off only until the modes are set up. One line
        // under the row says how, for all of them.
        let learned = learned_codes(cx);
        let present = trusted_code(cx);
        let waiting = reasons.each_ref().map(|why| {
            why.as_ref()
                .is_some_and(|why| waits_for_setup(why, &learned, present))
        });
        let set_up = waiting.contains(&true);
        // Where control can never be turned on, that is all there is to say.
        let never = service::state(cx).read(cx).cannot_turn_on();
        // The page's banner says it once for all three.
        let off = service::state(cx).read(cx).turn_on_blocked();
        let on = service::state(cx).read(cx).control().phase() == Phase::On;
        let panel = cx.entity();
        let shown = Shown {
            selected: self.selected_choice(cx),
            custom_open: self.custom_open,
        };
        let cards = simple_choices(
            shown,
            |choice| {
                let why = reasons[choice as usize].clone()?;
                let said_off = off.is_some_and(|off| why == off);
                let in_use = shown.selected == Some(choice);
                let waiting = waiting[choice as usize];
                let said = said_off || (waiting && never.is_some());
                Some(blocked(why, said, waiting, in_use))
            },
            saved_curve_note(cx),
            move |choice, window, cx| {
                panel.update(cx, |panel, cx| panel.pick(choice, window, cx));
            },
            cx,
        );
        let explanation = set_up.then(|| {
            let line = match never {
                Some(why) => why.to_owned(),
                None if on => SET_EACH.to_owned(),
                None => format!("{SET_EACH} {THEN_WITH_CONTROL_OFF}"),
            };
            let button = never.is_none().then(|| {
                let button = secondary_button("set-up-modes", "Set up power modes", cx)
                    .on_click(|_, window, cx| set_up_power_modes(window, cx));
                let button = explain(
                    "explain-set-up-modes",
                    "Set up power modes",
                    texts::SET_UP_MODES,
                    button,
                );
                div().debug_selector(|| "set-up-modes".into()).child(button)
            });
            div()
                .debug_selector(|| "modes-hint".into())
                .flex()
                .flex_wrap()
                .items_center()
                .gap(SPACE_3)
                .child(div().child(line))
                .children(button)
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
            .child(cards)
            .children(explanation)
            .child(mode_lines(self.now(cx), cx))
            .children(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: u8 = 163;
    const BALANCED: u8 = 160;

    #[test]
    fn the_card_in_use_does_not_also_say_it_is_not_set_up() {
        let why = || SharedString::from(NOT_LEARNED);

        let waiting = Blocked::Because(NOT_SET_UP.into());
        assert_eq!(blocked(why(), false, true, false), waiting);
        assert_eq!(blocked(why(), false, true, true), Blocked::SaidElsewhere);
        // Any other reason is still said on the card in use.
        let other = Blocked::Because(why());
        assert_eq!(blocked(why(), false, false, true), other);
    }

    #[test]
    fn a_mode_card_waits_only_while_a_mode_is_unknown() {
        assert!(waits_for_setup(NOT_LEARNED, &[None, None], None));
        assert!(!waits_for_setup(NOT_LEARNED, &[Some(QUIET)], None));
        assert!(!waits_for_setup("Busy.", &[None], Some(BALANCED)));
    }

    #[test]
    fn a_missing_way_back_waits_only_if_the_present_mode_is_the_unlearned_one() {
        let learned = [Some(QUIET), None];
        let waits = |present| waits_for_setup(NO_WAY_BACK_YET, &learned, present);

        assert!(waits(Some(BALANCED)));
        // Learned already, not to be trusted, or no mode to go back to.
        assert!(!waits(Some(QUIET)));
        assert!(!waits(None));
        assert!(!waits(Some(PowerMode::G_MODE_RAW)));
    }
}
