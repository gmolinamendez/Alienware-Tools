//! The mode bar and the fan and sensor lists.

use alien_core::{PowerMode, TemperatureReading};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, Selectable as _};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window, div};

use std::rc::Rc;

use super::apply::{Change, apply_button, cooling, write_line};
use super::{Data, Page, series_color};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::locked::locked_control;
use crate::components::power_mode::{PowerModeOption, Ratings};
use crate::service::{Request, Setting};
use crate::theme::size::*;

/// The backend only counts the states, so their IDs are not read.
fn state_label(index: usize) -> String {
    if index == 0 {
        PowerModeOption::from_raw(PowerMode::MANUAL_RAW)
            .plain_name
            .to_string()
    } else {
        format!("Power state {index}")
    }
}

impl Page {
    pub(super) fn mode_bar(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let snapshot = &data.snapshot;
        let current = snapshot
            .power_mode
            .as_ref()
            .map(|mode| PowerModeOption::from_raw(mode.raw));
        // A named level keeps the reported one visible beside it.
        let level = current
            .as_ref()
            .filter(|mode| matches!(mode.ratings, Ratings::Estimated(_)))
            .map(|mode| mode.original_level.clone());
        let current = current.map_or_else(|| "--".into(), |mode| mode.plain_name);
        let muted = cx.theme().muted_foreground;
        let g_mode = match snapshot.g_mode {
            Some(true) => "On",
            Some(false) => "Off",
            None => "--",
        };
        // Manual mode needs a normal mode to go back to.
        let manual_locked = self.chosen_state == Some(0) && !cooling(cx).has_return_mode;
        let stops = cooling(cx)
            .curves_running
            .then(|| "The fan curves stop.".into());
        let change = (self.chosen_state.filter(|_| !manual_locked)).map(|index| Change {
            action: "Apply power mode",
            lines: [format!("Power mode: {current} → {}", state_label(index)).into()]
                .into_iter()
                .chain(stops)
                .collect(),
            request: Rc::new(move || Request::ApplyPowerMode { index }),
        });
        let apply = if manual_locked && cooling(cx).on {
            let why = "Choose a normal power mode first.";
            locked_control("apply-mode", "Apply mode", why, window, cx).into_any_element()
        } else {
            apply_button("apply-mode", "Apply mode", change, window, cx)
        };
        let states = (0..data.capabilities.power_state_count).map(|index| {
            secondary_button(("power-state", index), state_label(index), cx)
                .selected(self.chosen_state == Some(index))
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.chosen_state = Some(index);
                    cx.notify();
                }))
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child(format!("Mode: {current}"))
            .children(level.map(|level| div().text_size(TYPE_LABEL).text_color(muted).child(level)))
            .when(data.capabilities.g_mode, |bar| {
                bar.child(format!("G-Mode: {g_mode}"))
            })
            .children(states)
            .child(apply)
            .child(self.maximum_fans(data, window, cx))
            .children(write_line(Setting::PowerMode, cx))
    }

    pub(super) fn fan_list(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let rows = data
            .snapshot
            .fans
            .iter()
            .enumerate()
            .map(|(position, fan)| {
                let select = secondary_button(("fan", position), fan.name(), cx)
                    .when(position == self.draft.fan, |button| button.primary())
                    .selected(position == self.draft.fan)
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.draft.select_fan(position);
                        page.after_edit(Ok(()), window, cx);
                    }));
                self.reveal
                    .block(("fan-row", position), window, cx)
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child(select)
                    .child(div().text_color(muted).child(fan.speed_text()))
            });
        let body = div().flex().flex_col().gap(SPACE_3).children(rows);
        card("Fans", CardState::Ready(body.into_any_element()), cx).into_any_element()
    }

    pub(super) fn sensor_list(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let sensors = &data.snapshot.temperatures;
        if sensors.is_empty() {
            let message = "No temperature sensors".into();
            return card("Sensors", CardState::Empty(message), cx).into_any_element();
        }
        let muted = cx.theme().muted_foreground;
        let rows: Vec<_> = sensors
            .iter()
            .enumerate()
            .map(|(index, sensor)| {
                let row = self.sensor_row(index, sensor, cx);
                self.reveal
                    .block(("sensor-row", index), window, cx)
                    .child(row)
            })
            .collect();
        let body = div().flex().flex_col().gap(SPACE_2).children(rows).child(
            div()
                .text_size(TYPE_LABEL)
                .text_color(muted)
                .child("Unused curves are not saved"),
        );
        card("Sensors", CardState::Ready(body.into_any_element()), cx).into_any_element()
    }

    fn sensor_row(
        &self,
        index: usize,
        sensor: &TemperatureReading,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let maximum = self.maxima.get(index).copied().flatten();
        let reading = format!("{} · max {}", degrees(sensor.degrees()), degrees(maximum));
        let drives = Checkbox::new(("drives", index))
            .checked(self.draft.is_active(index))
            .label(sensor.name.clone())
            .on_click(cx.listener(move |page, active: &bool, window, cx| {
                page.draft.set_active(index, *active);
                page.after_edit(Ok(()), window, cx);
            }));
        let editable = self.draft.is_active(index) && self.draft.sensor != Some(index);
        let edit = secondary_button(("edit", index), "Edit curve", cx).on_click(cx.listener(
            move |page, _, window, cx| {
                page.draft.sensor = Some(index);
                page.draft.point = 0;
                page.after_edit(Ok(()), window, cx);
            },
        ));
        let dot = div()
            .size(SPACE_2)
            .flex_shrink_0()
            .rounded_full()
            .bg(series_color(index, cx));
        let theme = cx.theme();
        let title = div().flex().items_center().gap(SPACE_2);
        // Wraps, so the button moves down in the narrow side list.
        let detail = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child(
                div()
                    .flex_1()
                    .text_color(theme.muted_foreground)
                    .child(reading),
            )
            .when(editable, |row| row.child(edit));
        div()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .p(SPACE_1)
            .when(self.draft.sensor == Some(index), |row| {
                row.bg(theme.list_active)
            })
            .child(title.child(dot).child(drives))
            .child(detail)
    }
}

fn degrees(value: Option<f32>) -> String {
    value.map_or_else(|| "--".to_string(), |value| format!("{value:.0} °C"))
}
