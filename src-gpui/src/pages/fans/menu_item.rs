//! A menu row that says what each mode does.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::select::SelectItem;
use gpui_kit::prelude::*;
use gpui_kit::{App, Pixels, SharedString, Window, div, px};

use crate::theme::size::*;

/// Every row of a menu has to be the same height.
const MENU_ROW_HEIGHT: Pixels = px(62.);

/// A mode in a menu, with what it does under its name.
#[derive(Clone)]
pub(super) struct ModeItem {
    name: SharedString,
    sentence: SharedString,
}

impl ModeItem {
    pub(super) fn new(name: impl Into<SharedString>, sentence: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            sentence: sentence.into(),
        }
    }
}

impl SelectItem for ModeItem {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.name.clone()
    }

    fn value(&self) -> &SharedString {
        &self.name
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let sentence = div().text_size(TYPE_LABEL).text_color(muted).line_clamp(2);
        // The menu row cuts text to one line unless told otherwise, and every
        // row has to be the same height.
        div()
            .flex()
            .flex_col()
            .h(MENU_ROW_HEIGHT)
            .whitespace_normal()
            .child(self.name.clone())
            .child(sentence.child(self.sentence.clone()))
    }
}
