//! What the buttons do.

use alien_core::{Applications, Profile};
use gpui_kit::{App, Context, SharedString, Window};

use super::{Page, edit};
use crate::components::confirm::{Confirmation, confirm};

/// The values of one part of the page, to put back to what a new profile holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Power,
    Lights,
    Screen,
    Automatic,
}

impl Group {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Power, "Reset power and fans"),
        (Self::Lights, "Reset lights"),
        (Self::Screen, "Reset screen"),
        (Self::Automatic, "Reset automatic switching"),
    ];

    pub fn reset(self, profile: &mut Profile) {
        let fresh = Profile::new(profile.name.clone());
        match self {
            Self::Power => profile.fans = fresh.fans,
            Self::Lights => {
                profile.lights = fresh.lights;
                profile.dim_lights = fresh.dim_lights;
                profile.software_effects = fresh.software_effects;
            }
            Self::Screen => profile.refresh_rate = fresh.refresh_rate,
            Self::Automatic => {
                profile.triggers = fresh.triggers;
                profile.priority = fresh.priority;
            }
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

    pub(super) fn make_default(&mut self, cx: &mut Context<Self>) {
        if let Some(profiles) = self.profiles() {
            let changed = edit::set_default(profiles, &self.selected);
            self.accept(changed, cx);
        }
    }

    pub(super) fn add_application(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.application.read(cx).value().trim().to_string();
        let Some(profile) = self.profile() else {
            return;
        };
        if typed.is_empty() {
            return;
        }
        let mut paths: Vec<String> = profile.triggers.applications.clone().into();
        paths.push(typed);
        match Applications::try_from(paths) {
            Ok(applications) => {
                self.path_error = None;
                self.change(|profile| profile.triggers.applications = applications, cx);
                self.application
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
            Err(error) => {
                self.path_error = Some(error.to_string().into());
                cx.notify();
            }
        }
    }

    pub(super) fn remove_application(&mut self, position: usize, cx: &mut Context<Self>) {
        let Some(profile) = self.profile() else {
            return;
        };
        let mut paths: Vec<String> = profile.triggers.applications.clone().into();
        if position < paths.len() {
            paths.remove(position);
        }
        // Removing from a valid list leaves a valid list.
        if let Ok(applications) = Applications::try_from(paths) {
            self.change(|profile| profile.triggers.applications = applications, cx);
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
