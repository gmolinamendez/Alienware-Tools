//! The header of a section that opens and closes: one button with an arrow, which
//! a screen reader hears as expanded or collapsed.

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::button::Button;
use gpui_kit::{App, ElementId, SharedString};

use crate::components::button::secondary_button;

/// `label` says what is inside; the caller adds what a press does.
pub fn section_header(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    open: bool,
    cx: &App,
) -> Button {
    let arrow = if open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    secondary_button(id, label, cx)
        .icon(Icon::new(arrow))
        .aria_expanded(open)
}
