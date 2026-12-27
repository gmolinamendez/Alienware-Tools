//! What selects the profile. All of it is data: nothing is started or opened.

use std::num::NonZeroU8;

use alien_core::{Profile, Triggers};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, div};

use super::detail::{choice, column, note, row, section};
use super::{Page, words};
use crate::components::button::secondary_button;

impl Page {
    pub(super) fn triggers(&self, profile: &Profile, cx: &mut Context<Self>) -> AnyElement {
        let switch = |id: &'static str,
                      label: &'static str,
                      on: bool,
                      set: fn(&mut Triggers, bool),
                      cx: &mut Context<Self>| {
            Switch::new(id)
                .label(label)
                .checked(on)
                .on_click(cx.listener(move |page, &on: &bool, _, cx| {
                    page.change(|profile| set(&mut profile.triggers, on), cx);
                }))
        };
        let triggers = &profile.triggers;
        let body = column()
            .child(switch(
                "on-ac",
                "On AC power",
                triggers.ac_power,
                |t, on| t.ac_power = on,
                cx,
            ))
            .child(switch(
                "on-battery",
                "On battery",
                triggers.battery_power,
                |t, on| t.battery_power = on,
                cx,
            ))
            .child(switch(
                "on-lock",
                "On the lock screen",
                triggers.lock_screen,
                |t, on| t.lock_screen = on,
                cx,
            ))
            .child(note("Key", cx))
            .child(self.keys(triggers.key, cx));
        section("Triggers", body, cx)
    }

    fn keys(&self, current: Option<NonZeroU8>, cx: &mut Context<Self>) -> impl IntoElement {
        let current = current.map(NonZeroU8::get);
        // A key saved by hand that is not in the list is still shown.
        let other = current.filter(|code| !words::TRIGGER_KEYS.contains(code));
        let codes = std::iter::once(None)
            .chain(other.map(Some))
            .chain(words::TRIGGER_KEYS.map(Some));
        let buttons: Vec<_> = codes
            .map(|code| {
                let label = code.map_or_else(|| "None".to_string(), words::trigger_key);
                let id = ("key", usize::from(code.unwrap_or(0)));
                choice(id, label, code == current, cx).on_click(cx.listener(
                    move |page, _, _, cx| {
                        let key = code.and_then(NonZeroU8::new);
                        page.change(|profile| profile.triggers.key = key, cx);
                    },
                ))
            })
            .collect();
        row().children(buttons)
    }

    pub(super) fn applications(&self, profile: &Profile, cx: &mut Context<Self>) -> AnyElement {
        let paths = profile.triggers.applications.paths();
        let rows: Vec<_> = paths
            .iter()
            .enumerate()
            .map(|(position, path)| {
                let remove = secondary_button(("remove-path", position), "Remove", cx).on_click(
                    cx.listener(move |page, _, _, cx| page.remove_application(position, cx)),
                );
                row()
                    .flex_nowrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(path.as_str().to_string()),
                    )
                    .child(remove)
            })
            .collect();
        let add = secondary_button("add-path", "Add", cx)
            .on_click(cx.listener(|page, _, window, cx| page.add_application(window, cx)));
        let active = Switch::new("only-active")
            .label("Only while its window is active")
            .checked(profile.triggers.only_when_active)
            .on_click(cx.listener(|page, &on: &bool, _, cx| {
                page.change(|profile| profile.triggers.only_when_active = on, cx);
            }));
        let body = column()
            .children(rows)
            .when(paths.is_empty(), |body| {
                body.child(note("No applications or folders.", cx))
            })
            .child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.application).aria_label("Application path")),
                    )
                    .child(add),
            )
            .child(active)
            .child(note("Paths are only compared. Nothing is started.", cx));
        section("Applications", body, cx)
    }
}
