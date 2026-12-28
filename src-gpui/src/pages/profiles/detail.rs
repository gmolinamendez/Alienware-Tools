//! The selected profile: the layout of its cards, its name and reset.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::select::Select;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Div, Pixels, SharedString, Window, div, px};

use super::Page;
use super::menus::Menu;
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::explain::{Explain, explain};
use crate::components::explanations::profiles as texts;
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
        self.menus.sync(&profile, window, cx);
        let notice = self.notice.clone();
        let warning = cx.theme().warning;
        let lights =
            (!profile.lights.settings().is_empty()).then(|| self.lighting(&profile, window, cx));
        column()
            .gap(SPACE_3)
            .max_w(DETAIL_WIDTH)
            .children(notice.map(|notice| div().text_color(warning).child(notice)))
            .child(self.naming(window, cx))
            .child(self.power(&profile, window, cx))
            .children(self.fans(&profile, cx))
            .children(lights)
            .into_any_element()
    }

    /// A menu with its label beside it. `locked` says why it cannot be used.
    pub(super) fn menu(
        &self,
        label: &'static str,
        menu: Menu,
        disabled: bool,
        locked: Option<&'static str>,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let select = Select::new(self.menus.state(menu))
            .accessibility_label(label)
            .disabled(disabled);
        let text = match menu {
            Menu::PluggedIn => texts::PLUGGED_IN,
            Menu::Battery => texts::ON_BATTERY,
        };
        // Above, where it does not cover the open list.
        let select = explain(("explain-menu", menu as usize), label, text, select).above();
        let line = row()
            .child(div().w(LABEL_WIDTH).child(label))
            .child(div().w(MENU_WIDTH).child(with_reason(select, locked)));
        self.revealed(("reveal-menu", menu as usize), line, window, cx)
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
