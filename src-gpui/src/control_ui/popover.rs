//! The status pill and the popover it opens.

use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme as _, Disableable as _};
use gpui_kit::prelude::*;
use gpui_kit::{Anchor, Context, IntoElement, div, px};

use super::{ControlUi, enable};
use crate::components::button::secondary_button;
use crate::components::status_pill::{ControlState, Domains, status_pill};
use crate::service::{self, Phase, Request};
use crate::theme::size::*;

const WIDTH: gpui_kit::Pixels = px(280.);

fn pill_state(phase: Phase) -> ControlState {
    match phase {
        Phase::Off => ControlState::Off,
        Phase::Starting => ControlState::Starting,
        Phase::On => ControlState::Enabled(Domains {
            cooling: true,
            ..Domains::default()
        }),
        Phase::Stopping => ControlState::Stopping,
        Phase::StuckInManual { .. } => ControlState::Stuck,
    }
}

impl ControlUi {
    pub fn pill(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let phase = service::state(cx).read(cx).control().phase();
        let ui = cx.entity();
        let toggled = ui.clone();
        Popover::new("control-popover")
            .anchor(Anchor::BottomRight)
            .open(self.popover_open)
            .on_open_change(move |open, _, cx| {
                toggled.update(cx, |ui, cx| ui.set_popover(*open, cx));
            })
            .trigger(status_pill(pill_state(phase), cx))
            .content(move |_, _, cx| ui.update(cx, |ui, cx| ui.popover(cx).into_any_element()))
    }

    fn popover(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let service = service::state(cx);
        let control = service.read(cx).control();
        let phase = control.phase();
        let busy = control.in_flight();
        // Offered whenever something may be left to undo, also after a failure.
        let can_turn_off = phase != Phase::Off
            || control.start_problem().is_some()
            || control.disable_result().is_some_and(Result::is_err);
        let sentence = match phase {
            Phase::Off => "Fan control is off. The app does not change fans or power mode.",
            Phase::Starting => "Turning cooling control on.",
            Phase::On => "Cooling control is on for this session.",
            Phase::Stopping => "Turning cooling control off.",
            Phase::StuckInManual { .. } => "Manual fan mode could not be left.",
        };
        let blocked = service.read(cx).turn_on_blocked();
        let problem = blocked
            .or_else(|| control.start_problem())
            .map(str::to_owned);
        div()
            .w(WIDTH)
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(sentence)
            .children(problem.map(|problem| div().text_color(cx.theme().danger).child(problem)))
            .when(phase == Phase::Off, |content| {
                content.child(
                    secondary_button("enable-cooling", "Turn control on", cx)
                        .disabled(busy || blocked.is_some())
                        .on_click(cx.listener(|ui, _, window, cx| {
                            ui.set_popover(false, cx);
                            enable::open(window, cx);
                        })),
                )
            })
            .when(can_turn_off, |content| {
                content.child(
                    secondary_button("disable-cooling", "Turn control off", cx).on_click(
                        cx.listener(|ui, _, _, cx| {
                            ui.set_popover(false, cx);
                            service::send(Request::DisableControl, cx);
                        }),
                    ),
                )
            })
    }
}
