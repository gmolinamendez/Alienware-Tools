//! Power mode and fan curves. A profile holds both or neither.

use alien_core::{FanSettings, PowerModes, Profile};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Window};

use super::detail::{column, explained, note, section, with_reason};
use super::menus::Menu;
use super::{Page, words};
use crate::components::explain::explain;
use crate::components::explanations::profiles as texts;

impl Page {
    pub(super) fn power(
        &self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unusable = self.hardware.fans;
        let own = Switch::new("own-fans")
            .label("Give this profile its own power and fan settings")
            .checked(profile.fans.is_some())
            .disabled(unusable.is_some())
            .on_click(cx.listener(|page, &on: &bool, window, cx| {
                page.set_own_fans(on, window, cx);
            }));
        let explanation = if profile.fans.is_some() {
            "On: this profile has its own settings. Turning it off deletes its modes and curves."
        } else {
            "Off: the settings shared by all profiles are used."
        };
        let own = explain(
            "explain-own-fans",
            "Own settings",
            texts::KEEP_FAN_SETTINGS,
            own,
        );
        let own = explained(with_reason(own, unusable), explanation, cx);
        let body = column()
            .children(unusable.map(|reason| note(reason, cx)))
            .child(self.revealed("reveal-own-fans", own, window, cx));
        let Some(fans) = &profile.fans else {
            return section("Power mode", body, cx);
        };
        let without_plugged_in = fans.power_modes().is_none();
        let disabled = unusable.is_some();
        let body = body
            .child(self.menu(
                "Plugged in",
                Menu::PluggedIn,
                disabled,
                unusable,
                window,
                cx,
            ))
            .child(self.menu(
                "On battery",
                Menu::Battery,
                disabled || without_plugged_in,
                unusable,
                window,
                cx,
            ));
        section("Power mode", body, cx)
    }

    /// Turning the settings off asks first if there is something to lose.
    pub(super) fn set_own_fans(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let fans = self.profile().and_then(|profile| profile.fans.as_ref());
        if !on && fans.is_some_and(|fans| *fans != FanSettings::default()) {
            let change = format!(
                "The power modes and fan curves of \"{}\" are deleted.",
                self.selected
            );
            let title = "Use the shared settings";
            self.ask(
                title,
                "Delete",
                vec![change.into()],
                window,
                cx,
                |page, _, cx| {
                    page.change(|profile| profile.fans = None, cx);
                },
            );
        } else {
            self.change(|profile| profile.fans = on.then(FanSettings::default), cx);
        }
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
