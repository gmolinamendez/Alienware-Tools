use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, SharedString, div};

use crate::theme::{self, size::*};

/// What a card shows below its header.
pub enum CardState {
    Ready(AnyElement),
    Loading,
    Empty(SharedString),
    /// `retry` is usually a button.
    Error {
        message: SharedString,
        retry: AnyElement,
    },
    /// Old data: dimmed, with the age of the last update.
    Stale {
        content: AnyElement,
        age: SharedString,
    },
}

pub fn card(title: impl Into<SharedString>, state: CardState, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let body = match state {
        CardState::Ready(content) => content,
        CardState::Loading => div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(Skeleton::new().w_full().h(SPACE_4))
            .child(Skeleton::new().w(SKELETON_SHORT).h(SPACE_4))
            .into_any_element(),
        CardState::Empty(message) => div()
            .text_color(theme.muted_foreground)
            .child(message)
            .into_any_element(),
        CardState::Error { message, retry } => div()
            .flex()
            .items_center()
            .gap(SPACE_2)
            .text_color(theme.danger)
            .child(Icon::new(gpui_kit::assets::IconName::TriangleAlert))
            .child(div().flex_1().child(message))
            .child(retry)
            .into_any_element(),
        CardState::Stale { content, age } => div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                div()
                    .text_color(theme::tokens(cx).text_faint)
                    .child(content),
            )
            .child(
                div()
                    .text_size(TYPE_LABEL)
                    .text_color(theme.warning)
                    .child(format!("Last update {age} ago")),
            )
            .into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .gap(SPACE_3)
        .p(SPACE_4)
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.group_box)
        .child(
            div()
                .h(SPACE_5)
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .child(body)
}
