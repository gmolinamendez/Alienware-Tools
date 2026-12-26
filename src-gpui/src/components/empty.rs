use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, SharedString, div, px};

use crate::theme::size::*;

/// Fills its parent. Used where data or a capability is missing.
pub fn empty_state(
    icon: IconName,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    div()
        .size_full()
        .p(SPACE_5)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(SPACE_2)
        .child(
            Icon::new(icon)
                .size(px(32.))
                .text_color(cx.theme().muted_foreground),
        )
        .child(div().text_size(TYPE_TITLE).child(title.into()))
        .child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(detail.into()),
        )
}
