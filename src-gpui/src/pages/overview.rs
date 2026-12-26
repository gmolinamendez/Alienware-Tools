//! Overview page. For now it only shows the power mode picker, with made-up
//! data: nothing is read from or written to hardware.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window, div};

use crate::components::card::{CardState, card};
use crate::components::power_mode::{power_mode_picker, sample_modes};
use crate::theme::size::*;

pub struct Page;

impl Page {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let modes = sample_modes();
        let picker = power_mode_picker(&modes, Some(1), cx).into_any_element();
        div()
            .id("overview")
            .size_full()
            .overflow_y_scroll()
            .p(SPACE_4)
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .bg(cx.theme().background)
            .child(card(
                "Power mode (sample data)",
                CardState::Ready(picker),
                cx,
            ))
    }
}
