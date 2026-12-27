//! The right column, and its Processor card: CPU boost mode plugged in and on
//! battery.

use alien_core::{CpuBoost, CpuBoostMode};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, Pixels, SharedString, Subscription, Window, div, px};

use std::rc::Rc;

use super::apply::{Change, pending_apply_button, write_line};
use super::{Data, Page};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::service::{Request, Setting};
use crate::theme::size::*;

const COLUMN_WIDTH: Pixels = px(244.);
const WIDE_COLUMN_WIDTH: Pixels = px(312.);
/// Wider than the column, so that an explanation fits in two lines.
const MENU_WIDTH: Pixels = px(320.);
const MENU_HEIGHT: Pixels = px(360.);
const MENU_ROW_HEIGHT: Pixels = px(62.);
const OFF_WARNING: &str = "Off while plugged in makes the PC much slower under load.";

pub(super) type Options<I> = SearchableVec<I>;

/// A boost mode in the menu, with what it does under its name.
#[derive(Clone)]
pub(super) struct ModeItem {
    name: SharedString,
    sentence: SharedString,
}

impl SelectItem for ModeItem {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.name.clone()
    }

    fn value(&self) -> &SharedString {
        &self.name
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let sentence = div().text_size(TYPE_LABEL).text_color(muted).line_clamp(2);
        // The menu row cuts text to one line unless told otherwise, and every
        // row has to be the same height.
        div()
            .flex()
            .flex_col()
            .h(MENU_ROW_HEIGHT)
            .whitespace_normal()
            .child(self.name.clone())
            .child(sentence.child(self.sentence.clone()))
    }
}

fn mode_items() -> Vec<ModeItem> {
    MODES
        .map(|(name, sentence)| ModeItem {
            name: name.into(),
            sentence: sentence.into(),
        })
        .into()
}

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
pub(super) struct Menu<I: SelectItem + 'static = SharedString> {
    pub(super) state: Entity<SelectState<Options<I>>>,
    /// The row the machine reported when last looked at.
    read: Option<usize>,
    _changed: Subscription,
}

impl<I: SelectItem + 'static> Menu<I> {
    pub(super) fn new(items: Vec<I>, window: &mut Window, cx: &mut Context<Page>) -> Self {
        let state = cx.new(|cx| SelectState::new(SearchableVec::new(items), None, window, cx));
        let changed = cx.subscribe(&state, |_, _, _: &SelectEvent<Options<I>>, cx| cx.notify());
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
            .child(self.processor_card(window, cx))
            .child(self.overclocking_card(data, window, cx))
    }

    fn processor_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let menus = self
            .boost_menus
            .get_or_insert_with(|| SUPPLIES.map(|_| Menu::new(mode_items(), window, cx)));
        let reading = self.boost.as_ref().and_then(|boost| boost.as_ref().ok());
        let reading = reading.map(codes);
        for (row, menu) in menus.iter_mut().enumerate() {
            let read = reading.and_then(|reading| mode_row(reading[row]));
            menu.follow(read, window, cx);
        }
        let muted = cx.theme().muted_foreground;
        let body = match (reading, &self.boost) {
            (Some(current), _) => self.boost_controls(current, window, cx),
            (None, Some(Err(error))) => div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .text_color(muted)
                .child(format!("CPU boost mode could not be read: {error}"))
                .child(refresh(cx))
                .into_any_element(),
            _ => div().text_color(muted).child("Reading…").into_any_element(),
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
                    .child(
                        Select::new(&menus[row].state)
                            .accessibility_label(SUPPLIES[row])
                            .menu_width(MENU_WIDTH)
                            .menu_max_h(MENU_HEIGHT),
                    )
                    .children(sentence.map(|mode| note(mode.1.to_owned())))
                    .children(off)
                    .child(note(format!("Now: {}", mode_name(current[row]))))
            })
            .collect();
        let changes: Vec<SharedString> = (0..SUPPLIES.len())
            .filter_map(|row| boost_change(SUPPLIES[row], current[row], picked[row]))
            .map(Into::into)
            .collect();
        let apply = pending_apply_button(
            "apply-boost",
            "Apply",
            boost_request(current, picked, changes.clone()),
            window,
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .children(fields)
            .children(changes.into_iter().map(|change| div().child(change)))
            .child(
                self.reveal
                    .block("apply-boost-row", window, cx)
                    .flex()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(apply)
                    .child(refresh(cx)),
            )
            .children(write_line(Setting::CpuBoost, cx))
            .into_any_element()
    }
}

fn refresh(cx: &mut Context<Page>) -> impl IntoElement + use<> {
    secondary_button("refresh-boost", "Refresh", cx)
        .on_click(cx.listener(|page, _, _, cx| page.read_boost(cx)))
}

/// The change to send, if both menus have a mode to send.
fn boost_request(
    current: [u32; 2],
    picked: [Option<usize>; 2],
    lines: Vec<SharedString>,
) -> Option<Change> {
    let mode = |row: usize| {
        let code = picked[row].map_or(Some(current[row]), |picked| u32::try_from(picked).ok());
        code.and_then(CpuBoostMode::from_code)
    };
    let (plugged_in, on_battery) = (mode(0)?, mode(1)?);
    (!lines.is_empty()).then(|| Change {
        action: "Apply CPU boost mode",
        lines,
        request: Rc::new(move || Request::ApplyCpuBoost {
            plugged_in,
            on_battery,
        }),
    })
}

fn codes(boost: &CpuBoost) -> [u32; 2] {
    [boost.plugged_in, boost.on_battery]
}
