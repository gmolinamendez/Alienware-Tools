//! Profiles page. It shows the profiles the service holds and asks it to
//! change and save them. Nothing here is applied to the machine.

mod actions;
mod detail;
mod edit;
mod hardware;
mod look;
mod menus;
mod power;
#[cfg(test)]
mod sample;
#[cfg(test)]
mod tests;
mod view;
mod words;

use alien_core::{AppConfig, Profile, ProfileError, Profiles};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, ElementId, Entity, SharedString, Subscription, Task, Window};

use crate::components::reveal::Reveal;
use crate::service::{self, Request};
use hardware::Hardware;
use menus::{Menu, Menus};

const UNUSABLE: &str = "The settings file cannot be used, so no profile can be shown or changed.";

/// What the service holds, as far as the page has seen it.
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
    menus: Menus,
    /// Scrolls the page to the control the keyboard moved to.
    reveal: Reveal,
    /// Why the last edit did nothing.
    notice: Option<SharedString>,
    _probe: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = [
            cx.subscribe_in(&name, window, |page, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    page.rename(window, cx);
                }
            }),
            cx.observe_in(&service::state(cx), window, |page, _, window, cx| {
                page.follow(window, cx);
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
            menus: Menus::new(window, cx),
            reveal: Reveal::default(),
            notice: None,
            _probe: probe,
            _subscriptions: subscriptions,
        };
        page.follow(window, cx);
        page
    }

    /// Takes over what the service holds. The selected profile stays selected
    /// for as long as it exists.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let service = service::state(cx);
        let state = service.read(cx).config();
        if state.loading() {
            self.source = Source::Loading;
        } else if state.load_problem().is_some() {
            self.source = Source::Failed(UNUSABLE.into());
        } else {
            let new = state.config();
            let same = matches!(&self.source, Source::Ready(old) if old.profiles == new.profiles);
            let new = new.clone();
            let default = new.profiles.default_name().to_string();
            self.source = Source::Ready(new);
            if !same {
                if self.profile().is_none() {
                    self.selected = default;
                }
                self.show_selected(window, cx);
            }
        }
        cx.notify();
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
        cx.notify();
    }

    fn select(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = name;
        self.show_selected(window, cx);
    }

    /// Hands a changed list to the service, or says why it was refused.
    fn accept(&mut self, changed: Result<Profiles, ProfileError>, cx: &mut Context<Self>) -> bool {
        let accepted = changed.is_ok();
        match (changed, &mut self.source) {
            (Ok(profiles), Source::Ready(config)) => {
                config.profiles = profiles;
                self.notice = None;
                let request = Request::ChangeProfiles {
                    profiles: Box::new(config.profiles.clone()),
                    shared_fans: Box::new(config.shared_fans.clone()),
                };
                service::send(request, cx);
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
        self.set_mode(menu, byte, cx);
    }

    /// Changes the selected profile.
    fn change(&mut self, change: impl FnOnce(&mut Profile), cx: &mut Context<Self>) {
        if let Some(profiles) = self.profiles() {
            let changed = edit::update(profiles, &self.selected, change);
            self.accept(changed, cx);
        }
    }
}
