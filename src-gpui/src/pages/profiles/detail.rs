//! The selected profile: general, fan settings, lighting and reset.

use alien_core::{FanSettings, PowerModes, Profile, RefreshRate};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Selectable as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, ElementId, SharedString, Window, div};

use super::actions::Group;
use super::{Page, words};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::locked::locked_control;
use crate::theme::size::*;

const REFRESH_RATES: [u16; 8] = [60, 90, 120, 144, 165, 240, 300, 360];

pub(super) fn section(title: &'static str, body: impl IntoElement, cx: &App) -> AnyElement {
    card(title, CardState::Ready(body.into_any_element()), cx).into_any_element()
}

pub(super) fn note(text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    div()
        .text_size(TYPE_LABEL)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(super) fn column() -> gpui_kit::Div {
    div().flex().flex_col().gap(SPACE_2)
}

pub(super) fn row() -> gpui_kit::Div {
    div().flex().flex_wrap().items_center().gap(SPACE_2)
}

/// One button of a row where one is picked.
pub(super) fn choice(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    picked: bool,
    cx: &App,
) -> Button {
    secondary_button(id, label, cx).selected(picked)
}

impl Page {
    pub(super) fn detail(
        &mut self,
        stacked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(profile) = self.profile().cloned() else {
            return note("Select a profile.", cx).into_any_element();
        };
        let left = column()
            .gap(SPACE_3)
            .child(self.general(&profile, window, cx))
            .child(self.fans(&profile, cx))
            .child(self.lighting(&profile, cx))
            .child(self.operations(cx));
        let right = column()
            .gap(SPACE_3)
            .child(self.triggers(&profile, cx))
            .child(self.applications(&profile, cx));
        let notice = self.notice.clone();
        let warning = cx.theme().warning;
        let columns = div()
            .flex()
            .gap(SPACE_3)
            .when(stacked, |columns| columns.flex_col())
            .when(!stacked, |columns| columns.items_start())
            .child(left.when(!stacked, |left| left.flex_1().min_w_0()))
            .child(right.when(!stacked, |right| right.flex_1().min_w_0()));
        column()
            .children(notice.map(|notice| div().text_color(warning).child(notice)))
            .child(columns)
            .into_any_element()
    }

    fn general(
        &mut self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let apply = locked_control(
            "profile-apply",
            "Activate",
            "Read-only. Profiles cannot be applied yet.",
            window,
            cx,
        )
        .into_any_element();
        let is_default = self
            .profiles()
            .is_some_and(|profiles| profiles.default_name() == profile.name);
        let rename = secondary_button("profile-rename", "Rename", cx)
            .on_click(cx.listener(|page, _, window, cx| page.rename(window, cx)));
        let default = secondary_button("profile-default", "Make default", cx)
            .disabled(is_default)
            .on_click(cx.listener(|page, _, _, cx| page.make_default(cx)));
        let switch = |id: &'static str,
                      label: &'static str,
                      on: bool,
                      set: fn(&mut Profile, bool),
                      cx: &mut Context<Self>| {
            Switch::new(id)
                .label(label)
                .checked(on)
                .on_click(cx.listener(move |page, &on: &bool, _, cx| {
                    page.change(|profile| set(profile, on), cx);
                }))
        };
        let body = column()
            .child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.name).aria_label("Profile name")),
                    )
                    .child(rename),
            )
            .child(row().child(default).child(apply))
            .child(switch(
                "priority",
                "Priority profile",
                profile.priority,
                |p, on| p.priority = on,
                cx,
            ))
            .child(switch(
                "dim",
                "Dim lights",
                profile.dim_lights,
                |p, on| p.dim_lights = on,
                cx,
            ))
            .child(switch(
                "effects",
                "Software effects",
                profile.software_effects,
                |p, on| p.software_effects = on,
                cx,
            ))
            .child(note("Display refresh rate", cx))
            .child(self.refresh_rates(profile.refresh_rate, cx));
        section("General", body, cx)
    }

    fn refresh_rates(
        &self,
        current: Option<RefreshRate>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current = current.map(RefreshRate::hertz);
        let rates = std::iter::once(None).chain(REFRESH_RATES.map(Some));
        let buttons: Vec<_> = rates
            .map(|rate| {
                let label = rate.map_or_else(|| "Keep".to_string(), |hz| format!("{hz} Hz"));
                let id = ("rate", usize::from(rate.unwrap_or(0)));
                choice(id, label, rate == current, cx).on_click(cx.listener(
                    move |page, _, _, cx| {
                        let rate = rate.and_then(|hz| RefreshRate::try_from(hz).ok());
                        page.change(|profile| profile.refresh_rate = rate, cx);
                    },
                ))
            })
            .collect();
        row().children(buttons)
    }

    fn fans(&self, profile: &Profile, cx: &mut Context<Self>) -> AnyElement {
        let unusable = self.hardware.fans;
        let keep = Switch::new("keep-fans")
            .label("Keep fan settings in this profile")
            .checked(profile.fans.is_some())
            .disabled(unusable.is_some())
            .on_click(cx.listener(|page, &on: &bool, _, cx| {
                page.change(|profile| profile.fans = on.then(FanSettings::default), cx);
            }));
        let mut body = column()
            .children(unusable.map(|reason| note(reason, cx)))
            .child(keep);
        let Some(fans) = &profile.fans else {
            return section(
                "Fans",
                body.child(note("The shared fan settings apply.", cx)),
                cx,
            );
        };
        let modes = fans.power_modes();
        body = body
            .child(note("Power mode on AC", cx))
            .child(self.modes(false, modes, cx))
            .child(note("Power mode on battery", cx))
            .child(self.modes(true, modes, cx));
        let curves = fans
            .curves()
            .iter()
            .map(|saved| note(words::curve(saved), cx));
        body = body.children(curves.collect::<Vec<_>>()).child(note(
            "Curves are edited on the Fans page. TCC and XMP are never part of a profile.",
            cx,
        ));
        section("Fans", body, cx)
    }

    /// The AC row offers "leave as is"; the battery row "same as AC".
    fn modes(
        &self,
        battery: bool,
        current: Option<PowerModes>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let picked = if battery {
            current.and_then(|modes| modes.battery)
        } else {
            current.map(|modes| modes.ac)
        };
        let none = if battery { "Same as AC" } else { "Leave as is" };
        let disabled = self.hardware.fans.is_some() || (battery && current.is_none());
        let options = std::iter::once(None).chain(words::POWER_MODES.map(Some));
        let buttons: Vec<_> = options
            .map(|raw| {
                let label = raw.map_or_else(|| none.to_string(), words::power_mode);
                let group = if battery { "battery-mode" } else { "ac-mode" };
                let id = (group, raw.map_or(usize::MAX, usize::from));
                choice(id, label, raw == picked, cx)
                    .disabled(disabled)
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.set_mode(battery, raw, cx);
                    }))
            })
            .collect();
        row().children(buttons)
    }

    fn set_mode(&mut self, battery: bool, raw: Option<u8>, cx: &mut Context<Self>) {
        let Some(fans) = self.profile().and_then(|profile| profile.fans.as_ref()) else {
            return;
        };
        let modes = match (battery, fans.power_modes(), raw) {
            (true, Some(modes), battery) => Some(PowerModes { battery, ..modes }),
            (true, None, _) => None,
            (false, modes, Some(ac)) => Some(PowerModes {
                ac,
                battery: modes.and_then(|modes| modes.battery),
            }),
            (false, _, None) => None,
        };
        // The curves were accepted once, so they are accepted again.
        if let Ok(fans) = FanSettings::new(modes, fans.curves().to_vec()) {
            self.change(|profile| profile.fans = Some(fans), cx);
        }
    }

    fn lighting(&self, profile: &Profile, cx: &mut Context<Self>) -> AnyElement {
        let lights = profile.lights.settings();
        let body = column()
            .children(self.hardware.lights.map(|reason| note(reason, cx)))
            .children(
                lights
                    .iter()
                    .map(|setting| note(words::light(setting), cx))
                    .collect::<Vec<_>>(),
            )
            .when(lights.is_empty(), |body| {
                body.child(note("This profile sets no lights.", cx))
            })
            .child(note("Power-button lights are never part of a profile.", cx));
        section("Colour lighting", body, cx)
    }

    fn operations(&self, cx: &mut Context<Self>) -> AnyElement {
        let buttons: Vec<_> = Group::ALL
            .into_iter()
            .enumerate()
            .map(|(position, (group, label))| {
                secondary_button(("reset", position), label, cx).on_click(cx.listener(
                    move |page, _, window, cx| page.ask_to_reset(group, label, window, cx),
                ))
            })
            .collect();
        section("Reset", row().children(buttons), cx)
    }
}
