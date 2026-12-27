//! What selects the profile, closed until asked for. All of it is data:
//! nothing is started or opened.

use alien_core::{Profile, Triggers};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Window, div};

use super::detail::{column, explained, note, row, section};
use super::menus::Menu;
use super::{Page, words};
use crate::components::button::secondary_button;
use crate::theme::size::SPACE_1;

impl Page {
    pub(super) fn automatic(
        &self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.automatic_open;
        let label = if open { "Hide options" } else { "Show options" };
        let toggle =
            secondary_button("automatic", label, cx).on_click(cx.listener(|page, _, _, cx| {
                page.automatic_open = !page.automatic_open;
                cx.notify();
            }));
        let summary = words::triggers(&profile.triggers);
        let header = row().child(toggle).child(note(summary, cx));
        let header = self.revealed("reveal-automatic", header, window, cx);
        let triggers = open.then(|| self.triggers(profile, window, cx));
        let body = column().child(header).children(triggers);
        section("Switch to this profile automatically", body, cx)
    }

    fn triggers(
        &self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let triggers = &profile.triggers;
        let plugged_in = self.switch(
            "on-ac",
            "When the computer is plugged in",
            triggers.ac_power,
            |profile, on| profile.triggers.ac_power = on,
            cx,
        );
        let battery = self.switch(
            "on-battery",
            "When it runs on battery",
            triggers.battery_power,
            |profile, on| profile.triggers.battery_power = on,
            cx,
        );
        let lock = self.switch(
            "on-lock",
            "On the lock screen",
            triggers.lock_screen,
            |profile, on| profile.triggers.lock_screen = on,
            cx,
        );
        let plugged_in = self.revealed("reveal-on-ac", plugged_in, window, cx);
        let battery = self.revealed("reveal-on-battery", battery, window, cx);
        let lock = self.revealed("reveal-on-lock", lock, window, cx);
        let programs = self.programs(profile, window, cx);
        let key = self.menu("With a shortcut key", Menu::Key, false, window, cx);
        column()
            .child(note(
                "Works when \"Switch profiles automatically\" is on in Settings.",
                cx,
            ))
            .child(plugged_in)
            .child(battery)
            .child(lock)
            .child(programs)
            .child(key)
    }

    fn programs(
        &self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let Triggers {
            applications,
            only_when_active,
            ..
        } = &profile.triggers;
        let paths = applications.paths();
        let rows: Vec<_> = paths
            .iter()
            .enumerate()
            .map(|(position, path)| {
                let remove = secondary_button(("remove-path", position), "Remove", cx).on_click(
                    cx.listener(move |page, _, _, cx| page.remove_application(position, cx)),
                );
                let path = div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(path.as_str().to_string());
                let line = row().flex_nowrap().child(path).child(remove);
                self.revealed(("reveal-path", position), line, window, cx)
            })
            .collect();
        let add = secondary_button("add-path", "Add program", cx)
            .on_click(cx.listener(|page, _, window, cx| page.add_application(window, cx)));
        let field = Input::new(&self.application).aria_label("Program or folder path");
        let field = self
            .revealed("reveal-path-field", field, window, cx)
            .flex_1();
        let add = self.revealed("reveal-add-path", add, window, cx);
        let rules = (!paths.is_empty())
            .then(|| self.program_rules(*only_when_active, profile.priority, window, cx));
        let error = self.path_error.clone();
        let warning = cx.theme().warning;
        column()
            .gap(SPACE_1)
            .child("When a program is open")
            .children(rows)
            .child(row().child(field).child(add))
            .children(error.map(|error| div().text_color(warning).child(error)))
            .child(note(
                "Type the full path of a program or a folder, for example C:\\Games\\game.exe. A \
                 folder counts for every program in it.",
                cx,
            ))
            .child(note(
                "The app only checks whether the program is open. It never starts it.",
                cx,
            ))
            .children(rules)
    }

    /// These two only mean something once a program is listed.
    fn program_rules(
        &self,
        only_when_active: bool,
        priority: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.switch(
            "only-active",
            "Only while the program's window is in front",
            only_when_active,
            |profile, on| profile.triggers.only_when_active = on,
            cx,
        );
        let priority = self.switch(
            "priority",
            "Win over other profiles",
            priority,
            |profile, on| profile.priority = on,
            cx,
        );
        let priority = explained(
            priority,
            "If programs of several profiles are open, this one is chosen.",
            cx,
        );
        column()
            .child(self.revealed("reveal-only-active", active, window, cx))
            .child(self.revealed("reveal-priority", priority, window, cx))
    }
}
