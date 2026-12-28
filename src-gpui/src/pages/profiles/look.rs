//! The light colours a profile holds.

use alien_core::Profile;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Window};

use super::detail::{column, note, row, section};
use super::{Page, words};
use crate::components::button::secondary_button;
use crate::components::explain::explain;
use crate::components::explanations::profiles as texts;

impl Page {
    pub(super) fn lighting(
        &self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lines: Vec<_> = profile
            .lights
            .settings()
            .iter()
            .map(|setting| note(words::light(setting), cx).into_any_element())
            .collect();
        let reset = secondary_button("reset-lights", "Reset light colours", cx)
            .on_click(cx.listener(|page, _, window, cx| page.ask_to_reset_lights(window, cx)));
        let reset = explain(
            "explain-reset-lights",
            "Reset light colours",
            texts::RESET_LIGHTS,
            reset,
        );
        let reset = self.revealed("reveal-reset-lights", reset, window, cx);
        let body = column()
            .children(self.hardware.lights.map(|reason| note(reason, cx)))
            .children(lines)
            .child(row().child(reset));
        section("Light colours", body, cx)
    }
}
