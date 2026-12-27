//! What the buttons do.

use alien_core::ProfileLights;
use gpui_kit::{App, Context, SharedString, Window};

use super::{Page, edit};
use crate::components::confirm::{Confirmation, confirm};
use crate::service::{self, Request};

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

    /// Gives the profile the typed name. False if the name was refused.
    pub(super) fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let typed = self.name.read(cx).value().trim().to_string();
        let Some(profiles) = self.profiles() else {
            return false;
        };
        if typed == self.selected {
            return true;
        }
        let changed = edit::rename(profiles, &self.selected, &typed);
        let accepted = self.accept(changed, cx);
        if accepted {
            self.selected = typed;
            self.show_selected(window, cx);
        }
        accepted
    }

    /// A name still in the field is part of what the user wants saved.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rename(window, cx) {
            service::send(Request::SaveConfig, cx);
        }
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

    pub(super) fn ask_to_reset_lights(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let change = format!("The light colours of \"{}\" are removed.", self.selected);
        let title = "Reset light colours";
        self.ask(
            title,
            "Reset",
            vec![change.into()],
            window,
            cx,
            |page, _, cx| {
                page.change(|profile| profile.lights = ProfileLights::default(), cx);
            },
        );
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
