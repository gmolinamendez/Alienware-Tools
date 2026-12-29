//! The profile's cooling choice: five cards, and what "Custom" opens.

use alien_core::{FanSettings, PowerModes, Profile};
use gpui_kit::component::select::Select;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Pixels, Window, div, px};

use super::Page;
use super::choice::{chosen, marked};
use super::detail::{column, note, row, section, with_reason};
use super::words;
use crate::components::button::secondary_button;
use crate::components::explain::explain;
use crate::components::explanations::profiles as texts;
use crate::components::simple_choices::{Blocked, Marks, Shown, SimpleChoice, choice_cards};
use crate::theme::size::*;

/// From this window width a card in a row of five is wide enough for the
/// longest name with its check mark. Narrower, the rows are three and two.
const FIVE_IN_A_ROW: Pixels = px(1600.);
const LABEL_WIDTH: Pixels = px(200.);
const MENU_WIDTH: Pixels = px(240.);

const UNCHOSEN: &str = "Nothing chosen yet. Pick one.";
const KEPT: &str = "This is what the profile keeps. Picking changes nothing on the computer now.";
const USE_FANS_CURVES: &str = "Use my curves from the Fans page";
const SHARED_CURVES: &str =
    "This profile has no curves of its own. It uses your curves from the Fans page.";

impl Page {
    pub(super) fn power(
        &self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unusable = self.hardware.fans;
        let marked = marked(profile.fans.as_ref());
        let line = if marked.is_some() { KEPT } else { UNCHOSEN };
        let body = column()
            .children(unusable.map(|reason| note(reason, cx)))
            .child(self.cards(marked, window, cx))
            .child(note(line, cx));
        let body = if self.custom_open {
            body.child(self.mode_menu(window, cx))
        } else {
            body
        };
        section("Power and fans", body, cx)
    }

    fn cards(
        &self,
        marked: Option<SimpleChoice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unusable = self.hardware.fans;
        let shown = Shown {
            selected: marked,
            custom_open: self.custom_open,
        };
        let no_g_mode = self.hardware.g_mode;
        let page = cx.entity();
        let cards = choice_cards(
            Marks::Kept,
            shown,
            |choice| match unusable {
                Some(_) => Some(Blocked::SaidElsewhere),
                None => no_g_mode
                    .filter(|_| choice == SimpleChoice::FullGaming)
                    .map(|why| Blocked::Because(why.into())),
            },
            move |choice, _, cx| page.update(cx, |page, cx| page.pick_choice(choice, cx)),
            cx,
        );
        let cards = cards.map(|(choice, card)| {
            let slot = choice as usize;
            let card = explain(
                ("explain-choice", slot),
                choice.name(),
                texts::KEEP_CHOICE,
                card,
            )
            .above();
            let why = unusable.or(no_g_mode.filter(|_| choice == SimpleChoice::FullGaming));
            // A grid, so that the card fills the height of the row.
            let block = self.reveal.block(("reveal-choice", slot), window, cx);
            block.grid().grid_cols(1).child(with_reason(card, why))
        });
        // The cards of a row are equally high, also beside one with a reason.
        let columns = if window.viewport_size().width < FIVE_IN_A_ROW {
            3
        } else {
            cards.len() as u16
        };
        div()
            .debug_selector(|| "choice-cards".into())
            .grid()
            .grid_cols(columns)
            .gap(SPACE_3)
            .children(cards)
            .into_any_element()
    }

    fn mode_menu(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let unusable = self.hardware.fans;
        let select = Select::new(self.menu.state())
            .accessibility_label("Plugged in")
            .disabled(unusable.is_some());
        // Above, where it does not cover the open list.
        let select = explain("explain-menu", "Plugged in", texts::PLUGGED_IN, select).above();
        let line = row()
            .child(div().w(LABEL_WIDTH).child("Plugged in"))
            .child(div().w(MENU_WIDTH).child(with_reason(select, unusable)));
        self.revealed("reveal-menu", line, window, cx)
            .into_any_element()
    }

    /// Stores the card pressed. "Custom" also opens and closes its settings.
    pub(super) fn pick_choice(&mut self, choice: SimpleChoice, cx: &mut Context<Self>) {
        let Some(profile) = self.profile().filter(|_| self.hardware.fans.is_none()) else {
            return;
        };
        if choice == SimpleChoice::FullGaming && self.hardware.g_mode.is_some() {
            return;
        }
        let before = marked(profile.fans.as_ref());
        let fans = profile.fans.clone().unwrap_or_default();
        let shown = before == Some(SimpleChoice::Custom) && self.custom_open;
        self.custom_open = choice == SimpleChoice::Custom && !shown;
        if before != Some(choice)
            && let Some(fans) = chosen(&fans, choice)
        {
            self.change(|profile| profile.fans = Some(fans), cx);
        }
        cx.notify();
    }

    /// The curves of a "Custom" profile. Nothing to show while it is closed.
    pub(super) fn fans(
        &self,
        profile: &Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.custom_open {
            return None;
        }
        let curves = profile.fans.as_ref().map_or(&[][..], FanSettings::curves);
        // Before the lines, which hold on to `cx`.
        let drop = (!curves.is_empty()).then(|| self.drop_curves_button(window, cx));
        let mut lines: Vec<_> = curves
            .iter()
            .map(|saved| note(words::curve(saved, &self.hardware.fan_names), cx))
            .collect();
        if lines.is_empty() {
            lines.push(note(SHARED_CURVES.to_owned(), cx));
        }
        Some(section("Fans", column().children(lines).children(drop), cx))
    }

    fn drop_curves_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let button = secondary_button("drop-curves", USE_FANS_CURVES, cx)
            .on_click(cx.listener(|page, _, window, cx| page.ask_to_drop_curves(window, cx)));
        let text = texts::USE_FANS_CURVES;
        let button = explain("explain-drop-curves", USE_FANS_CURVES, text, button).above();
        // A row, so that the button keeps its own width.
        let line = row().child(button);
        self.revealed("reveal-drop-curves", line, window, cx)
            .into_any_element()
    }

    /// Deletes the profile's own curves, after saying which.
    pub(super) fn ask_to_drop_curves(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fans) = self.profile().and_then(|profile| profile.fans.as_ref()) else {
            return;
        };
        let names = &self.hardware.fan_names;
        let deleted = fans
            .curves()
            .iter()
            .map(|saved| format!("Deleted: {}", words::curve(saved, names)).into());
        let after = "This profile then uses your curves from the Fans page.";
        let changes = deleted.chain([after.into()]).collect();
        self.ask(
            USE_FANS_CURVES,
            "Delete curves",
            changes,
            window,
            cx,
            |page, _, cx| page.drop_curves(cx),
        );
    }

    /// The choice and the modes stay.
    pub(super) fn drop_curves(&mut self, cx: &mut Context<Self>) {
        let Some(fans) = self.profile().and_then(|profile| profile.fans.as_ref()) else {
            return;
        };
        let cooling = fans.cooling();
        if let Ok(fans) = FanSettings::new(fans.power_modes(), Vec::new()) {
            self.change(
                |profile| profile.fans = Some(fans.with_cooling(cooling)),
                cx,
            );
        }
    }

    /// Changes the plugged-in mode. The choice and the curves stay.
    pub(super) fn set_mode(&mut self, raw: Option<u8>, cx: &mut Context<Self>) {
        let Some(fans) = self.profile().and_then(|profile| profile.fans.as_ref()) else {
            return;
        };
        let battery = fans.power_modes().and_then(|modes| modes.battery);
        let modes = raw.map(|ac| PowerModes { ac, battery });
        let cooling = fans.cooling();
        // The curves were accepted once, so they are accepted again.
        if let Ok(fans) = FanSettings::new(modes, fans.curves().to_vec()) {
            self.change(
                |profile| profile.fans = Some(fans.with_cooling(cooling)),
                cx,
            );
        }
    }
}
