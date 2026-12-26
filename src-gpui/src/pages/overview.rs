//! Overview page placeholder.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window};

use crate::components::empty::empty_state;

pub struct Page;

impl Page {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        empty_state(
            IconName::LayoutDashboard,
            "Overview is not built yet",
            "The hardware backend is not connected. Nothing is read or written.",
            cx,
        )
    }
}
