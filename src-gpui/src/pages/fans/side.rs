//! The mode bar and the fan and sensor lists.

use alien_core::{FanReading, FanRole, PowerMode};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, Selectable as _};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window, div};

use super::{Data, Page, series_color};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::locked::locked_control;
use crate::theme::size::*;

impl Page {
    pub(super) fn mode_bar(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let snapshot = &data.snapshot;
        let current = snapshot
            .power_mode
            .as_ref()
            .map_or_else(|| "--".to_string(), |mode| mode.name.clone());
        let g_mode = match snapshot.g_mode {
            Some(true) => "On",
            Some(false) => "Off",
            None => "--",
        };
        let states = (0..data.capabilities.power_state_count).map(|index| {
            let label = if index == 0 {
                "Power state 0 (usually manual)".to_string()
            } else {
                format!("Power state {index}")
            };
            secondary_button(("power-state", index), label, cx)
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
            .when(data.capabilities.g_mode, |bar| {
                bar.child(format!("G-Mode: {g_mode}"))
            })
            .children(states)
            .child(locked_control("apply-mode", "Apply mode", window, cx))
    }

    pub(super) fn fan_list(&self, data: &Data, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rows = data
            .snapshot
            .fans
            .iter()
            .enumerate()
            .map(|(position, fan)| {
                let select = secondary_button(("fan", position), fan_name(fan), cx)
                    .when(position == self.draft.fan, |button| button.primary())
                    .selected(position == self.draft.fan)
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.draft.select_fan(position);
                        page.after_edit(Ok(()), window, cx);
                    }));
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child(select)
                    .child(div().text_color(muted).child(fan_speed(fan)))
            });
        let body = div().flex().flex_col().gap(SPACE_3).children(rows);
        card("Fans", CardState::Ready(body.into_any_element()), cx)
    }

    pub(super) fn sensor_list(&self, data: &Data, cx: &mut Context<Self>) -> impl IntoElement {
        let sensors = &data.snapshot.temperatures;
        if sensors.is_empty() {
            let message = "No temperature sensors".into();
            return card("Sensors", CardState::Empty(message), cx).into_any_element();
        }
        let muted = cx.theme().muted_foreground;
        let selected = cx.theme().list_active;
        let rows = sensors.iter().enumerate().map(|(index, sensor)| {
            let maximum = self.maxima.get(index).copied().flatten();
            let temperature = format!(
                "{} · max {}",
                degrees(sensor.temperature.map(|celsius| celsius.get())),
                degrees(maximum)
            );
            let drives = Checkbox::new(("drives", index))
                .checked(self.draft.is_active(index))
                .label(sensor.name.clone())
                .on_click(cx.listener(move |page, active: &bool, window, cx| {
                    page.draft.set_active(index, *active);
                    page.after_edit(Ok(()), window, cx);
                }));
            div()
                .flex()
                .flex_col()
                .gap(SPACE_1)
                .p(SPACE_1)
                .when(self.draft.sensor == Some(index), |row| row.bg(selected))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(SPACE_2)
                        .child(
                            div()
                                .size(SPACE_2)
                                .rounded_full()
                                .bg(series_color(index, cx)),
                        )
                        .child(drives),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(SPACE_2)
                        .child(div().flex_1().text_color(muted).child(temperature))
                        .when(
                            self.draft.is_active(index) && self.draft.sensor != Some(index),
                            |row| {
                                row.child(
                                    secondary_button(("edit", index), "Edit curve", cx).on_click(
                                        cx.listener(move |page, _, window, cx| {
                                            page.draft.sensor = Some(index);
                                            page.draft.point = 0;
                                            page.after_edit(Ok(()), window, cx);
                                        }),
                                    ),
                                )
                            },
                        ),
                )
        });
        let body = div().flex().flex_col().gap(SPACE_2).children(rows).child(
            div()
                .text_size(TYPE_LABEL)
                .text_color(muted)
                .child("Unused curves are not saved"),
        );
        card("Sensors", CardState::Ready(body.into_any_element()), cx).into_any_element()
    }

    /// Whether the machine is known to be in a mode where curves do not act.
    pub(super) fn outside_manual(data: &Data) -> bool {
        data.snapshot
            .power_mode
            .as_ref()
            .is_some_and(|mode| mode.raw != PowerMode::MANUAL_RAW)
    }
}

fn degrees(value: Option<f32>) -> String {
    value.map_or_else(|| "--".to_string(), |value| format!("{value:.0} °C"))
}

fn fan_name(fan: &FanReading) -> String {
    match fan.role {
        FanRole::Cpu => "CPU fan".to_string(),
        FanRole::Gpu => "GPU fan".to_string(),
        FanRole::Other => format!("Fan {}", fan.index + 1),
    }
}

/// The percentage is speed against the BIOS maximum, not boost.
pub(super) fn fan_speed(fan: &FanReading) -> String {
    let Some(rpm) = fan.rpm else {
        return "--".to_string();
    };
    match fan.percent_of_max() {
        Some(percent) => format!("{} RPM · {percent} % of BIOS maximum", rpm.get()),
        None => format!("{} RPM", rpm.get()),
    }
}
