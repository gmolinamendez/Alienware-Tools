//! The fan and sensor lists.

use alien_core::TemperatureReading;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, Selectable as _};
use gpui_kit::prelude::*;
use gpui_kit::{Context, SharedString, Window, div};

use super::{Data, Page, series_color};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::explain::explain;
use crate::components::explanations::{fans as texts, overview};
use crate::components::section::{section_frame, section_header};
use crate::pages::sensors::{hottest, shown_degrees};
use crate::theme::size::*;

impl Page {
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
                let id = ("explain-fan", position);
                // Said with the button too, so that the keyboard reaches it.
                let select = explain(id, fan.name(), texts::FAN_LIST, select).then(overview::FAN);
                let speed = div().text_color(muted).child(fan.speed_text());
                let speed_id = ("explain-fan-speed", position);
                let speed = explain(speed_id, fan.name(), overview::FAN, speed);
                self.reveal
                    .block(("fan-row", position), window, cx)
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child(select)
                    .child(speed)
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
        // Closed, only the sensors that drive this fan stay. The order never
        // changes, so that a tick cannot land on another sensor.
        let rows: Vec<_> = sensors
            .iter()
            .enumerate()
            .filter(|&(index, _)| self.sensors_open || self.draft.is_active(index))
            .map(|(index, sensor)| {
                let row = self.sensor_row(index, sensor, cx);
                self.reveal
                    .block(("sensor-row", index), window, cx)
                    .debug_selector(move || format!("sensor-row-{index}"))
                    .child(row)
            })
            .collect();
        let dropped = self.draft.drops_work().then(|| {
            div()
                .debug_selector(|| "curves-not-saved".into())
                .text_size(TYPE_LABEL)
                .text_color(cx.theme().muted_foreground)
                .child("Switched-off curves are not saved.")
        });
        let label = SharedString::from(format!("Sensors: {}", sensors.len()));
        let header = section_header("sensors", label.clone(), self.sensors_open).on_click(
            cx.listener(|page, _, _, cx| {
                page.sensors_open = !page.sensors_open;
                cx.notify();
            }),
        );
        let header = explain(("sensors", 0usize), label, texts::SENSOR_LIST, header);
        let header = self
            .reveal
            .block("sensors-header", window, cx)
            .child(header);
        let summary = div()
            .px(SPACE_3)
            .text_size(TYPE_LABEL)
            .text_color(cx.theme().muted_foreground)
            // One line: a long name must not push the tick boxes down.
            .truncate()
            .child(capitalized(hottest(sensors)));
        let body = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .px(SPACE_3)
            .pb(SPACE_2)
            .children(rows)
            .children(dropped);
        section_frame(cx)
            .child(header)
            .child(summary)
            .child(body)
            .into_any_element()
    }

    fn sensor_row(
        &self,
        index: usize,
        sensor: &TemperatureReading,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let maximum = self.maxima.get(index).copied().flatten();
        let reading = match shown_degrees(sensor) {
            Some(now) => format!("{} · max {}", degrees(Some(now)), degrees(maximum)),
            None => "No reading".to_owned(),
        };
        let drives = Checkbox::new(("drives", index))
            .checked(self.draft.is_active(index))
            .label(sensor.name.clone())
            .on_click(cx.listener(move |page, active: &bool, window, cx| {
                page.draft.set_active(index, *active);
                page.after_edit(Ok(()), window, cx);
            }));
        let text = texts::SENSOR_DRIVES_FAN;
        let drives = explain(("explain-drives", index), sensor.name.clone(), text, drives);
        // Closed, a row has no tick box: unticking would take the row away
        // and put the next one under the pointer.
        let name = if self.sensors_open {
            drives.into_any_element()
        } else {
            div().child(sensor.name.clone()).into_any_element()
        };
        let editable = self.draft.is_active(index) && self.draft.sensor != Some(index);
        let edit = secondary_button(("edit", index), "Edit curve", cx).on_click(cx.listener(
            move |page, _, window, cx| {
                page.draft.sensor = Some(index);
                page.draft.point = 0;
                page.after_edit(Ok(()), window, cx);
            },
        ));
        let id = ("explain-edit", index);
        let edit = explain(id, "Edit curve", texts::EDIT_CURVE, edit);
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
            .child(title.child(dot).child(name))
            .child(detail)
    }
}

/// The words stand on a line of their own here.
fn capitalized(mut words: String) -> String {
    if let Some(first) = words.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    words
}

fn degrees(value: Option<f32>) -> String {
    value.map_or_else(|| "--".to_string(), |value| format!("{value:.0} °C"))
}
