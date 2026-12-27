//! The mode bar: one menu of power modes, its Apply and "Maximum fans".

use std::rc::Rc;

use alien_core::PowerMode;
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Pixels, Subscription, Window, div, px};

use super::apply::{Change, apply_button, cooling, write_line};
use super::menu_item::ModeItem;
use super::processor::{MENU_HEIGHT, MENU_WIDTH, Options};
use super::{Data, Page};
use crate::components::locked::locked_control;
use crate::components::power_mode::PowerModeOption;
use crate::service::{self, Control, Request, Setting};
use crate::theme::size::*;

const SELECT_WIDTH: Pixels = px(220.);
const UNNAMED: &str = "Its name shows after you use it once.";

/// One menu row: the power state it selects and the mode code it is known to
/// lead to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    index: usize,
    code: Option<u8>,
}

pub(super) struct ModeMenu {
    state: Entity<SelectState<Options<ModeItem>>>,
    entries: Vec<Entry>,
    _changed: Subscription,
}

/// Manual mode is power state 0 and goes last, apart from the others. A name
/// is only known from a read-back, never guessed from the position.
fn entries(count: usize, known: impl Fn(usize) -> Option<u8>) -> Vec<Entry> {
    let named = (1..count).map(|index| Entry {
        index,
        code: known(index),
    });
    let manual = (count > 0).then_some(Entry {
        index: 0,
        code: Some(PowerMode::MANUAL_RAW),
    });
    named.chain(manual).collect()
}

/// What the computer is doing. Curves hold it in manual mode, so they are
/// named instead of that.
fn now(control: &Control, code: Option<u8>) -> String {
    if control.fans_at_full() {
        "Maximum fans".to_owned()
    } else if control.curves_running() {
        "Your fan curves".to_owned()
    } else {
        code.map_or_else(
            || "--".to_owned(),
            |code| PowerModeOption::from_raw(code).plain_name.to_string(),
        )
    }
}

/// What the confirmation says, or `None` when the mode is the present one
/// and there is nothing to apply.
fn change_lines(
    entry: Entry,
    present: Option<u8>,
    current: &str,
    curves_running: bool,
) -> Option<Vec<String>> {
    if entry.code.is_some() && entry.code == present {
        return None;
    }
    let mut lines = vec![format!("Power mode: {current} → {}", describe(entry).0)];
    if curves_running {
        lines.push(if entry.index == 0 {
            "The app stops looking after the fans: the curves stop and control turns off."
                .to_owned()
        } else {
            "The fan curves stop.".to_owned()
        });
    }
    Some(lines)
}

/// The name and the sentence under it.
fn describe(entry: Entry) -> (String, String) {
    match entry.code {
        Some(code) => {
            let mode = PowerModeOption::from_raw(code);
            (mode.plain_name.to_string(), mode.description.to_string())
        }
        None => (format!("Mode {}", entry.index), UNNAMED.to_owned()),
    }
}

fn items(entries: &[Entry]) -> Options<ModeItem> {
    let item = |&entry| {
        let (name, sentence) = describe(entry);
        ModeItem::new(name, sentence)
    };
    SearchableVec::new(entries.iter().map(item).collect::<Vec<_>>())
}

impl ModeMenu {
    fn new(window: &mut Window, cx: &mut Context<Page>) -> Self {
        let state = cx.new(|cx| SelectState::new(items(&[]), None, window, cx));
        let changed = cx.subscribe(&state, |page, _, _: &SelectEvent<Options<ModeItem>>, cx| {
            page.chosen_state = page.mode_menu.as_ref().and_then(|menu| menu.picked(cx));
            cx.notify();
        });
        Self {
            state,
            entries: Vec::new(),
            _changed: changed,
        }
    }

    /// The power state the menu shows.
    pub(super) fn picked(&self, cx: &Context<Page>) -> Option<usize> {
        let row = self.state.read(cx).selected_index(cx)?.row;
        self.entries.get(row).map(|entry| entry.index)
    }

    /// Shows the user's pick, or else the current mode if its state is known.
    fn follow(
        &mut self,
        entries: Vec<Entry>,
        chosen: Option<usize>,
        current: Option<u8>,
        window: &mut Window,
        cx: &mut Context<Page>,
    ) {
        let renamed = entries != self.entries;
        if renamed {
            self.entries = entries;
            let items = items(&self.entries);
            self.state
                .update(cx, |state, cx| state.set_items(items, window, cx));
        }
        let row = self.entries.iter().position(|entry| match chosen {
            Some(index) => entry.index == index,
            None => current.is_some() && entry.code == current,
        });
        let shown = self.state.read(cx).selected_index(cx).map(|at| at.row);
        if renamed || shown != row {
            let row = row.map(|row| IndexPath::default().row(row));
            self.state
                .update(cx, |state, cx| state.set_selected_index(row, window, cx));
        }
    }
}

impl Page {
    pub(super) fn mode_bar(
        &mut self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let snapshot = &data.snapshot;
        let code = snapshot.power_mode.as_ref().map(|mode| mode.raw);
        let control = service::state(cx);
        let current = now(control.read(cx).control(), code);
        let entries = entries(data.capabilities.power_state_count, |index| {
            control.read(cx).control().mode_code(index)
        });
        let mut menu = match self.mode_menu.take() {
            Some(menu) => menu,
            None => ModeMenu::new(window, cx),
        };
        // Curves hold the computer in manual mode, which must not be offered
        // as if it were the choice in force.
        let running = cooling(cx).curves_running;
        let present = code.filter(|_| !running);
        menu.follow(entries, self.chosen_state, present, window, cx);
        let picked = menu.picked(cx);
        let select = Select::new(&menu.state)
            .accessibility_label("Power mode")
            .placeholder("Choose")
            .menu_width(MENU_WIDTH)
            .menu_max_h(MENU_HEIGHT);
        self.mode_menu = Some(menu);
        let apply = self.apply_mode(picked, present, &current, window, cx);
        let muted = cx.theme().muted_foreground;
        let g_mode = snapshot.g_mode.map(|on| if on { "On" } else { "Off" });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child("Power mode")
            .child(div().w(SELECT_WIDTH).child(select))
            .child(apply)
            .child(self.maximum_fans(data, window, cx))
            .child(div().text_color(muted).child(format!("Now: {current}")))
            .when(data.capabilities.g_mode, |bar| {
                let g_mode = g_mode.unwrap_or("--");
                bar.child(div().text_color(muted).child(format!("G-Mode: {g_mode}")))
            })
            .children(write_line(Setting::PowerMode, cx))
    }

    fn apply_mode(
        &self,
        picked: Option<usize>,
        present: Option<u8>,
        current: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let cooling = cooling(cx);
        // Manual mode needs a normal mode to go back to.
        if cooling.on && picked == Some(0) && !cooling.has_return_mode {
            let why = "Choose a normal power mode first.";
            return locked_control("apply-mode", "Apply", why, window, cx).into_any_element();
        }
        let menu = self.mode_menu.as_ref();
        let entry = picked.and_then(|index| menu?.entries.iter().find(|e| e.index == index));
        let lines =
            entry.and_then(|&entry| change_lines(entry, present, current, cooling.curves_running));
        let change = picked.zip(lines).map(|(index, lines)| Change {
            action: "Apply power mode",
            lines: lines.into_iter().map(Into::into).collect(),
            request: Rc::new(move || Request::ApplyPowerMode { index }),
        });
        apply_button("apply-mode", "Apply", change, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_present_mode_is_not_applied_again_and_leaving_the_curves_is_said() {
        let manual = Entry {
            index: 0,
            code: Some(PowerMode::MANUAL_RAW),
        };
        let quiet = Entry {
            index: 2,
            code: Some(163),
        };

        assert_eq!(change_lines(quiet, Some(163), "Quiet", false), None);
        let lines = change_lines(manual, None, "Maximum fans", true).unwrap_or_default();
        assert_eq!(
            lines,
            [
                "Power mode: Maximum fans → Manual",
                "The app stops looking after the fans: the curves stop and control turns off."
            ]
        );
        assert_eq!(
            change_lines(quiet, None, "Your fan curves", true).map(|lines| lines.len()),
            Some(2)
        );
    }

    #[test]
    fn manual_is_last_and_an_unused_mode_has_no_guessed_name() {
        let listed = entries(3, |index| (index == 2).then_some(163));

        let names: Vec<String> = listed.into_iter().map(|entry| describe(entry).0).collect();

        assert_eq!(names, ["Mode 1", "Quiet", "Manual"]);
    }
}
