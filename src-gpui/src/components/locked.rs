use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, SharedString, Window, div};

use crate::theme::size::*;

/// Stands in for a write control while its domain is read-only. It has no
/// click handler, stays in the tab order, and shows `hint`, the reason it is
/// locked, on hover and on keyboard focus.
pub fn locked_control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let id: ElementId = id.into();
    let label: SharedString = label.into();
    let hint: SharedString = hint.into();
    let tooltip = hint.clone();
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
                .border_color(theme.input)
                .relative()
                .opacity(if focused { 1. } else { 0.45 })
                // Drawn over the control so that focus does not move anything.
                .when(focused, |control| {
                    control.child(
                        div()
                            .absolute()
                            .top(-FOCUS_RING)
                            .bottom(-FOCUS_RING)
                            .left(-FOCUS_RING)
                            .right(-FOCUS_RING)
                            .rounded(theme.radius + FOCUS_RING)
                            .border_2()
                            .border_color(theme.ring),
                    )
                })
                .child(Icon::new(IconName::Lock).size(SPACE_3))
                .child(label)
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx)),
        )
        .when(focused, |row| {
            row.child(
                div()
                    .text_size(TYPE_LABEL)
                    .text_color(theme.muted_foreground)
                    .child(hint),
            )
        })
}
