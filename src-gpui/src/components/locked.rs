use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, SharedString, Window, div};

use crate::theme::size::*;

const HINT: &str = "Read-only. Enable control to apply.";

/// Stands in for a write control while its domain is read-only. It has no
/// click handler, stays in the tab order, and explains itself on hover and on
/// keyboard focus.
pub fn locked_control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let id: ElementId = id.into();
    let label: SharedString = label.into();
    let focus = window
        .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
        .read(cx)
        .clone();
    let focused = focus.is_focused(window);
    let theme = cx.theme();

    div()
        .flex()
        .items_center()
        .gap(SPACE_2)
        .child(
            div()
                .id(id)
                .track_focus(&focus)
                .h(CONTROL_HEIGHT)
                .px(SPACE_3)
                .flex()
                .items_center()
                .gap(SPACE_2)
                .rounded(theme.radius)
                .border_1()
                .border_color(if focused { theme.ring } else { theme.input })
                .opacity(if focused { 1. } else { 0.45 })
                .child(Icon::new(IconName::Lock).size(SPACE_3))
                .child(label)
                .tooltip(|window, cx| Tooltip::new(HINT).build(window, cx)),
        )
        .when(focused, |row| {
            row.child(
                div()
                    .text_size(TYPE_LABEL)
                    .text_color(theme.muted_foreground)
                    .child(HINT),
            )
        })
}
