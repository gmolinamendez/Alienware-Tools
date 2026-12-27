//! Lights and screen.

use alien_core::Profile;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Window};

use super::detail::{column, explained, note, section};
use super::menus::Menu;
use super::{Page, words};

impl Page {
    pub(super) fn lighting(
        &self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lights = profile.lights.settings();
        let dim = self.switch(
            "dim",
            "Dim the lights",
            profile.dim_lights,
            |profile, on| profile.dim_lights = on,
            cx,
        );
        let effects = self.switch(
            "effects",
            "Live light effects",
            profile.software_effects,
            |profile, on| profile.software_effects = on,
            cx,
        );
        let lines: Vec<_> = lights
            .iter()
            .map(|setting| note(words::light(setting), cx).into_any_element())
            .collect();
        let dim = explained(dim, "All lights are dimmed while this profile is used.", cx);
        let effects = explained(
            effects,
            "Lights can follow the screen, sound or system load.",
            cx,
        );
        let dim = self.revealed("reveal-dim", dim, window, cx);
        let effects = self.revealed("reveal-effects", effects, window, cx);
        let body = column()
            .children(self.hardware.lights.map(|reason| note(reason, cx)))
            .child(dim)
            .child(effects)
            .children(lines)
            .when(lights.is_empty(), |body| {
                body.child(note("This profile changes no light colours.", cx))
            });
        section("Lights", body, cx)
    }

    pub(super) fn screen(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = column().child(self.menu("Refresh rate", Menu::Refresh, false, window, cx));
        section("Screen", body, cx)
    }
}
