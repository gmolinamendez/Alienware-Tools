//! Page layout and the states without data.

use alien_backend::BackendError;
use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Pixels, Window, div, px};

use super::all_fans::missing_curves;
use super::apply::{cooling, write_line};
use super::draft::Command;
use super::summary::summary;
use super::{Data, Page};
use crate::components::banner::{BannerKind, banner, monitoring_off};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::empty::empty_state;
use crate::components::explain::explain;
use crate::components::explanations::fans as texts;
use crate::service::{self, Request, Setting};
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
const IF_RETRY_FAILS: &str = "If Retry does not help, exit and start the app again.";
/// Design 6.1.
const CHOOSE_A_MODE: &str = "Before using manual fan control, choose a normal power mode above and \
                             apply it. The app returns to it when you turn control off.";

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = window.viewport_size().width;
        let (padding, side) = if width >= WIDE_WINDOW {
            (SPACE_5, WIDE_SIDE_WIDTH)
        } else if width >= NARROW_WINDOW {
            (SPACE_4, SIDE_WIDTH)
        } else {
            (SPACE_4, NARROW_SIDE_WIDTH)
        };
        self.restore_curves(window, cx);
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
        let open = self.choices.read(cx).custom_open();
        // Grows to fill a tall window and keeps its height in a short one.
        let content = div()
            .flex_grow(1.)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .p(padding)
            .child({
                let top = div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_3)
                    .child(summary(&data))
                    .child(self.choices.clone());
                self.reveal.block("choices", window, cx).child(top)
            })
            .children(self.restore_problems(cx))
            .when(open, |content| {
                let bar = self.mode_bar(&data, window, cx);
                content
                    .child(self.reveal.block("mode-bar", window, cx).child(bar))
                    .child(columns.debug_selector(|| "custom-part".into()))
            });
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
    /// Why the values shown are old. One banner at a time, and the service's
    /// wins.
    pub(super) fn stale_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if service::has_banner(cx) {
            return None;
        }
        if !self.monitoring {
            // Nothing is read, so there is nothing to retry.
            return Some(monitoring_off(cx));
        }
        let message = match (&self.failure, &self.age) {
            (Some(error), _) => {
                format!("Last read failed: {error}. Values shown are old. {IF_RETRY_FAILS}")
            }
            (None, Some(age)) => format!("The values shown are {age} old."),
            (None, None) => return None,
        };
        let again = retry("retry", cx).into_any_element();
        Some(banner(BannerKind::Error, message, Some(again), cx).into_any_element())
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
            let choose = self.choose_sensor(data, window, cx);
            return column
                .children(missing)
                .child(empty_state(
                    IconName::Fan,
                    "Select a sensor to create a curve",
                    "Tick a sensor in the Sensors list to let it drive this fan.",
                    cx,
                ))
                .children(choose);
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
            .children(missing.map(|message| {
                // Once, and with the quick way out.
                let message = format!("{message} \"Copy to all fans\" is the quick way.");
                div()
                    .text_color(warning)
                    .debug_selector(|| "curves-missing".into())
                    .child(message)
            }))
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
        let explained = |id, label, text, command| {
            explain((id, 0usize), label, text, button(id, label, command))
        };
        let buttons = [
            explained("undo", "Undo", texts::UNDO, Command::Undo),
            explained("redo", "Redo", texts::REDO, Command::Redo),
            explained("add-point", "Add point", texts::ADD_POINT, Command::Insert),
            explained("revert", "Revert", texts::REVERT, Command::Discard),
        ];
        let for_all = (data.snapshot.fans.len() > 1).then(|| {
            let copy = secondary_button("all-fans", "Copy to all fans", cx)
                .on_click(cx.listener(|page, _, window, cx| page.use_for_all_fans(window, cx)));
            explain("explain-all", "Copy to all fans", texts::COPY_TO_ALL, copy)
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child(
                div().flex_1().child(
                    explain(
                        "explain-curve",
                        name.clone(),
                        texts::CURVE,
                        div().child(name),
                    )
                    .tab_stop(),
                ),
            )
            .children(buttons)
            .children(for_all)
            .child(self.apply_curves(data, window, cx))
    }

    fn without_data(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.monitoring && self.failure.is_none() {
            return div().children(self.stale_banner(cx)).into_any_element();
        }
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
        let again = retry("retry", cx);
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
            .child(again)
            .into_any_element()
    }
}

fn retry(id: &'static str, cx: &mut Context<Page>) -> impl IntoElement + use<> {
    secondary_button(id, "Retry", cx)
        .on_click(cx.listener(|_, _, _, cx| service::send(Request::Refresh, cx)))
}

fn describe(error: &BackendError) -> (&'static str, String) {
    match error {
        BackendError::NoFanDevice => (
            "No supported fan hardware",
            "This computer has no fan controller that the app can use.".to_string(),
        ),
        BackendError::NotAdministrator => (
            "Fan data needs administrator",
            "Exit the app and start it as administrator.".to_string(),
        ),
        // The backend reports this when the program it runs is not there.
        BackendError::Unavailable => (
            "Hardware tool not found",
            "The program that reads the hardware is missing.".to_string(),
        ),
        other => ("Fan data could not be read", other.to_string()),
    }
}
