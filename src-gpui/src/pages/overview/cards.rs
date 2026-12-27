//! The cooling and lighting summary cards, each with a link to its tab.

use alien_core::LightingInventory;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{Action, AnyElement, App, Context, SharedString, div};

use super::Page;
use super::data::{Problem, Thermal, fan_name, fan_text};
use crate::app::{ShowFans, ShowLighting};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::meter::{Level, meter};
use crate::components::power_mode::PowerModeOption;
use crate::theme::size::*;

const LIGHTING_UNSAFE: &str = "Lighting is unavailable. It cannot be read on this computer \
                               without risking a change to the lights.";

impl Page {
    pub(super) fn cooling_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self
            .missing_thermal("retry-cooling", cx)
            .unwrap_or_else(|| match self.thermal() {
                Some(Ok(read)) => CardState::Ready(cooling_summary(read, cx)),
                _ => CardState::Loading,
            });
        card("Cooling", state, cx)
    }

    pub(super) fn lighting_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lighting = self.reading.as_ref().map(|reading| &reading.lighting);
        let state = match lighting {
            None => CardState::Loading,
            Some(Ok(inventory)) => CardState::Ready(lighting_summary(inventory, cx)),
            Some(Err(Problem::NoDevice)) => CardState::Ready(
                div()
                    .flex()
                    .items_center()
                    .gap(SPACE_3)
                    .child(div().flex_1().child("No lights found"))
                    .child(self.retry_button("detect-lights", "Detect", cx))
                    .into_any_element(),
            ),
            Some(Err(Problem::LightingUnsafe)) => CardState::Empty(LIGHTING_UNSAFE.into()),
            Some(Err(_)) => CardState::Error {
                message: "Lighting could not be read".into(),
                retry: self.retry_button("retry-lighting", "Retry", cx),
            },
        };
        card("Lighting", state, cx)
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
    let g_mode = match (read.capabilities.g_mode, snapshot.g_mode) {
        (false, _) => "Not supported",
        (true, Some(true)) => "On",
        (true, Some(false)) => "Off",
        (true, None) => "--",
    };
    let fans = snapshot.fans.iter().map(|fan| {
        let name = fan_name(fan);
        match fan.percent_of_max() {
            Some(percent) => meter(
                SharedString::from(format!("overview-fan-{}", fan.index)),
                name,
                fan_text(fan),
                Some(percent.min(100) as f32),
                Level::Normal,
                cx,
            )
            .into_any_element(),
            None => fact(name, fan_text(fan), cx).into_any_element(),
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(SPACE_3)
        .child(fact("Power mode", mode, cx))
        .child(fact("G-Mode", g_mode.to_owned(), cx))
        .children(fans.collect::<Vec<_>>())
        .child(
            div()
                .flex()
                .justify_end()
                .child(tab_link("open-fans", "Open Fans", ShowFans, cx)),
        )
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

/// A button that opens another tab. It only dispatches the shell's action.
fn tab_link(
    id: &'static str,
    label: &'static str,
    action: impl Action + Clone,
    cx: &App,
) -> impl IntoElement {
    secondary_button(id, label, cx)
        .icon(Icon::new(IconName::ArrowRight))
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

/// On/off, brightness and effects are not part of what the backend can read,
/// so they show "--".
fn lighting_summary(inventory: &LightingInventory, cx: &mut App) -> AnyElement {
    let facts = [
        ("Lights", "--".to_owned()),
        ("Brightness", "--".to_owned()),
        ("Effects", "--".to_owned()),
        ("Devices", inventory.devices.len().to_string()),
    ];
    let grid = div()
        .grid()
        .grid_cols(2)
        .gap_x(SPACE_4)
        .children(facts.map(|(label, value)| fact(label, value, cx)));
    div()
        .flex()
        .items_end()
        .gap(SPACE_3)
        .child(div().flex_1().child(grid))
        .child(tab_link("open-lighting", "Open Lighting", ShowLighting, cx))
        .into_any_element()
}
