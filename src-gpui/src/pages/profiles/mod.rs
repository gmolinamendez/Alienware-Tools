//! Profiles page. It shows the profiles the service holds and asks it to
//! change and save them. Only "Use this profile" writes to the machine.

mod actions;
mod apply_words;
mod choice;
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
mod use_profile;
mod view;
mod words;

use alien_core::{AppConfig, Profile, ProfileError, Profiles};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, ElementId, Entity, SharedString, Subscription, Window};

use crate::components::reveal::Reveal;
use crate::components::simple_choices::SimpleChoice;
use crate::service::{self, NameDraft, Request};
use hardware::Hardware;
use menus::ModeMenu;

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
    menu: ModeMenu,
    /// Whether the settings "Custom" opens are on screen.
    custom_open: bool,
    /// Scrolls the page to the control the keyboard moved to.
    reveal: Reveal,
    using: use_profile::Using,
    /// Why the last edit did nothing.
    notice: Option<SharedString>,
    _subscriptions: [Subscription; 3],
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = [
            cx.subscribe_in(&name, window, |page, _, event, window, cx| {
                // Leaving the field applies the name, so that closing the window
                // later does not drop it.
                match event {
                    InputEvent::PressEnter { .. } => {
                        page.rename(window, cx);
                    }
                    // Switching to another program blurs the field too, maybe
                    // halfway through a name.
                    InputEvent::Blur if window.is_window_active() => {
                        page.rename(window, cx);
                    }
                    InputEvent::Change => page.draft_name(cx),
                    _ => {}
                }
            }),
            cx.observe_in(&service::state(cx), window, |page, _, window, cx| {
                page.follow(window, cx);
            }),
            // A page that goes away takes its typed name with it.
            cx.on_release(|_, cx| service::send(Request::NameDraft(None), cx)),
        ];
        let mut page = Self {
            source: Source::Loading,
            selected: String::new(),
            hardware: Hardware::default(),
            name,
            menu: ModeMenu::new(window, cx),
            custom_open: false,
            reveal: Reveal::default(),
            using: Default::default(),
            notice: None,
            _subscriptions: subscriptions,
        };
        page.follow(window, cx);
        page
    }

    /// Takes over what the service holds. The selected profile stays selected
    /// for as long as it exists.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let service = service::state(cx);
        self.hardware = Hardware::from_service(service.read(cx));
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
                    // Closing may just have applied the typed name.
                    let typed = self.typed_name(cx);
                    let renamed = self.profiles().is_some_and(|profiles| {
                        profiles.list().iter().any(|profile| profile.name == typed)
                    });
                    self.selected = if renamed { typed } else { default };
                    self.open_if_custom();
                }
                self.show_selected(window, cx);
            }
        }
        self.forget_result_when_off(cx);
        self.send_waiting_use(cx);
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

    fn typed_name(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_string()
    }

    /// Tells the service what the name field holds, so that closing the window
    /// does not drop it.
    fn draft_name(&self, cx: &mut Context<Self>) {
        let draft = self.profile().map(|profile| NameDraft {
            from: profile.name.clone(),
            to: self.typed_name(cx),
        });
        service::send(Request::NameDraft(draft), cx);
    }

    /// Puts the selected profile's name in the name field.
    fn show_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.selected.clone();
        self.name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        self.notice = None;
        service::send(Request::NameDraft(None), cx);
        cx.notify();
    }

    fn select(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = name;
        self.using.forget_problem();
        self.open_if_custom();
        self.show_selected(window, cx);
    }

    /// For a newly shown profile. Editing it leaves "Custom" as the user has it.
    fn open_if_custom(&mut self) {
        let fans = self.profile().and_then(|profile| profile.fans.as_ref());
        self.custom_open = choice::marked(fans) == Some(SimpleChoice::Custom);
    }

    /// Hands a changed list to the service, or says why it was refused.
    fn accept(&mut self, changed: Result<Profiles, ProfileError>, cx: &mut Context<Self>) -> bool {
        let accepted = changed.is_ok();
        match (changed, &mut self.source) {
            (Ok(profiles), Source::Ready(config)) => {
                config.profiles = profiles;
                self.notice = None;
                let profiles = Box::new(config.profiles.clone());
                service::send(Request::ChangeProfiles(profiles), cx);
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

    /// Stores what was chosen in the mode menu.
    fn pick_mode(&mut self, value: Option<u16>, cx: &mut Context<Self>) {
        let byte = value.and_then(|value| u8::try_from(value).ok());
        self.menu.forget();
        cx.notify();
        self.set_mode(byte, cx);
    }

    /// Changes the selected profile.
    fn change(&mut self, change: impl FnOnce(&mut Profile), cx: &mut Context<Self>) {
        if let Some(profiles) = self.profiles() {
            let changed = edit::update(profiles, &self.selected, change);
            self.accept(changed, cx);
        }
    }
}
