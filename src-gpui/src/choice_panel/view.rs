//! What the panel shows: the cards, the mode the computer is in and the result.

use alien_core::CurveData;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, IntoElement, Window, div};

use super::ChoicePanel;
use super::request::{NO_WAY_BACK, NO_WAY_BACK_YET, NOT_LEARNED, in_force, request_for};
use crate::components::button::secondary_button;
use crate::components::power_mode::PowerModeOption;
use crate::components::simple_choices::{Blocked, Shown, SimpleChoice, simple_choices};
use crate::service::{self, Phase};
use crate::theme::size::*;

/// The one hint while the app knows neither mode. It starts with what to press.
const TURN_ON_FIRST: &str =
    "Turn control on first. Then open Custom and apply each power mode once.";
const APPLY_EACH: &str = "Open Custom and apply each power mode once.";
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

impl ChoicePanel {
    /// The choice in force on the computer.
    pub(crate) fn selected_choice(&self, cx: &App) -> Option<SimpleChoice> {
        if reading_is_old(cx) {
            return None;
        }
        let code = mode_code(cx);
        let service = service::state(cx);
        in_force(service.read(cx).control(), code)
    }

    /// "Now: ...", also for a mode that is none of the four.
    fn now(&self, cx: &App) -> String {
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
        format!("Now: {now}")
    }
}

impl Render for ChoicePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let reasons = SimpleChoice::ALL.map(|choice| request_for(choice, cx).and_then(Result::err));
        // One line under the row instead of the same text on two cards.
        let neither = reasons[..2] == [Some(NOT_LEARNED); 2];
        // The line then covers the way back too, so that there is one hint.
        let said = |why| why == NOT_LEARNED || why == NO_WAY_BACK || why == NO_WAY_BACK_YET;
        let on = service::state(cx).read(cx).control().phase() == Phase::On;
        let panel = cx.entity();
        let shown = Shown {
            selected: self.selected_choice(cx),
            custom_open: self.custom_open,
        };
        let cards = simple_choices(
            shown,
            |choice| {
                let why = reasons[choice as usize]?;
                Some(if neither && said(why) {
                    Blocked::SaidElsewhere
                } else {
                    Blocked::Because(why.into())
                })
            },
            saved_curve_note(cx),
            move |choice, window, cx| {
                panel.update(cx, |panel, cx| panel.pick(choice, window, cx));
            },
            cx,
        );
        let open = secondary_button("open-custom", "Open Custom", cx).on_click(cx.listener(
            |panel, _, _, cx| {
                panel.pressed = None;
                panel.show_custom(cx);
            },
        ));
        let explanation = neither.then(|| {
            div()
                .debug_selector(|| "modes-hint".into())
                .flex()
                .flex_wrap()
                .items_center()
                .gap(SPACE_3)
                .child(div().child(if on { APPLY_EACH } else { TURN_ON_FIRST }))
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
            .child(cards)
            .children(explanation)
            .child(self.now(cx))
            .children(result)
    }
}
