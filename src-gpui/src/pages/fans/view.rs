//! Page layout and the states without data.

use alien_backend::BackendError;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Disableable as _};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Pixels, Window, div, px};

use super::all_fans::missing_curves;
use super::apply::{cooling, write_line};
use super::draft::Command;
use super::{Data, Page};
use crate::components::banner::{BannerKind, banner};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::empty::empty_state;
use crate::service::Setting;
use crate::theme::size::*;

const SIDE_WIDTH: Pixels = px(280.);
const WIDE_SIDE_WIDTH: Pixels = px(360.);
const NARROW_SIDE_WIDTH: Pixels = px(200.);
/// Below this window width the side lists narrow.
const NARROW_WINDOW: Pixels = px(1280.);
const MESSAGE_HEIGHT: Pixels = px(160.);
/// The window height that is not the curve column: title, tabs, status bar,
/// mode bar and padding.
const OUTSIDE_COLUMN: Pixels = px(188.);
/// Design 6.1.
const CHOOSE_A_MODE: &str = "Before using manual fan control, choose a normal power mode above and \
                             apply it. The app returns to it when you turn control off.";

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn = true;
        let width = window.viewport_size().width;
        let (padding, side) = if width >= WIDE_WINDOW {
            (SPACE_5, WIDE_SIDE_WIDTH)
        } else if width >= NARROW_WINDOW {
            (SPACE_4, SIDE_WIDTH)
        } else {
            (SPACE_4, NARROW_SIDE_WIDTH)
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
            .child(self.fan_list(&data, window, cx))
            .child(self.sensor_list(&data, window, cx));
        let columns = div()
            .flex_1()
            .flex()
            // The curve column does not stretch with a long sensor list.
            .items_start()
            .gap(SPACE_3)
            .child(lists)
            .child(self.curve_column(&data, window, cx))
            .child(self.tuning_column(&data, window, cx));
        // Grows to fill a tall window and keeps its height in a short one.
        let content = div()
            .flex_grow(1.)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .p(padding)
            .child({
                let bar = self.mode_bar(&data, window, cx);
                self.reveal.block("mode-bar", window, cx).child(bar)
            })
            .child(columns);
        let scrolled = div()
            .id("fans-page")
            .track_scroll(&self.reveal.scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(content);
        // The banner stays in view while the page scrolls under it.
        div()
            .flex()
            .flex_col()
            .size_full()
            .children(self.stale_banner(cx))
            .child(scrolled)
            .into_any_element()
    }
}

impl Page {
    /// Shown over old values when the last read failed.
    fn stale_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let error = self.failure.as_ref()?;
        let message = format!("Last read failed: {error}. Values shown are old.");
        let retry = secondary_button("retry", "Retry", cx)
            .on_click(cx.listener(|page, _, _, cx| page.read(cx)))
            .into_any_element();
        Some(banner(BannerKind::Error, message, Some(retry), cx))
    }

    fn curve_column(
        &mut self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let column = div()
            .flex_1()
            .min_w_0()
            .min_h(window.viewport_size().height - OUTSIDE_COLUMN)
            .flex()
            .flex_col()
            .gap(SPACE_1);
        let missing = missing_curves(&self.draft, &data.snapshot.fans);
        let Some(curve) = self.draft.curve() else {
            let warning = cx.theme().warning;
            let missing = missing.map(|message| div().text_color(warning).child(message));
            return column.children(missing).child(empty_state(
                IconName::Fan,
                "Select a sensor to create a curve",
                "Tick a sensor to let it drive this fan.",
                cx,
            ));
        };
        let drops = curve.boost_drops();
        let toolbar = self.toolbar(data, window, cx);
        let toolbar = self.reveal.block("toolbar", window, cx).child(toolbar);
        let plot = self
            .reveal
            .block("plot", window, cx)
            .flex_1()
            .flex()
            .flex_col();
        let plot = plot.child(self.plot(window, cx));
        let table = self.table(cx);
        let table = self.reveal.block("table", window, cx).child(table);
        column
            .child(toolbar)
            .child(self.curve_notes(drops, missing, cx))
            .child(plot)
            .child(table)
    }

    /// Warnings and the values that the plot shows only as shapes.
    fn curve_notes(
        &self,
        drops: bool,
        missing: Option<String>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let line = |text: &'static str, color| div().text_color(color).child(text);
        let percent = |boost: Option<u8>| {
            boost.map_or_else(|| "--".to_string(), |boost| format!("{boost} %"))
        };
        let cooling = cooling(cx);
        let demanded = self.draft.demanded_boost(|sensor| self.temperature(sensor));
        let readout = match self.hover {
            Some(at) => format!("{} °C, {} %", at.temperature, at.boost),
            None => "--".to_string(),
        };
        let values = div()
            .flex()
            .gap(SPACE_4)
            .text_size(TYPE_LABEL)
            .text_color(muted)
            .child(format!("Curves ask for: {}", percent(demanded)))
            .child(format!("Fan boost now: {}", percent(self.applied_boost())))
            .child(format!("Pointer: {readout}"));
        div()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .when(cooling.on && !cooling.has_return_mode, |notes| {
                notes.child(line(CHOOSE_A_MODE, warning))
            })
            .when(cooling.curves_running, |notes| {
                notes.child(line("The fans are following the curves.", muted))
            })
            .children(write_line(Setting::Curves, cx))
            .when(drops, |notes| {
                notes.child(line("Boost drops as temperature rises", warning))
            })
            .children(self.notice.map(|notice| line(notice, warning)))
            .children(missing.map(|message| div().text_color(warning).child(message)))
            .child(values)
    }

    fn toolbar(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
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
        let for_all = (data.snapshot.fans.len() > 1).then(|| {
            secondary_button("all-fans", "Copy to all fans", cx)
                .on_click(cx.listener(|page, _, window, cx| page.use_for_all_fans(window, cx)))
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child(div().flex_1().child(name))
            .children(buttons)
            .children(for_all)
            .child(self.apply_curves(data, window, cx))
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
        // The message gets a fixed height so that Retry stays beside it.
        let message =
            div()
                .w_full()
                .h(MESSAGE_HEIGHT)
                .child(empty_state(IconName::Fan, title, detail, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(message)
            .child(retry)
            .into_any_element()
    }
}

fn describe(error: &BackendError) -> (&'static str, String) {
    match error {
        BackendError::NoFanDevice => (
            "No supported fan hardware",
            "This computer has no fan controller that the app can use.".to_string(),
        ),
        BackendError::NotAdministrator => (
            "Fan data needs administrator",
            "Close the app and start it as administrator.".to_string(),
        ),
        // The backend reports this when the program it runs is not there.
        BackendError::Unavailable => (
            "Hardware tool not found",
            "The program that reads the hardware is missing.".to_string(),
        ),
        other => ("Fan data could not be read", other.to_string()),
    }
}
