//! Stands in for the Windows calls, so that the crate builds elsewhere.

use gpui_kit::Window;

use super::menu::{Command, Entry};

pub(super) struct Icon;

impl Icon {
    pub(super) fn add(
        _: String,
        _: Vec<Entry>,
        _: impl Fn(Command) + 'static,
    ) -> Result<Self, &'static str> {
        Err("there is no notification area here")
    }

    pub(super) fn is_up(&self) -> bool {
        false
    }

    pub(super) fn update(&self, _: String, _: Vec<Entry>) {}

    pub(super) fn say(&self, _: &str, _: &str) {}
}

pub(super) fn hide_window(_: &Window) {}

pub(super) fn show_window(window: &Window) {
    window.activate_window();
}
