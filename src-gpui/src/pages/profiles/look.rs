//! The light colours a profile holds.

use alien_core::Profile;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context};

use super::detail::{column, note, section};
use super::{Page, words};

impl Page {
    pub(super) fn lighting(&self, profile: &Profile, cx: &mut Context<Self>) -> AnyElement {
        let lines: Vec<_> = profile
            .lights
            .settings()
            .iter()
            .map(|setting| note(words::light(setting), cx).into_any_element())
            .collect();
        let body = column()
            .children(self.hardware.lights.map(|reason| note(reason, cx)))
            .children(lines);
        section("Light colours", body, cx)
    }
}
