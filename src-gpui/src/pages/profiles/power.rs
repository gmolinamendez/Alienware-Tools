//! Power mode and fan curves. A profile holds both or neither.

use alien_core::{FanSettings, PowerModes, Profile};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context};

use super::detail::{column, explained, note, section};
use super::menus::Menu;
use super::{Page, words};

impl Page {
    pub(super) fn power(&self, profile: &Profile, cx: &mut Context<Self>) -> AnyElement {
        let unusable = self.hardware.fans;
        let own = Switch::new("own-fans")
            .label("Give this profile its own power and fan settings")
            .checked(profile.fans.is_some())
            .disabled(unusable.is_some())
            .on_click(cx.listener(|page, &on: &bool, _, cx| {
                page.change(|profile| profile.fans = on.then(FanSettings::default), cx);
            }));
        let body = column()
            .children(unusable.map(|reason| note(reason, cx)))
            .child(explained(
                own,
                "Off: the settings shared by all profiles are used. Turning it off deletes this \
                 profile's modes and curves.",
                cx,
            ));
        let Some(fans) = &profile.fans else {
            return section("Power mode", body, cx);
        };
        let without_plugged_in = fans.power_modes().is_none();
        let body = body
            .child(self.menu("Plugged in", Menu::PluggedIn, unusable.is_some()))
            .child(self.menu(
                "On battery",
                Menu::Battery,
                unusable.is_some() || without_plugged_in,
            ));
        section("Power mode", body, cx)
    }

    /// Nothing to show unless the profile holds curves.
    pub(super) fn fans(&self, profile: &Profile, cx: &mut Context<Self>) -> Option<AnyElement> {
        let curves = profile.fans.as_ref()?.curves();
        if curves.is_empty() {
            return None;
        }
        let lines: Vec<_> = curves
            .iter()
            .map(|saved| note(words::curve(saved, &self.hardware.fan_names), cx))
            .collect();
        Some(section("Fans", column().children(lines), cx))
    }

    /// The battery mode only exists beside a plugged-in one.
    pub(super) fn set_mode(&mut self, menu: Menu, raw: Option<u8>, cx: &mut Context<Self>) {
        let Some(fans) = self.profile().and_then(|profile| profile.fans.as_ref()) else {
            return;
        };
        let modes = match (menu, fans.power_modes(), raw) {
            (Menu::Battery, Some(modes), battery) => Some(PowerModes { battery, ..modes }),
            (Menu::PluggedIn, modes, Some(ac)) => Some(PowerModes {
                ac,
                battery: modes.and_then(|modes| modes.battery),
            }),
            _ => None,
        };
        // The curves were accepted once, so they are accepted again.
        if let Ok(fans) = FanSettings::new(modes, fans.curves().to_vec()) {
            self.change(|profile| profile.fans = Some(fans), cx);
        }
    }
}
