//! A section that opens and closes: a frame like a card's, headed by one button
//! with an arrow, which a screen reader hears as expanded or collapsed.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, ElementId, SharedString, div};

use crate::theme::size::*;

/// The frame around the header and what it opens.
pub fn section_frame(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .gap(SPACE_2)
        .p(SPACE_1)
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.group_box)
}

/// `label` says what is inside; the caller adds what a press does.
pub fn section_header(id: impl Into<ElementId>, label: SharedString, open: bool) -> Button {
    let arrow = if open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    // One full-width child: a button centres its own icon and label.
    let row = div()
        .w_full()
        .flex()
        .items_center()
        .gap(SPACE_2)
        .child(Icon::new(arrow))
        .child(div().min_w_0().truncate().child(label.clone()));
    Button::new(id)
        .ghost()
        .large()
        .h(CONTROL_HEIGHT)
        .w_full()
        .accessibility_label(label)
        .aria_expanded(open)
        .child(row)
}
