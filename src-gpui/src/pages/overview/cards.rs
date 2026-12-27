//! The cooling and lighting summary cards, each with a link to its tab.

use alien_core::LightingInventory;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{Action, AnyElement, App, Context, SharedString, div};

use super::Page;
use super::data::{Problem, Thermal};
use crate::app::{ShowFans, ShowLighting};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::explain::{Explain, explain};
use crate::components::explanations::overview as texts;
use crate::components::meter::{Level, meter};
use crate::components::power_mode::PowerModeOption;
use crate::service::Request;
use crate::theme::size::*;

const LIGHTING_UNSAFE: &str = "Lighting is unavailable. It cannot be read on this computer \
                               without risking a change to the lights.";

impl Page {
    pub(super) fn cooling_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self
            .missing_thermal("retry-cooling", cx)
            .unwrap_or_else(|| match self.thermal() {
                Some(Ok(read)) => match &self.age {
                    Some(age) => CardState::Stale {
                        content: cooling_summary(read, cx),
                        age: age.clone().into(),
                    },
                    None => CardState::Ready(cooling_summary(read, cx)),
                },
                _ => CardState::Loading,
            });
        card("Cooling", state, cx).into_any_element()
    }

    pub(super) fn lighting_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = match &self.lighting {
            None => CardState::Loading,
            Some(Ok(inventory)) => CardState::Ready(lighting_summary(inventory, cx)),
            Some(Err(Problem::NoDevice)) => CardState::Ready(
                div()
                    .flex()
                    .items_center()
                    .gap(SPACE_3)
                    .child(div().flex_1().child("No lights found"))
                    .child(self.retry_button(
                        "detect-lights",
                        "Detect",
                        texts::DETECT_LIGHTS,
                        || Request::ReadLighting,
                        cx,
                    ))
                    .into_any_element(),
            ),
            Some(Err(Problem::LightingUnsafe)) => CardState::Empty(LIGHTING_UNSAFE.into()),
            Some(Err(_)) => CardState::Error {
                message: "Lighting could not be read".into(),
                retry: self.retry_button(
                    "retry-lighting",
                    "Retry",
                    texts::RETRY,
                    || Request::ReadLighting,
                    cx,
                ),
            },
        };
        card("Lighting", state, cx).into_any_element()
    }
}

fn cooling_summary(read: &Thermal, cx: &mut App) -> AnyElement {
    let snapshot = &read.snapshot;
    let mode = snapshot.power_mode.as_ref().map_or_else(
        || "--".to_owned(),
        |mode| {
            let option = PowerModeOption::from_raw(mode.raw);
            option.plain_name.to_string()
        },
    );
    let supported = read.capabilities.map(|known| known.g_mode);
    let g_mode = match (supported, snapshot.g_mode) {
        (Some(false), _) => "Not supported",
        (Some(true), Some(true)) => "On",
        (Some(true), Some(false)) => "Off",
        _ => "--",
    };
    let fans = snapshot.fans.iter().map(|fan| {
        let name = fan.name();
        let id = ("explain-fan", fan.index);
        let label = name.clone();
        let row = match fan.percent_of_max() {
            Some(percent) => meter(
                SharedString::from(format!("overview-fan-{}", fan.index)),
                name,
                fan.speed_text(),
                Some(percent.min(100) as f32),
                Level::Normal,
                cx,
            )
            .into_any_element(),
            None => fact(name, fan.speed_text(), cx).into_any_element(),
        };
        explain(id, label, texts::FAN, row).tab_stop()
    });
    div()
        .flex()
        .flex_col()
        .gap(SPACE_3)
        .child(explained_fact("Power mode", mode, texts::POWER_MODE, cx))
        .child(explained_fact(
            "G-Mode",
            g_mode.to_owned(),
            texts::G_MODE,
            cx,
        ))
        .children(fans.collect::<Vec<_>>())
        .child(div().flex().justify_end().child(tab_link(
            "open-fans",
            "Open Fans",
            texts::OPEN_FANS,
            ShowFans,
            cx,
        )))
        .into_any_element()
}

fn fact(label: impl Into<SharedString>, value: String, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .gap(SPACE_2)
        .child(
            div()
                .flex_1()
                .text_color(cx.theme().muted_foreground)
                .child(label.into()),
        )
        .child(value)
}

/// A fact that explains itself, and so is a tab stop.
fn explained_fact(
    label: &'static str,
    value: String,
    explanation: &'static str,
    cx: &App,
) -> Explain {
    let id = SharedString::from(format!("explain-{label}"));
    explain(id, label, explanation, fact(label, value, cx)).tab_stop()
}

/// A button that opens another tab. It only dispatches the shell's action.
fn tab_link(
    id: &'static str,
    label: &'static str,
    explanation: &'static str,
    action: impl Action + Clone,
    cx: &App,
) -> impl IntoElement {
    let button = secondary_button(id, label, cx)
        .icon(Icon::new(IconName::ArrowRight))
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx));
    explain((id, 0usize), label, explanation, button)
}

/// Only what the backend can read: on/off, brightness and effects are not.
fn lighting_summary(inventory: &LightingInventory, cx: &mut App) -> AnyElement {
    let devices = fact("Devices", inventory.devices.len().to_string(), cx);
    div()
        .flex()
        .items_end()
        .gap(SPACE_3)
        .child(div().flex_1().child(devices))
        .child(tab_link(
            "open-lighting",
            "Open Lighting",
            texts::OPEN_LIGHTING,
            ShowLighting,
            cx,
        ))
        .into_any_element()
}
