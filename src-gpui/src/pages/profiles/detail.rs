//! The selected profile: the layout of its cards, its name and reset.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Pixels, SharedString, Window, div, px};

use super::Page;
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::explain::{Explain, explain};
use crate::components::explanations::profiles as texts;
use crate::theme::size::*;

/// Wide enough for the five choices in one row. Wider cards put a control too
/// far from its label.
pub(super) const DETAIL_WIDTH: Pixels = px(1100.);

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

/// Adds why a control is locked, after what it does.
pub(super) fn with_reason(explained: Explain, locked: Option<&'static str>) -> Explain {
    match locked {
        Some(reason) => explained.then(reason),
        None => explained,
    }
}

impl Page {
    pub(super) fn detail(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(profile) = self.profile().cloned() else {
            return note("Select a profile.", cx).into_any_element();
        };
        self.menu.sync(&profile, window, cx);
        let notice = self.notice.clone();
        let warning = cx.theme().warning;
        let lights =
            (!profile.lights.settings().is_empty()).then(|| self.lighting(&profile, window, cx));
        column()
            .gap(SPACE_3)
            .max_w(DETAIL_WIDTH)
            .children(notice.map(|notice| div().text_color(warning).child(notice)))
            .child(self.naming(window, cx))
            // "Use this profile" needs a choice first, so it comes after the choices.
            .child(self.power(&profile, window, cx))
            .children(self.fans(&profile, window, cx))
            .child(self.use_section(&profile, window, cx))
            .children(lights)
            .into_any_element()
    }

    fn naming(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rename = secondary_button("profile-rename", "Rename", cx).on_click(cx.listener(
            |page, _, window, cx| {
                page.rename(window, cx);
            },
        ));
        let name = Input::new(&self.name).aria_label("Profile name");
        let name = explain("explain-name", "Profile name", texts::NAME, name);
        let rename = explain("explain-rename", "Rename", texts::RENAME, rename);
        let name = self.revealed("reveal-name", name, window, cx).flex_1();
        let rename = self.revealed("reveal-rename", rename, window, cx);
        section("Name", row().child(name).child(rename), cx)
    }
}
