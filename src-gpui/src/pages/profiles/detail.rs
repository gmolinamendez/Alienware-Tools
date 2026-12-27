//! The selected profile: the layout of its cards, its name and reset.

use alien_core::Profile;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::select::Select;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Div, Pixels, SharedString, Window, div, px};

use super::Page;
use super::actions::Group;
use super::menus::Menu;
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::locked::locked_control;
use crate::theme::size::*;

/// Wider cards put a control too far from its label.
pub(super) const DETAIL_WIDTH: Pixels = px(720.);
const LABEL_WIDTH: Pixels = px(200.);
const MENU_WIDTH: Pixels = px(240.);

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

/// A control with one sentence that says what it does.
pub(super) fn explained(
    control: impl IntoElement,
    sentence: &'static str,
    cx: &App,
) -> gpui_kit::Div {
    column()
        .gap(SPACE_1)
        .child(control)
        .child(note(sentence, cx))
}

impl Page {
    pub(super) fn detail(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(profile) = self.profile().cloned() else {
            return note("Select a profile.", cx).into_any_element();
        };
        self.menus.sync(&profile, window, cx);
        let notice = self.notice.clone();
        let warning = cx.theme().warning;
        column()
            .gap(SPACE_3)
            .max_w(DETAIL_WIDTH)
            .children(notice.map(|notice| div().text_color(warning).child(notice)))
            .child(self.naming(&profile, window, cx))
            .child(self.power(&profile, window, cx))
            .children(self.fans(&profile, cx))
            .child(self.lighting(&profile, window, cx))
            .child(self.screen(window, cx))
            .child(self.automatic(&profile, window, cx))
            .child(self.operations(window, cx))
            .into_any_element()
    }

    /// A menu with its label beside it.
    pub(super) fn menu(
        &self,
        label: &'static str,
        menu: Menu,
        disabled: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let select = Select::new(self.menus.state(menu))
            .accessibility_label(label)
            .disabled(disabled);
        let line = row()
            .child(div().w(LABEL_WIDTH).child(label))
            .child(div().w(MENU_WIDTH).child(select));
        self.revealed(("reveal-menu", menu as usize), line, window, cx)
    }

    /// A switch that stores what it shows in the selected profile.
    pub(super) fn switch(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        set: fn(&mut Profile, bool),
        cx: &mut Context<Self>,
    ) -> Switch {
        Switch::new(id)
            .label(label)
            .checked(on)
            .on_click(cx.listener(move |page, &on: &bool, _, cx| {
                page.change(|profile| set(profile, on), cx);
            }))
    }

    fn naming(
        &mut self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let apply = locked_control(
            "profile-apply",
            "Use this profile",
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
        let default = (!is_default).then(|| {
            secondary_button("profile-default", "Make default", cx)
                .on_click(cx.listener(|page, _, _, cx| page.make_default(cx)))
        });
        let name = Input::new(&self.name).aria_label("Profile name");
        let name = self.revealed("reveal-name", name, window, cx).flex_1();
        let rename = self.revealed("reveal-rename", rename, window, cx);
        let default = default.map(|button| self.revealed("reveal-default", button, window, cx));
        let apply = self.revealed("reveal-apply", apply, window, cx);
        let body = column()
            .child(row().child(name).child(rename))
            .child(row().children(default).child(apply))
            .when(is_default, |body| {
                body.child(note(
                    "This is the default profile: it is used when no other profile fits.",
                    cx,
                ))
            });
        section("Name", body, cx)
    }

    fn operations(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let buttons: Vec<_> = Group::ALL
            .into_iter()
            .enumerate()
            .map(|(position, (group, label))| {
                let button = secondary_button(("reset", position), label, cx).on_click(
                    cx.listener(move |page, _, window, cx| {
                        page.ask_to_reset(group, label, window, cx);
                    }),
                );
                self.revealed(("reveal-reset", position), button, window, cx)
            })
            .collect();
        section("Reset", row().children(buttons), cx)
    }
}
