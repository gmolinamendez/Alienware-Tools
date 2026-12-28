//! The power mode menus of the selected profile. Each value is a power mode
//! code, and `None` is the first entry.

use alien_core::Profile;
use gpui_kit::component::IndexPath;
use gpui_kit::component::select::{SearchableVec, SelectEvent, SelectState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, SharedString, Subscription, Window};

use super::{Page, words};

pub type Options = SearchableVec<SharedString>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    PluggedIn,
    Battery,
}

impl Menu {
    const ALL: [Self; 2] = [Self::PluggedIn, Self::Battery];

    fn offered(self) -> Vec<Option<u16>> {
        std::iter::once(None)
            .chain(words::POWER_MODES.map(|raw| Some(raw.into())))
            .collect()
    }

    fn label(self, value: Option<u16>) -> String {
        match (value, self) {
            (None, Self::PluggedIn) => "Leave as is".to_string(),
            (None, Self::Battery) => "Same as plugged in".to_string(),
            (Some(value), _) => words::power_mode(u8::try_from(value).unwrap_or(u8::MAX)),
        }
    }

    pub fn stored(self, profile: &Profile) -> Option<u16> {
        let modes = profile.fans.as_ref().and_then(|fans| fans.power_modes());
        match self {
            Self::PluggedIn => modes.map(|modes| modes.ac.into()),
            Self::Battery => modes.and_then(|modes| modes.battery).map(Into::into),
        }
    }
}

struct Slot {
    state: Entity<SelectState<Options>>,
    /// What each entry of the menu stands for.
    values: Vec<Option<u16>>,
    /// The stored value the menu was last set to. While the menu is open its
    /// highlighted row differs, and must be left alone.
    shown: Option<Option<u16>>,
}

pub struct Menus {
    /// In `Menu::ALL` order.
    slots: [Slot; 2],
    _subscriptions: Vec<Subscription>,
}

impl Menus {
    pub fn new(window: &mut Window, cx: &mut Context<Page>) -> Self {
        let mut subscriptions = Vec::new();
        let slots = Menu::ALL.map(|menu| {
            let items = SearchableVec::new(Vec::<SharedString>::new());
            let state = cx.new(|cx| SelectState::new(items, None, window, cx));
            subscriptions.push(cx.subscribe(&state, move |page, state, event, cx| {
                let SelectEvent::<Options>::Confirm(Some(_)) = event else {
                    return;
                };
                let row = state.read(cx).selected_index(cx).map(|index| index.row);
                if let Some(value) = row.and_then(|row| page.menus.value(menu, row)) {
                    page.pick(menu, value, cx);
                }
            }));
            Slot {
                state,
                values: Vec::new(),
                shown: None,
            }
        });
        Self {
            slots,
            _subscriptions: subscriptions,
        }
    }

    pub fn state(&self, menu: Menu) -> &Entity<SelectState<Options>> {
        &self.slots[menu as usize].state
    }

    fn value(&self, menu: Menu, row: usize) -> Option<Option<u16>> {
        self.slots[menu as usize].values.get(row).copied()
    }

    /// Makes every menu show what `profile` holds. A stored value that is not
    /// offered gets its own entry, so it never looks unset.
    pub fn sync(&mut self, profile: &Profile, window: &mut Window, cx: &mut Context<Page>) {
        for (menu, slot) in Menu::ALL.into_iter().zip(&mut self.slots) {
            let stored = menu.stored(profile);
            let mut values = menu.offered();
            if !values.contains(&stored) {
                values.push(stored);
            }
            let changed = values != slot.values;
            if changed {
                let labels: Vec<SharedString> = values
                    .iter()
                    .map(|value| menu.label(*value).into())
                    .collect();
                slot.values = values;
                slot.state.update(cx, |state, cx| {
                    state.set_items(SearchableVec::new(labels), window, cx);
                });
            }
            if changed || slot.shown != Some(stored) {
                slot.shown = Some(stored);
                let row = slot.values.iter().position(|value| *value == stored);
                let index = row.map(|row| IndexPath::default().row(row));
                slot.state.update(cx, |state, cx| {
                    state.set_selected_index(index, window, cx);
                });
            }
        }
    }

    /// Sets the menu again from the profile, even if the stored value did not
    /// change: a refused choice must not stay on screen.
    pub fn forget(&mut self, menu: Menu) {
        self.slots[menu as usize].shown = None;
    }
}
