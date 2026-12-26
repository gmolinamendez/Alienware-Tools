use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, SharedString};

use crate::theme::size::CONTROL_HEIGHT;

/// Secondary button with a visible boundary: its fill alone is too close to
/// a card.
pub fn secondary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    Button::new(id)
        .label(label)
        .large()
        .h(CONTROL_HEIGHT)
        .border_1()
        .border_color(cx.theme().input)
}
