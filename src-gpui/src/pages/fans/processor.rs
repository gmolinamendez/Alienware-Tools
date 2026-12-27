//! The right column, and its Processor card: CPU boost mode plugged in and on
//! battery. Drafts only, nothing is written.

use alien_core::{CpuBoost, CpuBoostMode};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Pixels, SharedString, Subscription, Window, div, px};

use super::{Data, Page};
use crate::components::card::{CardState, card};
use crate::components::locked::locked_control;
use crate::theme::size::*;

const COLUMN_WIDTH: Pixels = px(244.);
const WIDE_COLUMN_WIDTH: Pixels = px(312.);
// The hint sits beside the button, so it stays short enough for the narrow column.
pub(super) const READ_ONLY: &str = "Read-only";
pub(super) const HOW_TO_APPLY: &str = "Enable control to apply.";
const OFF_WARNING: &str = "Off while plugged in makes the PC much slower under load.";

pub(super) type Options = SearchableVec<SharedString>;

/// In the order of the Windows codes, so a code is also a menu row.
const MODES: [(&str, &str); 5] = [
    ("Off", "The processor never goes above its base speed."),
    ("Enabled", "The processor may go above its base speed."),
    (
        "Aggressive",
        "Asks for the highest extra speed. Some processors treat it as Enabled.",
    ),
    ("Efficient", "Windows documents it as the same as Enabled."),
    (
        "Efficient aggressive",
        "Windows documents it as the same as Aggressive.",
    ),
];
const SUPPLIES: [&str; 2] = ["Plugged in", "On battery"];

/// A menu that keeps the user's pick while readings arrive.
pub(super) struct Menu {
    pub(super) state: Entity<SelectState<Options>>,
    /// The row the machine reported when last looked at.
    read: Option<usize>,
    _changed: Subscription,
}

impl Menu {
    pub(super) fn new<'a>(
        labels: impl IntoIterator<Item = &'a str>,
        window: &mut Window,
        cx: &mut Context<Page>,
    ) -> Self {
        let options: Vec<SharedString> = labels
            .into_iter()
            .map(|label| label.to_owned().into())
            .collect();
        let state = cx.new(|cx| SelectState::new(SearchableVec::new(options), None, window, cx));
        let changed = cx.subscribe(&state, |_, _, _: &SelectEvent<Options>, cx| cx.notify());
        Self {
            state,
            read: None,
            _changed: changed,
        }
    }

    pub(super) fn picked(&self, cx: &Context<Page>) -> Option<usize> {
        self.state
            .read(cx)
            .selected_index(cx)
            .map(|index| index.row)
    }

    /// Follows a new reading unless the user has picked something else.
    pub(super) fn follow(
        &mut self,
        read: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Page>,
    ) {
        if read == self.read {
            return;
        }
        if self.picked(cx) == self.read {
            let row = read.map(|row| IndexPath::default().row(row));
            self.state
                .update(cx, |state, cx| state.set_selected_index(row, window, cx));
        }
        self.read = read;
    }
}

fn mode_row(code: u32) -> Option<usize> {
    CpuBoostMode::from_code(code).map(|mode| usize::from(mode.code()))
}

/// Windows has codes the menu does not offer; they are shown by number.
pub(super) fn mode_name(code: u32) -> String {
    mode_row(code).and_then(|row| MODES.get(row)).map_or_else(
        || format!("Other setting ({code})"),
        |mode| mode.0.to_owned(),
    )
}

/// What applying would change, if anything.
pub(super) fn boost_change(supply: &str, current: u32, picked: Option<usize>) -> Option<String> {
    let (name, _) = MODES.get(picked?)?;
    (mode_row(current) != picked).then(|| format!("{supply}: {} → {name}", mode_name(current)))
}

/// Whether Off is set, or about to be, while plugged in.
pub(super) fn warns_off(current: u32, picked: Option<usize>) -> bool {
    current == u32::from(CpuBoostMode::Disabled.code()) || picked == Some(0)
}

impl Page {
    pub(super) fn tuning_column(
        &mut self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let width = if window.viewport_size().width >= WIDE_WINDOW {
            WIDE_COLUMN_WIDTH
        } else {
            COLUMN_WIDTH
        };
        div()
            .w(width)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(self.processor_card(data, window, cx))
            .child(self.overclocking_card(data, window, cx))
    }

    fn processor_card(
        &mut self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let menus = self.boost_menus.get_or_insert_with(|| {
            SUPPLIES.map(|_| Menu::new(MODES.map(|mode| mode.0), window, cx))
        });
        let reading = data.boost.as_ref().ok().map(codes);
        for (row, menu) in menus.iter_mut().enumerate() {
            let read = reading.and_then(|reading| mode_row(reading[row]));
            menu.follow(read, window, cx);
        }
        let body = match &data.boost {
            Ok(boost) => self.boost_controls(codes(boost), window, cx),
            Err(error) => div()
                .text_color(cx.theme().muted_foreground)
                .child(format!("CPU boost mode could not be read: {error}"))
                .into_any_element(),
        };
        card("Processor", CardState::Ready(body), cx).into_any_element()
    }

    fn boost_controls(
        &self,
        current: [u32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(menus) = &self.boost_menus else {
            return div().into_any_element();
        };
        let picked = [menus[0].picked(cx), menus[1].picked(cx)];
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let note = |text: String| div().text_size(TYPE_LABEL).text_color(muted).child(text);
        let fields: Vec<_> = (0..SUPPLIES.len())
            .map(|row| {
                let sentence = picked[row].and_then(|mode| MODES.get(mode));
                // Right under the menu it is about.
                let off = (row == 0 && warns_off(current[0], picked[0]))
                    .then(|| div().text_color(warning).child(OFF_WARNING));
                self.reveal
                    .block(("boost", row), window, cx)
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child(SUPPLIES[row])
                    .child(Select::new(&menus[row].state).accessibility_label(SUPPLIES[row]))
                    .children(sentence.map(|mode| note(mode.1.to_owned())))
                    .children(off)
                    .child(note(format!("Now: {}", mode_name(current[row]))))
            })
            .collect();
        let changes = (0..SUPPLIES.len())
            .filter_map(|row| boost_change(SUPPLIES[row], current[row], picked[row]));
        let apply =
            locked_control("apply-boost", "Apply", READ_ONLY, window, cx).into_any_element();
        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .children(fields)
            .children(changes.map(|change| div().child(change)))
            .child(
                self.reveal
                    .block("apply-boost-row", window, cx)
                    .child(apply),
            )
            .child(note(HOW_TO_APPLY.to_owned()))
            .into_any_element()
    }
}

fn codes(boost: &CpuBoost) -> [u32; 2] {
    [boost.plugged_in, boost.on_battery]
}
