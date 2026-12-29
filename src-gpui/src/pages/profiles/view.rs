//! Page layout, the profile list and the states without a profile file.

use alien_core::Profiles;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Selectable as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Pixels, SharedString, Window, div, px};

use super::detail::DETAIL_WIDTH;
use super::{Page, Source, edit};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::explain::explain;
use crate::components::explanations::profiles as texts;
use crate::service;
use crate::theme::size::*;

const RAIL: Pixels = px(280.);
const WIDE_RAIL: Pixels = px(360.);
/// Below this window width the page is one column.
const STACKED_BELOW: Pixels = px(1280.);

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = window.viewport_size().width;
        let stacked = width < STACKED_BELOW;
        let rail = if width >= WIDE_WINDOW {
            WIDE_RAIL
        } else {
            RAIL
        };
        let body = match &self.source {
            Source::Loading => card("Profiles", CardState::Loading, cx).into_any_element(),
            Source::Failed(message) => {
                let state = CardState::Empty(message.clone());
                card("Profiles could not be read", state, cx).into_any_element()
            }
            Source::Ready(config) => {
                let profiles = config.profiles.clone();
                self.ready(&profiles, rail, stacked, window, cx)
            }
        };
        let save = self.save_bar(cx);
        let content = div()
            .flex_shrink_0()
            .p(SPACE_4)
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(
                "A profile keeps power, fan and light settings together. Using one sets \
                 the power mode and the cooling, not the lights.",
            )
            .child(body);
        let scrolled = div()
            .id("profiles-page")
            .track_scroll(&self.reveal.scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(content);
        // The save bar stays in view below the page. At the bottom, it does not
        // move what is under the pointer when it appears.
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(scrolled)
            .children(save)
    }
}

impl Page {
    /// Why the last edit or Save was refused, since the details that also say
    /// it can be scrolled out of view.
    pub(super) fn save_bar_text(&self) -> SharedString {
        let unsaved = || "You have changes that are not saved.".into();
        self.notice.clone().unwrap_or_else(unsaved)
    }

    /// There only while something is not saved and can be: with an unusable
    /// file the service saves nothing. Why a save failed is said by the
    /// service's banner.
    pub(super) fn save_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let service = service::state(cx);
        let state = service.read(cx).config();
        if !state.unsaved() || state.load_problem().is_some() {
            return None;
        }
        let save = state.has_store().then(|| {
            // Not primary: "Use this profile" is the one primary action here.
            let save = secondary_button("profiles-save", "Save", cx)
                .on_click(cx.listener(|page, _, window, cx| page.save(window, cx)));
            // Above: the bar is at the bottom of the window.
            explain("explain-save", "Save", texts::SAVE, save).above()
        });
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap(SPACE_3)
                .px(SPACE_4)
                .py(SPACE_2)
                .border_t_1()
                .border_color(cx.theme().border)
                .child(self.save_bar_text())
                .children(save),
        )
    }

    fn ready(
        &mut self,
        profiles: &Profiles,
        rail: Pixels,
        stacked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = self.list(profiles, stacked, window, cx);
        let detail = self.detail(window, cx);
        div()
            .flex()
            .gap(SPACE_3)
            .when(stacked, |page| page.flex_col())
            .when(!stacked, |page| page.items_start())
            .child(
                div()
                    .flex_shrink_0()
                    .when(!stacked, |list| list.w(rail))
                    .when(stacked, |list| list.max_w(DETAIL_WIDTH))
                    .child(list),
            )
            .child(div().flex_1().min_w_0().child(detail))
            .into_any_element()
    }

    fn list(
        &self,
        profiles: &Profiles,
        stacked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let rows: Vec<_> = profiles
            .list()
            .iter()
            .enumerate()
            .map(|(position, profile)| {
                let name = profile.name.clone();
                let selected = name == self.selected;
                let label = name.clone();
                let button = secondary_button(("profile", position), name.clone(), cx)
                    .when(selected, |button| button.primary())
                    .selected(selected)
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.select(name.clone(), window, cx);
                    }));
                let id = ("explain-profile", position);
                let button = explain(id, label, texts::PROFILE, button);
                self.revealed(("reveal-profile", position), button, window, cx)
            })
            .collect();
        let add = secondary_button("profile-add", "New profile", cx)
            .on_click(cx.listener(|page, _, window, cx| page.add_profile(window, cx)));
        let remove = secondary_button("profile-remove", "Remove", cx)
            .disabled(!edit::can_remove(profiles, &self.selected))
            .on_click(cx.listener(|page, _, window, cx| page.ask_to_remove(window, cx)));
        let add = explain("explain-add", "New profile", texts::ADD, add);
        let remove = explain("explain-remove", "Remove", texts::REMOVE, remove);
        let add = self.revealed("reveal-profile-add", add, window, cx);
        let remove = self.revealed("reveal-profile-remove", remove, window, cx);
        let kept = profiles.list().len() > 1 && profiles.default_name() == self.selected;
        let muted = cx.theme().muted_foreground;
        let note = |text: &'static str| div().text_size(TYPE_LABEL).text_color(muted).child(text);
        let body = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .when(!stacked, |rows| rows.flex_col())
                    .children(rows),
            )
            .child(div().flex().gap(SPACE_2).child(add).child(remove))
            .when(profiles.list().len() == 1, |body| {
                body.child(note("A new profile starts as a copy of this one."))
            })
            .when(kept, |body| {
                body.child(note("This profile cannot be removed."))
            });
        card("Profiles", CardState::Ready(body.into_any_element()), cx).into_any_element()
    }
}
