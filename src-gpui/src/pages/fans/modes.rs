//! The mode bar: one menu of power modes, its Apply and "Maximum fans".

use std::rc::Rc;

use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, FocusHandle, Focusable as _, Pixels, Subscription, Window, div, px,
};

use super::apply::{Change, Cooling, cooling, explained_apply_button, write_line};
use super::menu_item::ModeItem;
use super::processor::{MENU_HEIGHT, MENU_WIDTH, Options};
use super::{Data, Page};
use crate::components::explain::explain;
use crate::components::explanations::fans as texts;
use crate::components::power_mode::PowerModeOption;
use crate::service::{self, Control, Request, Setting};
use crate::theme::size::*;

const SELECT_WIDTH: Pixels = px(220.);
const UNNAMED: &str = "Its name shows after you use it once.";
const CONTROL_OFF: &str = "Control is off.";
const NOTHING_CHOSEN: &str = "Choose a power mode.";
const ALREADY_IN_USE: &str = "This mode is already in use.";
const BUSY: &str = "Wait until the change is written.";

/// One menu row: the power state it selects and the mode code it is known to
/// lead to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    index: usize,
    code: Option<u8>,
}

pub(super) struct ModeMenu {
    pub(super) state: Entity<SelectState<Options<ModeItem>>>,
    entries: Vec<Entry>,
    /// Around Apply, to see whether it had the focus when it goes away.
    pub(super) apply_focus: FocusHandle,
    _changed: Subscription,
}

/// Power state 0 is manual mode, which is not offered: it holds the fans with
/// nothing watching them. Curves and Maximum fans are the ways into it. A name
/// is only known from a read-back, never guessed from the position.
fn entries(count: usize, known: impl Fn(usize) -> Option<u8>) -> Vec<Entry> {
    (1..count)
        .map(|index| Entry {
            index,
            code: known(index),
        })
        .collect()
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

/// What the confirmation says, or `None` when there is nothing to apply: the
/// mode is the present one and a mode to go back to is already known. Without
/// one, applying the present mode is how the user unlocks curves.
fn change_lines(
    entry: Entry,
    present: Option<u8>,
    current: &str,
    cooling: Cooling,
) -> Option<Vec<String>> {
    if cooling.has_return_mode && entry.code.is_some() && entry.code == present {
        return None;
    }
    let mut lines = vec![format!("Power mode: {current} → {}", describe(entry).0)];
    if cooling.curves_running {
        lines.push("The fan curves stop.".to_owned());
    }
    Some(lines)
}

/// Why Apply cannot be pressed, and whether it is shown at all: with control
/// off it stays, locked. `None` while it can be pressed.
fn blocked_apply(cooling: Cooling, picked: bool, changes: bool) -> Option<(&'static str, bool)> {
    if !cooling.on {
        Some((CONTROL_OFF, true))
    } else if !picked {
        Some((NOTHING_CHOSEN, false))
    } else if !changes {
        Some((ALREADY_IN_USE, false))
    } else {
        cooling.busy.then_some((BUSY, true))
    }
}

/// G-Mode is left out only when it is surely off: on, unknown and old values
/// show.
fn lists_g_mode(fresh: bool, g_mode: Option<bool>) -> bool {
    !(fresh && g_mode == Some(false))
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
            apply_focus: cx.focus_handle(),
            _changed: changed,
        }
    }

    #[cfg(test)]
    pub(super) fn focus_handle(&self, cx: &gpui_kit::App) -> gpui_kit::FocusHandle {
        self.state.focus_handle(cx)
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
        if self
            .choices
            .update(cx, |choices, _| choices.take_focus_modes())
        {
            let list = menu.state.focus_handle(cx);
            let reveal = self.reveal.clone();
            // Once the list is on screen.
            window.defer(cx, move |window, cx| {
                // Pressed with the pointer as a rule, which alone scrolls
                // nothing. Asked here, so that no earlier draw uses it up.
                reveal.show_at_top();
                list.focus(window, cx);
            });
        }
        let picked = menu.picked(cx);
        let select = Select::new(&menu.state)
            .accessibility_label("Power mode")
            .placeholder("Choose a mode")
            .menu_width(MENU_WIDTH)
            .menu_max_h(MENU_HEIGHT);
        let list = texts::POWER_MODE_LIST;
        // Above: the menu opens below.
        let select = explain("explain-mode", "Power mode", list, select).above();
        let (menu_focus, apply_focus) = (menu.state.focus_handle(cx), menu.apply_focus.clone());
        self.mode_menu = Some(menu);
        let (apply, reason) = self.apply_mode(picked, present, &current, window, cx);
        // Apply goes once the mode is in use: the focus goes back to the menu.
        if apply.is_none() && apply_focus.contains_focused(window, cx) {
            window.focus(&menu_focus, cx);
        }
        let apply = apply.map(|button| div().track_focus(&apply_focus).child(button));
        let muted = cx.theme().muted_foreground;
        let fresh = self.failure.is_none() && self.age.is_none();
        let g_mode = snapshot.g_mode.map(|on| if on { "On" } else { "Off" });
        let note = |text: &'static str| div().text_color(muted).child(text);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child("Power mode")
            .child(div().w(SELECT_WIDTH).child(select))
            .children(apply)
            .children(reason.map(|why| note(why).debug_selector(|| "apply-mode-reason".into())))
            .when(
                data.capabilities.g_mode && lists_g_mode(fresh, snapshot.g_mode),
                |bar| {
                    let g_mode = g_mode.unwrap_or("--");
                    let line = div().text_color(muted).child(format!("G-Mode: {g_mode}"));
                    bar.child(explain("explain-g-mode", "G-Mode", texts::G_MODE, line).tab_stop())
                },
            )
            .children(write_line(Setting::PowerMode, cx))
    }

    fn apply_mode(
        &self,
        picked: Option<usize>,
        present: Option<u8>,
        current: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<gpui_kit::AnyElement>, Option<&'static str>) {
        let cooling = cooling(cx);
        let menu = self.mode_menu.as_ref();
        let entry = picked.and_then(|index| menu?.entries.iter().find(|e| e.index == index));
        let lines = entry.and_then(|&entry| change_lines(entry, present, current, cooling));
        let blocked = blocked_apply(cooling, entry.is_some(), lines.is_some());
        let reason = blocked.map(|(why, _)| why);
        if blocked.is_some_and(|(_, shown)| !shown) {
            return (None, reason);
        }
        let change = picked.zip(lines).map(|(index, lines)| Change {
            action: "Apply power mode",
            lines: lines.into_iter().map(Into::into).collect(),
            request: Rc::new(move || Request::ApplyPowerMode { index }),
        });
        let button = explained_apply_button("apply-mode", texts::APPLY_MODE, change, window, cx);
        (Some(button), reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_present_mode_is_not_applied_again_and_stopping_the_curves_is_said() {
        let quiet = Entry {
            index: 2,
            code: Some(163),
        };

        let with = |has_return_mode, curves_running| Cooling {
            on: true,
            busy: false,
            curves_running,
            has_return_mode,
            overclocking: false,
            tcc_range: None,
        };
        let apply = |present, current, cooling| change_lines(quiet, present, current, cooling);

        assert_eq!(apply(Some(163), "Quiet", with(true, false)), None);
        assert!(apply(Some(163), "Quiet", with(false, false)).is_some());
        let lines = apply(None, "Maximum fans", with(true, true)).unwrap_or_default();
        assert_eq!(
            lines,
            ["Power mode: Maximum fans → Quiet", "The fan curves stop."]
        );
    }

    #[test]
    fn apply_says_why_it_is_hidden_or_off() {
        let cooling = |on, busy| Cooling {
            on,
            busy,
            curves_running: false,
            has_return_mode: true,
            overclocking: false,
            tcc_range: None,
        };
        let blocked = |on, busy, picked, changes| blocked_apply(cooling(on, busy), picked, changes);

        assert_eq!(
            blocked(false, false, false, false),
            Some((CONTROL_OFF, true))
        );
        assert_eq!(
            blocked(true, false, false, false),
            Some((NOTHING_CHOSEN, false))
        );
        assert_eq!(
            blocked(true, false, true, false),
            Some((ALREADY_IN_USE, false))
        );
        assert_eq!(blocked(true, true, true, true), Some((BUSY, true)));
        assert_eq!(blocked(true, false, true, true), None);
    }

    #[test]
    fn g_mode_is_left_out_only_when_a_current_reading_says_off() {
        assert!(!lists_g_mode(true, Some(false)));
        assert!(lists_g_mode(true, Some(true)));
        assert!(lists_g_mode(true, None));
        assert!(lists_g_mode(false, Some(false)));
    }

    #[test]
    fn manual_is_not_offered_and_an_unused_mode_has_no_guessed_name() {
        let listed = entries(3, |index| (index == 2).then_some(163));

        let names: Vec<String> = listed.into_iter().map(|entry| describe(entry).0).collect();

        assert_eq!(names, ["Mode 1", "Quiet"]);
    }
}
