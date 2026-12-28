use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, ElementId, SharedString, Stateful, Window, div};

use crate::components::explain::explain;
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
    let hint: SharedString = hint.into();
    let tooltip = hint.clone();
    let (button, focused) = lock_button(id.into(), label.into(), window, cx);
    let button = button.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx));
    let muted = cx.theme().muted_foreground;

    div()
        .flex()
        .items_center()
        .gap(SPACE_2)
        .child(button)
        .when(focused, |row| {
            row.child(div().text_size(TYPE_LABEL).text_color(muted).child(hint))
        })
}

/// A locked control that also says what it would do: `explanation`, then
/// `reason`, in one text on hover and on keyboard focus.
pub fn explained_locked_control(
    id: &'static str,
    label: &'static str,
    explanation: &'static str,
    reason: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let (button, _) = lock_button(id.into(), label.into(), window, cx);
    // A row, so that the button keeps its own width.
    let button = div().flex().child(button);
    explain((id, 0usize), label, explanation, button)
        .then(reason)
        .above()
}

/// The control itself, and whether it has the focus.
fn lock_button(
    id: ElementId,
    label: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, bool) {
    let focus = window
        .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
        .read(cx)
        .clone();
    let focused = focus.is_focused(window);
    let theme = cx.theme();
    let button = div()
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
        .child(label);
    (button, focused)
}
