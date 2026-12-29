//! Layout: one scrolling form, the sections under their headings.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::NumberInput;
use gpui_kit::component::select::Select;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, FontWeight, Pixels, Role, SharedString, Window, div,
    px,
};

use std::time::Duration;

use super::Page;
use super::catalog::{Control, Row, Section, Shown};
use super::values::Toggle;
use crate::components::banner::{BannerKind, banner};
use crate::components::button::secondary_button;
use crate::components::explain::explain;
use crate::service::{self, Request};
use crate::theme::size::*;

const SAVED_BY_ITSELF: &str = "Changes here are saved automatically.";
const COPY_LINK: &str = "Copies the address, to paste into your browser.";
const FORM_WIDTH: Pixels = px(720.);
const ROW_HEIGHT: Pixels = px(48.);
/// The line heights of the body and label text, so that a row with one line of
/// help stays at the row height.
const LABEL_LINE: Pixels = px(20.);
const HELP_LINE: Pixels = px(16.);
const SELECT_WIDTH: Pixels = px(160.);
/// How long the button says that the address was copied.
const COPIED_FOR: Duration = Duration::from_secs(2);

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let padding = if window.viewport_size().width >= WIDE_WINDOW {
            SPACE_5
        } else {
            SPACE_4
        };
        let hardware = super::hardware(cx);
        let mut rows_so_far = 0_usize;
        let mut failed = false;
        let sections: Vec<_> = Section::listed()
            .map(|section| {
                let shown = section
                    .rows()
                    .iter()
                    .filter(|row| row.shown == Shown::Always);
                let rows: Vec<_> = shown
                    .map(|row| {
                        failed |= hardware.read_failed(row.need);
                        let id = ("reveal-setting", rows_so_far);
                        rows_so_far += 1;
                        let row = self.form_row(section, row, cx);
                        self.reveal.block(id, window, cx).child(row)
                    })
                    .collect();
                // No gap between rows: the dividers separate them.
                div()
                    .flex()
                    .flex_col()
                    .child(heading(section))
                    .children(rows)
            })
            .collect();
        div()
            .id("settings-form")
            .track_scroll(&self.reveal.scroll)
            .size_full()
            .overflow_y_scroll()
            .p(padding)
            .bg(cx.theme().background)
            .child(
                div()
                    .max_w(FORM_WIDTH)
                    .flex()
                    .flex_col()
                    .gap(SPACE_4)
                    .children(self.about_saving(cx).map(|line| muted(line, cx)))
                    // One banner at a time, and the service's wins.
                    .when(failed && !service::has_banner(cx), |form| {
                        form.child(self.read_error(cx))
                    })
                    .children(sections),
            )
    }
}

/// Unique among all rows, shown or not.
pub(super) fn row_id(section: Section, row: &Row) -> String {
    format!("{}: {}", section.title(), row.label)
}

fn heading(section: Section) -> impl IntoElement {
    div()
        .id(section.title())
        .role(Role::Heading)
        .aria_label(section.title())
        .text_size(TYPE_TITLE)
        .font_weight(FontWeight::SEMIBOLD)
        .child(section.title())
}

impl Page {
    /// Why nothing can be changed, or else that there is nothing to save by
    /// hand. The banner speaks for a save that cannot be made.
    pub(super) fn about_saving(&self, cx: &App) -> Option<&'static str> {
        super::unavailable(cx).or_else(|| {
            let service = service::state(cx);
            let saves = service.read(cx).config().save_problem().is_none();
            saves.then_some(SAVED_BY_ITSELF)
        })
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

    fn form_row(
        &self,
        section: Section,
        row: &'static Row,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let locked = super::hardware(cx).lock_reason(row.need);
        let disabled = locked.is_some() || super::unavailable(cx).is_some();
        let control = self.control(row, disabled, cx);
        // Read as one, also a row of plain text, which has no control to name.
        let name = match row.control {
            Control::Text(value) | Control::Link(value) => {
                format!("{}: {value}. {}", row.label, row.help)
            }
            _ => format!("{}. {}", row.label, row.help),
        };
        div()
            // Also scopes the ids of the control: some labels are in two sections.
            .id(SharedString::from(row_id(section, row)))
            .role(Role::Group)
            .aria_label(name)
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
                let value = number.text(number.get(super::settings(cx)));
                match number.unit() {
                    Some(unit) => muted(format!("{value} {unit}"), cx),
                    None => muted(value, cx),
                }
            }
            // The input ignores a width of its own.
            Control::Input(number) => {
                let input = div().w(NUMBER_INPUT_WIDTH).child(
                    NumberInput::new(self.fields.input(number))
                        .stepper(false)
                        .accessibility_label(row.label)
                        .large()
                        .h(CONTROL_HEIGHT),
                );
                div()
                    .flex()
                    .items_center()
                    .gap(SPACE_2)
                    .child(input)
                    .children(number.unit().map(|unit| muted(unit, cx)))
                    .into_any_element()
            }
            Control::Text(text) => muted(text, cx),
            Control::Link(address) => self.link(address, cx),
        }
    }

    /// Copied rather than opened: the app runs as administrator, and a browser
    /// it starts would too.
    fn link(&self, address: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let label = if self.copied.is_some() {
            "Copied"
        } else {
            "Copy link"
        };
        let copy = secondary_button("settings-copy-link", label, cx)
            .debug_selector(|| "copy-link".into())
            .on_click(cx.listener(move |page, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(format!("https://{address}")));
                page.copied = Some(cx.spawn(async move |page, cx| {
                    cx.background_executor().timer(COPIED_FOR).await;
                    // The page is gone if the window closed.
                    let _ = page.update(cx, |page, cx| {
                        page.copied = None;
                        cx.notify();
                    });
                }));
                cx.notify();
            }));
        let copy = explain("explain-copy-link", "Copy link", COPY_LINK, copy).above();
        div()
            .flex()
            .items_center()
            .gap(SPACE_2)
            .child(muted(address, cx))
            .child(copy)
            .into_any_element()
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
