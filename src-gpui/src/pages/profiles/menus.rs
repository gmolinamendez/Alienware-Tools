//! The plugged-in power mode menu of the selected profile. Each value is a
//! power mode code, and `None` is the first entry.

use alien_core::Profile;
use gpui_kit::component::IndexPath;
use gpui_kit::component::select::{SearchableVec, SelectEvent, SelectState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, SharedString, Subscription, Window};

use super::{Page, words};

pub type Options = SearchableVec<SharedString>;

fn label(value: Option<u16>) -> String {
    match value {
        None => "Leave as is".to_string(),
        Some(value) => words::power_mode(u8::try_from(value).unwrap_or(u8::MAX)),
    }
}

/// The plugged-in mode `profile` holds.
pub fn stored(profile: &Profile) -> Option<u16> {
    let modes = profile.fans.as_ref().and_then(|fans| fans.power_modes());
    modes.map(|modes| modes.ac.into())
}

pub struct ModeMenu {
    state: Entity<SelectState<Options>>,
    /// What each entry of the menu stands for.
    values: Vec<Option<u16>>,
    /// The stored value the menu was last set to. While the menu is open its
    /// highlighted row differs, and must be left alone.
    shown: Option<Option<u16>>,
    _subscription: Subscription,
}

impl ModeMenu {
    pub fn new(window: &mut Window, cx: &mut Context<Page>) -> Self {
        let items = SearchableVec::new(Vec::<SharedString>::new());
        let state = cx.new(|cx| SelectState::new(items, None, window, cx));
        let subscription = cx.subscribe(&state, |page, state, event, cx| {
            let SelectEvent::<Options>::Confirm(Some(_)) = event else {
                return;
            };
            let row = state.read(cx).selected_index(cx).map(|index| index.row);
            if let Some(value) = row.and_then(|row| page.menu.values.get(row).copied()) {
                page.pick_mode(value, cx);
            }
        });
        Self {
            state,
            values: Vec::new(),
            shown: None,
            _subscription: subscription,
        }
    }

    pub fn state(&self) -> &Entity<SelectState<Options>> {
        &self.state
    }

    /// Makes the menu show what `profile` holds. A stored value that is not
    /// offered gets its own entry, so it never looks unset.
    pub fn sync(&mut self, profile: &Profile, window: &mut Window, cx: &mut Context<Page>) {
        let stored = stored(profile);
        let offered = words::POWER_MODES.map(|raw| Some(raw.into()));
        let mut values: Vec<_> = std::iter::once(None).chain(offered).collect();
        if !values.contains(&stored) {
            values.push(stored);
        }
        let changed = values != self.values;
        if changed {
            let labels: Vec<SharedString> =
                values.iter().map(|value| label(*value).into()).collect();
            self.values = values;
            self.state.update(cx, |state, cx| {
                state.set_items(SearchableVec::new(labels), window, cx);
            });
        }
        if changed || self.shown != Some(stored) {
            self.shown = Some(stored);
            let row = self.values.iter().position(|value| *value == stored);
            let index = row.map(|row| IndexPath::default().row(row));
            self.state.update(cx, |state, cx| {
                state.set_selected_index(index, window, cx);
            });
        }
    }

    /// Sets the menu again from the profile, even if the stored value did not
    /// change: a refused choice must not stay on screen.
    pub fn forget(&mut self) {
        self.shown = None;
    }
}
