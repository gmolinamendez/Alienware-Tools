//! Layout: the section list on the left and the form on the right.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::NumberInput;
use gpui_kit::component::select::Select;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, KeyDownEvent, Pixels, SharedString, Window, div, px,
};

use super::Page;
use super::catalog::{Control, Row, Section, Shown};
use super::values::Toggle;
use crate::components::banner::{BannerKind, banner};
use crate::components::button::secondary_button;
use crate::service::{self, Request};
use crate::theme::size::*;

const LIST_WIDTH: Pixels = px(200.);
const FORM_WIDTH: Pixels = px(720.);
const ROW_HEIGHT: Pixels = px(48.);
/// The line heights of the body and label text, so that a row with one line of
/// help stays at the row height.
const LABEL_LINE: Pixels = px(20.);
const HELP_LINE: Pixels = px(16.);
const SELECT_WIDTH: Pixels = px(160.);
const SELECTED_BAR: Pixels = px(2.);

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let padding = if window.viewport_size().width >= WIDE_WINDOW {
            SPACE_5
        } else {
            SPACE_4
        };
        div()
            .size_full()
            .flex()
            .gap(padding)
            .p(padding)
            .bg(cx.theme().background)
            .child(self.section_list(window, cx))
            .child(self.form(window, cx))
    }
}

impl Page {
    fn section_list(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(LIST_WIDTH)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            // Arrows move inside the list and Tab leaves it.
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                let step = match event.keystroke.key.as_str() {
                    "up" => -1,
                    "down" => 1,
                    _ => return,
                };
                page.step_section(step, window, cx);
                cx.stop_propagation();
            }))
            .children(
                Section::listed()
                    .map(|section| self.section_item(section, window, cx))
                    .collect::<Vec<_>>(),
            )
    }

    fn section_item(
        &self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = section == self.section;
        let focus = self.section_focus[section as usize]
            .clone()
            .tab_stop(selected);
        let focused = focus.is_focused(window);
        let theme = cx.theme();
        div()
            .id(section.title())
            .track_focus(&focus)
            .h(CONTROL_HEIGHT)
            .flex()
            .items_center()
            .gap(SPACE_2)
            .rounded(theme.radius)
            .border_2()
            .border_color(if focused {
                theme.ring
            } else {
                gpui_kit::transparent_black()
            })
            .when(selected, |item| item.bg(theme.list_active))
            .hover(|item| item.bg(theme.list_hover))
            .child(
                div()
                    .w(SELECTED_BAR)
                    .h_full()
                    .when(selected, |bar| bar.bg(theme.primary)),
            )
            .child(section.title())
            .on_click(cx.listener(move |page, _, window, cx| {
                page.section_focus[section as usize].focus(window, cx);
                page.show(section, cx);
            }))
    }

    fn form(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hardware = super::hardware(cx);
        let listed = |shown| {
            self.section
                .rows()
                .iter()
                .filter(move |row| row.shown == shown)
        };
        let failed = listed(Shown::Always)
            .chain(listed(Shown::Advanced))
            .any(|row| hardware.read_failed(row.need));
        let advanced = listed(Shown::Advanced).next().is_some();
        let open = listed(Shown::Advanced).filter(|_| self.advanced_open);
        let shown: Vec<_> = listed(Shown::Always).collect();
        let button_at = shown.len();
        let mut rows: Vec<_> = shown
            .into_iter()
            .chain(open)
            .enumerate()
            .map(|(index, row)| {
                let row = self.form_row(row, cx);
                let id = ("reveal-setting", index);
                self.reveal
                    .block(id, window, cx)
                    .child(row)
                    .into_any_element()
            })
            .collect();
        if advanced {
            let button = self.advanced_button(window, cx);
            rows.insert(button_at, button);
        }
        div()
            .id(("settings-form", self.section as usize))
            .track_scroll(&self.reveal.scroll)
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(
                div()
                    .max_w(FORM_WIDTH)
                    .flex()
                    .flex_col()
                    .gap(SPACE_2)
                    .child(self.heading(cx))
                    // One banner at a time, and the service's wins.
                    .when(failed && !service::has_banner(cx), |form| {
                        form.child(self.read_error(cx))
                    })
                    // No gap between rows: the dividers separate them.
                    .child(div().flex().flex_col().children(rows)),
            )
    }

    fn advanced_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (label, icon) = if self.advanced_open {
            ("Hide advanced settings", IconName::ChevronDown)
        } else {
            ("Show advanced settings", IconName::ChevronRight)
        };
        let button = secondary_button("settings-advanced", label, cx)
            .icon(Icon::new(icon))
            .on_click(cx.listener(|page, _, _, cx| {
                page.advanced_open = !page.advanced_open;
                cx.notify();
            }));
        self.reveal
            .block("reveal-advanced", window, cx)
            .flex()
            .py(SPACE_2)
            .child(button)
            .into_any_element()
    }

    fn heading(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(TYPE_TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.section.title()),
            )
            .children(super::unavailable(cx).map(|reason| muted(reason, cx)))
    }

    fn read_error(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let retry = secondary_button("settings-retry", "Retry", cx)
            .on_click(|_, _, cx| service::send(Request::Refresh, cx))
            .into_any_element();
        banner(
            BannerKind::Error,
            "Hardware could not be read.",
            Some(retry),
            cx,
        )
    }

    fn form_row(&self, row: &'static Row, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let locked = super::hardware(cx).lock_reason(row.need);
        let disabled = locked.is_some() || super::unavailable(cx).is_some();
        let control = self.control(row, disabled, cx);
        div()
            .min_h(ROW_HEIGHT)
            .py(SPACE_1)
            .flex()
            .items_center()
            .gap(SPACE_4)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(row_text(row, locked, cx))
            .child(div().flex_shrink_0().child(control))
    }

    fn control(&self, row: &'static Row, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        match row.control {
            Control::Switch(toggle) => self.switch(row.label, toggle, locked, cx),
            Control::Select(choice) => div()
                .w(SELECT_WIDTH)
                .child(
                    Select::new(self.fields.select(choice))
                        .accessibility_label(row.label)
                        .disabled(locked),
                )
                .into_any_element(),
            // A locked number is shown as text: there is nothing to edit.
            Control::Input(number) if locked => {
                muted(number.get(super::settings(cx)).to_string(), cx)
            }
            // The input ignores a width of its own.
            Control::Input(number) => div()
                .w(NUMBER_INPUT_WIDTH)
                .child(
                    NumberInput::new(self.fields.input(number))
                        .stepper(false)
                        .large()
                        .h(CONTROL_HEIGHT),
                )
                .into_any_element(),
            Control::Text(text) => muted(text, cx),
        }
    }

    /// The state is written out as well as shown by the switch.
    fn switch(
        &self,
        label: &'static str,
        toggle: Toggle,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = toggle.get(super::settings(cx));
        div()
            .flex()
            .items_center()
            .gap(SPACE_2)
            .child(muted(if on { "On" } else { "Off" }, cx))
            .child(
                Switch::new(label)
                    .checked(on)
                    .disabled(locked)
                    .accessibility_label(label)
                    .on_click(
                        cx.listener(move |page, on: &bool, _, cx| page.set_toggle(toggle, *on, cx)),
                    ),
            )
            .into_any_element()
    }
}

fn muted(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
        .into_any_element()
}

/// The label, the help text and, on a locked row, why it is locked.
fn row_text(row: &'static Row, locked: Option<&'static str>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .line_height(LABEL_LINE)
        .child(row.label)
        .when(!row.help.is_empty(), |text| {
            text.child(
                div()
                    .text_size(TYPE_LABEL)
                    .line_height(HELP_LINE)
                    .text_color(theme.muted_foreground)
                    .child(row.help),
            )
        })
        // Visible always, not only on hover.
        .when_some(locked, |text, reason| {
            text.child(
                div()
                    .flex()
                    .items_center()
                    .gap(SPACE_1)
                    .text_size(TYPE_LABEL)
                    .line_height(HELP_LINE)
                    .text_color(theme.warning)
                    .child(Icon::new(IconName::Lock).size(SPACE_3))
                    .child(div().flex_1().min_w_0().child(reason)),
            )
        })
}
