//! Profiles page. It edits drafts of the profile list; it saves nothing and
//! applies nothing.

mod actions;
mod automatic;
mod detail;
mod edit;
mod hardware;
mod look;
mod menus;
mod power;
mod sample;
#[cfg(test)]
mod tests;
mod view;
mod words;

use std::num::NonZeroU8;

use alien_core::{AppConfig, Profile, ProfileError, Profiles, RefreshRate};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, ElementId, Entity, SharedString, Subscription, Task, Window};

use crate::components::reveal::Reveal;
use hardware::Hardware;
use menus::{Menu, Menus};

/// The saved file, as far as the page knows it.
enum Source {
    Loading,
    Ready(AppConfig),
    Failed(SharedString),
}

pub struct Page {
    source: Source,
    /// Name of the profile shown.
    selected: String,
    hardware: Hardware,
    name: Entity<InputState>,
    application: Entity<InputState>,
    menus: Menus,
    /// Scrolls the page to the control the keyboard moved to.
    reveal: Reveal,
    /// Whether the automatic switching options are shown.
    automatic_open: bool,
    /// Why the typed program was not added.
    path_error: Option<SharedString>,
    /// Why the last edit did nothing.
    notice: Option<SharedString>,
    _probe: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let application =
            cx.new(|cx| InputState::new(window, cx).placeholder("C:\\Games\\game.exe"));
        let subscriptions = [
            cx.subscribe_in(&name, window, |page, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    page.rename(window, cx);
                }
            }),
            cx.subscribe_in(&application, window, |page, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    page.add_application(window, cx);
                }
            }),
        ];
        let backend = crate::backend::backend(cx);
        let probe = cx.background_spawn(async move { hardware::probe(backend.as_ref()) });
        let probe = cx.spawn(async move |page, cx| {
            let hardware = probe.await;
            // Fails only if the page is gone.
            let _ = page.update(cx, |page, cx| {
                page.hardware = hardware;
                cx.notify();
            });
        });
        let mut page = Self {
            source: Source::Loading,
            selected: String::new(),
            hardware: Hardware::default(),
            name,
            application,
            menus: Menus::new(window, cx),
            reveal: Reveal::default(),
            automatic_open: false,
            path_error: None,
            notice: None,
            _probe: probe,
            _subscriptions: subscriptions,
        };
        page.set_config(Ok(sample::config()), window, cx);
        page
    }

    /// Takes the saved file, or why it could not be read.
    pub fn set_config(
        &mut self,
        config: Result<AppConfig, SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.source = match config {
            Ok(config) => {
                self.selected = config.profiles.default_name().to_string();
                Source::Ready(config)
            }
            Err(message) => Source::Failed(message),
        };
        self.show_selected(window, cx);
    }

    fn profiles(&self) -> Option<&Profiles> {
        match &self.source {
            Source::Ready(config) => Some(&config.profiles),
            _ => None,
        }
    }

    fn profile(&self) -> Option<&Profile> {
        let mut list = self.profiles()?.list().iter();
        list.find(|profile| profile.name == self.selected)
    }

    /// Puts the selected profile's name in the name field.
    fn show_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.selected.clone();
        self.name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        self.notice = None;
        self.path_error = None;
        cx.notify();
    }

    fn select(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = name;
        self.automatic_open = false;
        self.application
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.show_selected(window, cx);
    }

    /// Keeps a changed list, or says why it was refused.
    fn accept(&mut self, changed: Result<Profiles, ProfileError>, cx: &mut Context<Self>) -> bool {
        let accepted = changed.is_ok();
        match (changed, &mut self.source) {
            (Ok(profiles), Source::Ready(config)) => {
                config.profiles = profiles;
                self.notice = None;
            }
            (Err(error), _) => self.notice = Some(error.to_string().into()),
            _ => {}
        }
        cx.notify();
        accepted
    }

    /// A control the page scrolls to when the keyboard moves to it. One block
    /// per control: a whole card can be taller than the window.
    fn revealed(
        &self,
        id: impl Into<ElementId>,
        control: impl IntoElement,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let block = self.reveal.block(id, window, cx);
        block.flex().flex_col().child(control)
    }

    /// Stores what was chosen in a menu.
    fn pick(&mut self, menu: Menu, value: Option<u16>, cx: &mut Context<Self>) {
        let byte = value.and_then(|value| u8::try_from(value).ok());
        self.menus.forget(menu);
        cx.notify();
        match menu {
            Menu::Refresh => {
                let rate = value.and_then(|hz| RefreshRate::try_from(hz).ok());
                self.change(|profile| profile.refresh_rate = rate, cx);
            }
            Menu::PluggedIn | Menu::Battery => self.set_mode(menu, byte, cx),
            Menu::Key => {
                let key = byte.and_then(NonZeroU8::new);
                self.change(|profile| profile.triggers.key = key, cx);
            }
        }
    }

    /// Changes the selected profile.
    fn change(&mut self, change: impl FnOnce(&mut Profile), cx: &mut Context<Self>) {
        if let Some(profiles) = self.profiles() {
            let changed = edit::update(profiles, &self.selected, change);
            self.accept(changed, cx);
        }
    }
}
