//! Page layout and the states without data.

use alien_backend::BackendError;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Disableable as _};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Pixels, Window, div, px};

use super::draft::Command;
use super::{Data, Page};
use crate::components::banner::{BannerKind, banner};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::empty::empty_state;
use crate::components::locked::locked_control;
use crate::theme::size::*;

const SIDE_WIDTH: Pixels = px(280.);
const WIDE_SIDE_WIDTH: Pixels = px(360.);
const CANNOT_APPLY: &str = "Fan curves cannot be applied yet.";

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn = true;
        let wide = window.viewport_size().width >= WIDE_WINDOW;
        let (padding, side) = if wide {
            (SPACE_5, WIDE_SIDE_WIDTH)
        } else {
            (SPACE_4, SIDE_WIDTH)
        };
        let Some(data) = self.data.clone() else {
            return self.without_data(cx).into_any_element();
        };
        let lists = div()
            .w(side)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(self.fan_list(&data, cx))
            .child(self.sensor_list(&data, cx));
        let stale = self.failure.as_ref().map(|error| {
            let message = format!("Last read failed: {error}. Values shown are old.");
            let retry = secondary_button("retry", "Retry", cx)
                .on_click(cx.listener(|page, _, _, cx| page.read(cx)))
                .into_any_element();
            banner(BannerKind::Error, message, Some(retry), cx)
        });
        let body = div().flex().flex_col().size_full().children(stale).child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(SPACE_3)
                .p(padding)
                .child(self.mode_bar(&data, window, cx))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .gap(SPACE_3)
                        .child(lists)
                        .child(self.curve_column(&data, window, cx)),
                ),
        );
        body.into_any_element()
    }
}

impl Page {
    fn curve_column(
        &mut self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let column = div().flex_1().min_w_0().flex().flex_col().gap(SPACE_1);
        let Some(curve) = self.draft.curve() else {
            return column.child(empty_state(
                IconName::Fan,
                "Select a sensor to create a curve",
                "Tick a sensor to let it drive this fan.",
                cx,
            ));
        };
        let drops = curve.boost_drops();
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let line = |text: &'static str, color| div().text_color(color).child(text);
        let readout = match self.hover {
            Some(at) => format!("{} °C, {} %", at.temperature, at.boost),
            None => "--".to_string(),
        };
        let demanded = self
            .draft
            .demanded_boost(|sensor| self.temperature(sensor))
            .map_or_else(|| "--".to_string(), |boost| format!("{boost} %"));
        column
            .child(self.toolbar(data, window, cx))
            .when(Self::outside_manual(data), |column| {
                column.child(line("Curves apply only in Manual mode.", muted))
            })
            .when(drops, |column| {
                column.child(line("Boost drops as temperature rises", warning))
            })
            .children(self.notice.map(|notice| line(notice, warning)))
            .child(
                div()
                    .flex()
                    .gap(SPACE_4)
                    .text_size(TYPE_LABEL)
                    .text_color(muted)
                    .child(format!("Curves ask for: {demanded}"))
                    .child(format!("Pointer: {readout}")),
            )
            .child(self.plot(window, cx))
            .child(self.table(cx))
    }

    fn toolbar(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = self
            .draft
            .sensor
            .and_then(|sensor| data.snapshot.temperatures.get(sensor))
            .map_or_else(|| "--".to_string(), |sensor| sensor.name.clone());
        let button = |id: &'static str, label: &'static str, command: Command| {
            secondary_button(id, label, cx).on_click(cx.listener(move |page, _, window, cx| {
                if command == Command::Discard {
                    page.ask_to_discard(window, cx);
                } else {
                    let result = page.draft.run(command);
                    page.after_edit(result, window, cx);
                }
            }))
        };
        let buttons = [
            button("undo", "Undo", Command::Undo),
            button("redo", "Redo", Command::Redo),
            button("add-point", "Add point", Command::Insert),
            button("revert", "Revert", Command::Discard),
        ];
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child(div().flex_1().child(name))
            .children(buttons)
            .child(locked_control("apply-curve", "Apply", window, cx))
            .child(
                div()
                    .text_size(TYPE_LABEL)
                    .text_color(cx.theme().muted_foreground)
                    .child(CANNOT_APPLY),
            )
    }

    fn without_data(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(error) = &self.failure else {
            let loading = |title: &'static str, cx: &Context<Self>| {
                div().flex_1().child(card(title, CardState::Loading, cx))
            };
            return div()
                .flex()
                .gap(SPACE_3)
                .p(SPACE_4)
                .child(loading("Fans", cx))
                .child(loading("Curve", cx))
                .into_any_element();
        };
        let (title, detail) = describe(error);
        let retry = secondary_button("retry", "Retry", cx)
            .disabled(self.reading.is_some())
            .on_click(cx.listener(|page, _, _, cx| page.read(cx)));
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .pb(SPACE_6)
            .child(empty_state(IconName::Fan, title, detail, cx))
            .child(retry)
            .into_any_element()
    }
}

fn describe(error: &BackendError) -> (&'static str, String) {
    match error {
        BackendError::NoFanDevice => ("No supported fan hardware", String::new()),
        BackendError::NotAdministrator => (
            "Fan data needs administrator",
            "Close the app and start it as administrator.".to_string(),
        ),
        BackendError::Unavailable => ("Hardware service not running", String::new()),
        other => ("Fan data could not be read", other.to_string()),
    }
}
