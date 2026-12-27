//! What the buttons do.

use alien_core::{Profile, ProfileLights};
use gpui_kit::{App, Context, SharedString, Window};

use super::{Page, edit};
use crate::components::confirm::{Confirmation, confirm};
use crate::service::{self, Request};

/// The values of one part of the page, to put back to what a new profile holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Power,
    Lights,
}

impl Group {
    pub const ALL: [(Self, &'static str); 2] = [
        (Self::Power, "Reset power and fans"),
        (Self::Lights, "Reset light colours"),
    ];

    pub fn reset(self, profile: &mut Profile) {
        match self {
            Self::Power => profile.fans = None,
            Self::Lights => profile.lights = ProfileLights::default(),
        }
    }
}

impl Page {
    pub(super) fn add_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(profiles) = self.profiles() else {
            return;
        };
        match edit::add_copy(profiles, &self.selected) {
            Ok((profiles, name)) => {
                if self.accept(Ok(profiles), cx) {
                    self.select(name, window, cx);
                }
            }
            Err(error) => {
                self.accept(Err(error), cx);
            }
        }
    }

    pub(super) fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.name.read(cx).value().trim().to_string();
        let Some(profiles) = self.profiles() else {
            return;
        };
        if typed == self.selected {
            return;
        }
        let changed = edit::rename(profiles, &self.selected, &typed);
        if self.accept(changed, cx) {
            self.selected = typed;
            self.show_selected(window, cx);
        }
    }

    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        service::send(Request::SaveConfig, cx);
    }

    pub(super) fn ask_to_remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.selected.clone();
        let changes = vec![format!("The profile \"{name}\" is removed.").into()];
        self.ask("Remove profile", "Remove", changes, window, cx, {
            move |page, window, cx| {
                let Some(profiles) = page.profiles() else {
                    return;
                };
                let next = profiles.default_name().to_string();
                let changed = edit::remove(profiles, &name);
                if page.accept(changed, cx) {
                    page.select(next, window, cx);
                }
            }
        });
    }

    pub(super) fn ask_to_reset(
        &mut self,
        group: Group,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let change = format!(
            "{label} of \"{}\" to a new profile's values.",
            self.selected
        );
        self.ask(label, "Reset", vec![change.into()], window, cx, {
            move |page, _, cx| page.change(|profile| group.reset(profile), cx)
        });
    }

    pub(super) fn ask(
        &mut self,
        title: &'static str,
        action: &'static str,
        changes: Vec<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let confirmation = Confirmation {
            title: title.into(),
            changes,
            action: action.into(),
            destructive: true,
        };
        let page = cx.entity();
        let apply = move |window: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| then(page, window, cx));
        };
        confirm(confirmation, apply, window, cx);
    }
}
